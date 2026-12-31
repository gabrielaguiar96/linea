//! What the owner chose for the window, kept across launches: the bar locked or not, the form it expands to, what the tall
//! forms show of Linea's player, and each form's size (`src/lib/forms.ts`).
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use directories::ProjectDirs;
use linea_core::disk::kept::KeptFile;
use linea_core::player::YouTubePlayer;
use linea_core::youtube::ResultKind;
use serde::{Deserialize, Serialize};

use crate::app_state::AppContext;

/// What the tall forms show of Linea's player: the song's cover or its clip.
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
    /// One column with it, the lyrics under it.
    pub last_column_clip_size: Option<[u32; 2]>,
    /// And with the lyrics on it.
    pub last_immersive_size: Option<[u32; 2]>,
    /// In one column the lyrics are on the clip, and not under it.
    pub lyrics_on_video: bool,
    /// The first opening was seen (`src/onboarding/`).
    pub onboarded: bool,
    /// New versions are looked for. The tray's, never the page's ([`set_settings`]).
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dock_locked: false, two_columns: false, player_view: PlayerView::default(), last_column_size: None, last_wide_size: None, last_player_size: None, last_column_clip_size: None, last_immersive_size: None, lyrics_on_video: true, onboarded: false, check_updates: true }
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

/// The settings as they are, which the page and the tray both change, and their file, read once.
struct SettingsStore {
    now: Mutex<Settings>,
    file: KeptFile<Settings>,
}

static STORE: OnceLock<SettingsStore> = OnceLock::new();

fn store() -> &'static SettingsStore {
    STORE.get_or_init(|| SettingsStore::open(settings_path()))
}

impl SettingsStore {
    /// The saved settings; defaults when there is no file or it is no settings'.
    fn open(path: PathBuf) -> Self {
        let (file, saved) = KeptFile::open(path, "the settings");
        Self { now: Mutex::new(saved.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()), file }
    }

    fn now(&self) -> MutexGuard<'_, Settings> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// They hold from now on, whatever the disk says.
    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let mut now = self.now();
        change(&mut now);
        self.file.keep(now.clone());
    }

    fn said_by_the_page(&self, settings: Settings) {
        self.change(|now| *now = Settings { check_updates: now.check_updates, ..settings });
    }
}

pub fn set_check_updates(wanted: bool) {
    store().change(|now| now.check_updates = wanted);
}

/// The app is ending: what was changed is on the disk before this returns.
pub fn settle() {
    if let Some(store) = STORE.get() {
        store.file.settle();
    }
}

#[tauri::command]
pub fn get_settings() -> Settings {
    store().now().clone()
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
pub fn set_settings(app: tauri::State<'_, AppContext>, settings: Settings) {
    app.player.set_recording(settings.player_view.recording());
    store().said_by_the_page(settings);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// What the next run opens with.
    fn next(path: &Path) -> Settings {
        SettingsStore::open(path.to_path_buf()).now().clone()
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(next(&path), Settings::default(), "no file yet: defaults");
        let settings = Settings { dock_locked: true, two_columns: true, player_view: PlayerView::Video, last_column_size: Some([420, 600]), last_wide_size: Some([820, 560]), last_player_size: Some([960, 600]), last_column_clip_size: Some([600, 716]), last_immersive_size: Some([960, 540]), lyrics_on_video: false, onboarded: true, check_updates: false };
        let store = SettingsStore::open(path.clone());
        store.change(|now| *now = settings.clone());
        assert_eq!(*store.now(), settings, "at once");
        store.file.settle();
        assert_eq!(next(&path), settings);
    }

    /// The tray's change is of its one setting, whatever became of the file since it was read: read again for it, a file held
    /// by another program gave the defaults, and they were written over all the rest.
    #[test]
    fn a_change_of_one_setting_never_takes_the_others_from_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let store = SettingsStore::open(path.clone());
        store.said_by_the_page(Settings { onboarded: true, last_column_size: Some([420, 600]), ..Settings::default() });
        store.file.settle();
        std::fs::write(&path, "").unwrap();
        store.change(|now| now.check_updates = false);
        store.file.settle();
        assert_eq!(next(&path), Settings { onboarded: true, last_column_size: Some([420, 600]), check_updates: false, ..Settings::default() });
    }

    #[test]
    fn check_updates_and_the_lyrics_on_the_clip_default_to_on() {
        assert!(Settings::default().check_updates && Settings::default().lyrics_on_video);
        let before = serde_json::from_str::<Settings>(r#"{"dockLocked":true}"#).unwrap();
        assert!(before.check_updates && before.lyrics_on_video, "a file of before them");
    }

    #[test]
    fn set_settings_preserves_check_updates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let store = SettingsStore::open(path.clone());
        store.change(|now| now.check_updates = false);
        // The page says nothing of it, or what it read as it opened.
        for said in [r#"{"dockLocked":true}"#, r#"{"dockLocked":true,"checkUpdates":true}"#] {
            store.said_by_the_page(serde_json::from_str(said).unwrap());
            store.file.settle();
            assert_eq!(next(&path), Settings { dock_locked: true, check_updates: false, ..Settings::default() });
        }
    }

    #[test]
    fn corrupt_settings_fall_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(next(&path), Settings::default());
    }

    #[test]
    fn settings_wire_is_camel_case_and_tolerates_missing_fields() {
        let parsed: Settings = serde_json::from_str(r#"{"dockLocked":true,"lastTallSize":[820,560]}"#).unwrap();
        assert_eq!(parsed, Settings { dock_locked: true, ..Settings::default() }, "a file of before the forms");
        let wire = serde_json::to_string(&parsed).unwrap();
        assert!(wire.contains("lastColumnSize") && wire.contains("lastColumnClipSize") && wire.contains("lastImmersiveSize") && wire.contains(r#""lyricsOnVideo":true"#) && wire.contains(r#""playerView":"music""#), "{wire}");
    }
}
