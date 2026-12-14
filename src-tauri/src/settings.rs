//! What the owner chose for the window, kept across launches: the bar locked or not, the last
//! tall size (to come back to it from the bar) and the YouTube mode's size.
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub dock_locked: bool,
    pub last_tall_size: Option<[u32; 2]>,
    /// The YouTube mode's window size, remembered.
    pub last_player_size: Option<[u32; 2]>,
}

/// `$LINEA_CONFIG_DIR`, else the user config dir: where everything the app keeps lives.
pub fn config_dir() -> PathBuf {
    std::env::var("LINEA_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| {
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

/// Write through a temporary file next to `path`, so a crash mid-write never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(partial, path)
}

#[tauri::command]
pub fn get_settings() -> Settings {
    load(&settings_path())
}

#[tauri::command]
pub fn set_settings(settings: Settings) -> bool {
    save(&settings_path(), &settings).map_err(|error| tracing::warn!(%error, "settings not saved")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(load(&path), Settings::default(), "no file yet: defaults");
        let settings = Settings { dock_locked: true, last_tall_size: Some([820, 560]), last_player_size: Some([960, 600]) };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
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
        let parsed: Settings = serde_json::from_str(r#"{"dockLocked":true}"#).unwrap();
        assert_eq!(parsed, Settings { dock_locked: true, last_tall_size: None, last_player_size: None });
        let wire = serde_json::to_string(&parsed).unwrap();
        assert!(wire.contains("lastTallSize") && wire.contains("lastPlayerSize"), "{wire}");
    }
}
