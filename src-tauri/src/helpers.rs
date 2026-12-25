//! Where the app finds the Mac's two helpers, the mediaremote-adapter and CrispASR. The kind of build says it: a control
//! build is told by the environment, a release has them inside its own `.app` (`scripts/macos/stage-bundle.sh`) and
//! reads no variable. Nothing here looks whether they are there: whoever uses them does, and says what is missing.
use std::path::PathBuf;

use linea_media::AdapterPaths;

/// `None` off the Mac, and in a control build that was told nothing.
pub fn adapter_paths() -> Option<AdapterPaths> {
    #[cfg(all(target_os = "macos", feature = "control"))]
    return std::env::var_os("LINEA_MEDIAREMOTE_DIR").map(|dir| AdapterPaths::in_dir(dir.as_ref()));
    #[cfg(all(target_os = "macos", not(feature = "control")))]
    return executable().map(|exe| AdapterPaths::in_bundle(&exe));
    #[cfg(not(target_os = "macos"))]
    None
}

/// `None` off the Mac, and in a control build that was told nothing.
pub fn mac_crispasr() -> Option<PathBuf> {
    #[cfg(all(target_os = "macos", feature = "control"))]
    return std::env::var_os("LINEA_CRISPASR_BIN").map(PathBuf::from);
    #[cfg(all(target_os = "macos", not(feature = "control")))]
    return executable().map(|exe| exe.with_file_name("crispasr"));
    #[cfg(not(target_os = "macos"))]
    None
}

/// Whole, even for who typed `./linea`: the system's perl loads no framework from a relative path.
#[cfg(all(target_os = "macos", not(feature = "control")))]
fn executable() -> Option<PathBuf> {
    std::env::current_exe().and_then(std::path::absolute).map_err(|error| tracing::warn!(%error, "no executable path: the app's helpers are not found")).ok()
}

#[cfg(all(test, target_os = "macos", not(feature = "control")))]
mod tests {
    use super::*;

    #[test]
    fn release_takes_the_helpers_from_the_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = AdapterPaths::in_dir(dir.path());
        std::fs::create_dir(&elsewhere.framework).unwrap();
        std::fs::write(&elsewhere.script, "").unwrap();
        std::fs::write(dir.path().join("crispasr"), "").unwrap();
        std::env::set_var("LINEA_MEDIAREMOTE_DIR", dir.path());
        std::env::set_var("LINEA_CRISPASR_BIN", dir.path().join("crispasr"));
        let exe = std::path::absolute(std::env::current_exe().unwrap()).unwrap();
        assert_eq!(adapter_paths(), Some(AdapterPaths::in_bundle(&exe)));
        assert_eq!(mac_crispasr(), Some(exe.parent().unwrap().join("crispasr")));
    }
}
