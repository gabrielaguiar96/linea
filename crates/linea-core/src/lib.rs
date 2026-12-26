//! Linea core: everything that can be tested without Tauri.

pub(crate) mod artist;
pub mod artwork;
pub mod browser;
mod diag;
pub mod disk;
mod guests;
pub mod http;
pub mod identity;
pub mod lang;
pub mod lyrics;
pub mod playback;
pub mod player;
pub mod text;
pub mod track_normalization;
pub mod types;
pub mod youtube;

/// The folder the environment variable `name` gives: one that is there and empty gives none.
pub fn given_dir(name: &str) -> Option<std::path::PathBuf> {
    dir_in(std::env::var_os(name))
}

fn dir_in(value: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    value.filter(|dir| !dir.is_empty()).map(Into::into)
}

/// Where Linea keeps what it downloads: `$LINEA_CACHE_DIR`, else the OS cache dir for
/// `app.linea.Linea`, else `<temp>/linea`. Lyrics go in `lyrics/`, covers in `artwork/`, the speech
/// model in `models/`, the sync sessions' files in `sync/`.
pub fn cache_root() -> std::path::PathBuf {
    if let Some(dir) = given_dir("LINEA_CACHE_DIR") {
        return dir;
    }
    directories::ProjectDirs::from("app", "linea", "Linea")
        .map(|dirs| dirs.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("linea"))
}

#[cfg(test)]
mod tests {
    use super::dir_in;

    #[test]
    fn an_empty_variable_gives_no_folder() {
        assert_eq!(dir_in(None), None);
        assert_eq!(dir_in(Some("".into())), None);
        assert_eq!(dir_in(Some("/a b".into())), Some("/a b".into()));
    }
}
