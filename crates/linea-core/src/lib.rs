//! Linea core: everything that can be tested without Tauri.

pub mod artwork;
pub mod calibration;
mod diag;
pub mod identity;
pub mod lyrics;
pub mod playback;
pub mod player;
pub mod track_normalization;
pub mod types;
pub mod youtube;

/// Where Linea keeps what it downloads: `$LINEA_CACHE_DIR`, else the OS cache dir for
/// `app.linea.Linea`, else `<temp>/linea`. Lyrics go in `lyrics/`, covers in `artwork/`, the speech
/// model in `models/`, the sync sessions' files in `sync/`.
pub fn cache_root() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("LINEA_CACHE_DIR") {
        return dir.into();
    }
    directories::ProjectDirs::from("app", "linea", "Linea")
        .map(|dirs| dirs.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("linea"))
}
