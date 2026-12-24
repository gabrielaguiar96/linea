//! What the owner chose for the window, kept across launches: the bar locked or not, the form it expands to, what two
//! columns show of Linea's player, and each form's size (`src/lib/forms.ts`).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use directories::ProjectDirs;
use linea_core::player::YouTubePlayer;
use linea_core::youtube::ResultKind;
use serde::{Deserialize, Serialize};

use crate::app_state::AppContext;

/// What two columns show of Linea's player: the song's cover or its clip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerView {
    #[default]
    Music,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub dock_locked: bool,
    /// The last tall form was two columns.
    pub two_columns: bool,
    pub player_view: PlayerView,
    pub last_column_size: Option<[u32; 2]>,
    pub last_wide_size: Option<[u32; 2]>,
    /// Two columns with the clip.
    pub last_player_size: Option<[u32; 2]>,
    /// New versions are looked for. The tray's, never the page's ([`set_settings`]).
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dock_locked: false, two_columns: false, player_view: PlayerView::default(), last_column_size: None, last_wide_size: None, last_player_size: None, check_updates: true }
    }
}

/// `$LINEA_CONFIG_DIR`, else the user config dir: where everything the app keeps lives.
pub fn config_dir() -> PathBuf {
    crate::app_state::own_config().unwrap_or_else(|| {
        ProjectDirs::from("app", "linea", "Linea")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("linea"))
    })
}

/// `settings.json` in [`config_dir`].
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

/// The saved settings; defaults when there is no file or it cannot be read.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(settings).map_err(std::io::Error::other)?)
}

/// Reads, changes and saves as one: the page and the tray write the same file.
fn change(path: &Path, change: impl FnOnce(Settings) -> Settings) -> bool {
    static CHANGING: Mutex<()> = Mutex::new(());
    let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    save(path, &change(load(path))).map_err(|error| tracing::warn!(%error, "settings not saved")).is_ok()
}

fn from_page(path: &Path, settings: Settings) -> bool {
    change(path, |kept| Settings { check_updates: kept.check_updates, ..settings })
}

pub fn set_check_updates(wanted: bool) {
    change(&settings_path(), |kept| Settings { check_updates: wanted, ..kept });
}

/// Write through a temporary file next to `path`, so a crash mid-write never leaves half a file. Its name is this
/// write's alone: with one name for all, another Linea over the same folder would put this one's half file in place.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}-{}.partial", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, path)).inspect_err(|_| drop(std::fs::remove_file(&partial)))
}

#[tauri::command]
pub fn get_settings() -> Settings {
    load(&settings_path())
}

impl PlayerView {
    /// The recording of a song that plays, when it has both.
    pub fn recording(self) -> ResultKind {
        match self {
            PlayerView::Music => ResultKind::Song,
            PlayerView::Video => ResultKind::Video,
        }
    }
}

/// The player has the recording of the last run's choice from the start.
pub fn told_to_player(player: &YouTubePlayer) {
    player.set_recording(get_settings().player_view.recording());
}

/// Said at each change of any of them; the player hears the same choice again as nothing.
#[tauri::command]
pub fn set_settings(app: tauri::State<'_, AppContext>, settings: Settings) -> bool {
    app.player.set_recording(settings.player_view.recording());
    from_page(&settings_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(load(&path), Settings::default(), "no file yet: defaults");
        let settings = Settings { dock_locked: true, two_columns: true, player_view: PlayerView::Video, last_column_size: Some([420, 600]), last_wide_size: Some([820, 560]), last_player_size: Some([960, 600]), check_updates: false };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
    }

    /// Two apps open at once (the packaged one and a build beside it) share the config dir: the last one to write wins,
    /// and what is there is always whole.
    #[test]
    fn two_writers_at_once_never_leave_half_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let whole = [vec![b'a'; 400_000], vec![b'b'; 1_000]];
        write_atomic(&path, &whole[0]).unwrap();
        std::thread::scope(|threads| {
            let writers: Vec<_> = whole.iter().map(|bytes| threads.spawn(|| (0..60).for_each(|_| drop(write_atomic(&path, bytes))))).collect();
            while !writers.iter().all(|writer| writer.is_finished()) {
                // (Windows may refuse a read, or a write, that meets another's rename: nothing is lost but that one.)
                let Ok(read) = std::fs::read(&path) else { continue };
                assert!(whole.contains(&read), "{} bytes, of neither", read.len());
            }
        });
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "nothing left beside it");
    }

    #[test]
    fn check_updates_defaults_to_on() {
        assert!(Settings::default().check_updates);
        assert!(serde_json::from_str::<Settings>(r#"{"dockLocked":true}"#).unwrap().check_updates, "a file of before it");
    }

    #[test]
    fn set_settings_preserves_check_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        save(&path, &Settings { check_updates: false, ..Settings::default() }).unwrap();
        // The page says nothing of it, or what it read as it opened.
        for said in [r#"{"dockLocked":true}"#, r#"{"dockLocked":true,"checkUpdates":true}"#] {
            assert!(from_page(&path, serde_json::from_str(said).unwrap()));
            assert_eq!(load(&path), Settings { dock_locked: true, check_updates: false, ..Settings::default() });
        }
    }

    #[test]
    fn corrupt_settings_fall_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn settings_wire_is_camel_case_and_tolerates_missing_fields() {
        let parsed: Settings = serde_json::from_str(r#"{"dockLocked":true,"lastTallSize":[820,560]}"#).unwrap();
        assert_eq!(parsed, Settings { dock_locked: true, ..Settings::default() }, "a file of before the forms");
        let wire = serde_json::to_string(&parsed).unwrap();
        assert!(wire.contains("lastColumnSize") && wire.contains(r#""playerView":"music""#), "{wire}");
    }
}
