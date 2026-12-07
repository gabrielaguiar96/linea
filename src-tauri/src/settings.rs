//! What the owner chose for the window, kept across launches: the bar locked or not, and the
//! last tall size (to come back to it from the bar).
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub dock_locked: bool,
    pub last_tall_size: Option<[u32; 2]>,
}

/// `$LINEA_CONFIG_DIR/settings.json`, else the user config dir.
pub fn settings_path() -> PathBuf {
    let dir = std::env::var("LINEA_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|_| {
        ProjectDirs::from("app", "linea", "Linea")
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("linea"))
    });
    dir.join("settings.json")
}

/// The saved settings; defaults when there is no file or it cannot be read.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Write through a temporary file, so a crash mid-write never leaves half a file.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, serde_json::to_vec_pretty(settings).map_err(std::io::Error::other)?)?;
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
        let settings = Settings { dock_locked: true, last_tall_size: Some([820, 560]) };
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
        assert_eq!(parsed, Settings { dock_locked: true, last_tall_size: None });
        assert!(serde_json::to_string(&parsed).unwrap().contains("lastTallSize"));
    }
}
