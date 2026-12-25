//! Where the mediaremote-adapter is: whoever starts the source says it, this crate reads no environment.
use std::path::{Path, PathBuf};

const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const SCRIPT: &str = "mediaremote-adapter.pl";

/// The two halves of the adapter: `/usr/bin/perl` runs the script, which loads the framework.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterPaths {
    pub framework: PathBuf,
    pub script: PathBuf,
}

impl AdapterPaths {
    /// Side by side in `dir`, as `scripts/macos/build-mediaremote-adapter.sh` leaves them.
    pub fn in_dir(dir: &Path) -> Self {
        Self { framework: dir.join(FRAMEWORK), script: dir.join(SCRIPT) }
    }

    /// In the `.app` whose executable (`Contents/MacOS/<name>`) is `exe`.
    pub fn in_bundle(exe: &Path) -> Self {
        let contents = exe.parent().and_then(Path::parent).unwrap_or(Path::new(""));
        Self { framework: contents.join("Frameworks").join(FRAMEWORK), script: contents.join("Resources").join(SCRIPT) }
    }

    pub fn present(&self) -> bool {
        self.framework.is_dir() && self.script.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_paths_follow_the_app_layout() {
        let paths = AdapterPaths::in_bundle(Path::new("/A/Linea.app/Contents/MacOS/linea"));
        assert_eq!(paths.framework, Path::new("/A/Linea.app/Contents/Frameworks/MediaRemoteAdapter.framework"));
        assert_eq!(paths.script, Path::new("/A/Linea.app/Contents/Resources/mediaremote-adapter.pl"));
    }

    #[test]
    fn adapter_paths_need_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AdapterPaths::in_dir(dir.path());
        assert!(!paths.present());
        std::fs::create_dir(&paths.framework).unwrap();
        assert!(!paths.present(), "only the framework");
        std::fs::write(&paths.script, "").unwrap();
        assert!(paths.present());
        std::fs::remove_dir(&paths.framework).unwrap();
        assert!(!paths.present(), "only the script");
    }
}
