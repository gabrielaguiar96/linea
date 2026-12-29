//! What an update may do, by the kind of package and by the way the app ends. Two functions and their tables: whoever
//! downloads (`super::agenda`) or ends the app (`crate::app_exit`) asks them, and decides nothing.
use std::path::Path;

use tauri::utils::config::BundleType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePolicy {
    /// Downloads by itself and installs as the app ends.
    SelfUpdate,
    /// Says there is a new version and opens its page: the package belongs to the system's own installer, or the app
    /// cannot write where it is.
    NotifyOnly,
    /// Asks nobody.
    Off,
}

/// `writable`: whether the app can replace itself where it is ([`replaceable`]).
pub fn policy(bundle: Option<BundleType>, exe: &Path, is_dev: bool, writable: bool) -> UpdatePolicy {
    let replaces = if writable { UpdatePolicy::SelfUpdate } else { UpdatePolicy::NotifyOnly };
    match bundle {
        _ if is_dev => UpdatePolicy::Off,
        // Any Mac binary that no bundler marked says it is of an `.app`: only the place tells.
        Some(BundleType::App | BundleType::Dmg) if mac_bundle(exe).is_none() => UpdatePolicy::Off,
        Some(BundleType::App | BundleType::Dmg | BundleType::AppImage) => replaces,
        // Installed for the person alone, always in a folder of theirs.
        Some(BundleType::Nsis) => UpdatePolicy::SelfUpdate,
        Some(BundleType::Deb) => UpdatePolicy::NotifyOnly,
        _ => UpdatePolicy::Off,
    }
}

/// The `.app` that `exe` is the program of (`<name>.app/Contents/MacOS/<file>`).
fn mac_bundle(exe: &Path) -> Option<&Path> {
    let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    macos.parent()?.parent().filter(|app| app.extension().is_some_and(|ext| ext == "app"))
}

/// Whether the package at `exe` can be swapped for another by this person, asked without writing anything. On the Mac the
/// `.app` is renamed out of its folder: both have to be theirs. An AppImage's file is replaced in its folder.
pub fn replaceable(exe: &Path, appimage: Option<&Path>) -> bool {
    match (mac_bundle(exe), appimage) {
        (Some(app), _) => writable(app) && app.parent().is_some_and(writable),
        (None, Some(file)) => file.parent().is_some_and(writable),
        // Windows' installer puts it in a folder of the person's. On Linux it is an AppImage somebody unpacked: the file it
        // would write over is only the program inside.
        (None, None) => cfg!(windows),
    }
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: `path` is a C string that outlives the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// Neither an `.app` nor an AppImage exists here.
#[cfg(not(unix))]
fn writable(_path: &Path) -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Linux,
    Windows,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Why the app ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitReason {
    /// The tray's "Quit Linea".
    Quit,
    /// The tray's "Restart now".
    RestartNow,
    /// Whatever else ends it: Cmd-Q, the Dock, the end of the session, a signal.
    SystemExit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitAction {
    Install,
    InstallAndRestart,
    /// Nothing is installed now. The package stays on the disk: the next run takes it from there, checked again.
    Keep,
    Nothing,
}

/// What to do with the package that waits (`has_pending`) as the app ends.
pub fn exit_action(os: Os, reason: ExitReason, has_pending: bool) -> ExitAction {
    match (reason, os) {
        _ if !has_pending => ExitAction::Nothing,
        (ExitReason::RestartNow, _) => ExitAction::InstallAndRestart,
        (ExitReason::Quit, _) => ExitAction::Install,
        // The swap of an `.app` is one rename: killed in the middle, the old one is whole.
        (ExitReason::SystemExit, Os::Mac) => ExitAction::Install,
        // Writing an AppImage is no single step, and the Windows installer dies with the session.
        (ExitReason::SystemExit, Os::Linux | Os::Windows) => ExitAction::Keep,
    }
}

/// Whether a session may end, each time, with the version still waiting: who only closes the window and turns the computer
/// off would never have it. The window then says it is there (`super::notice`).
pub fn may_wait_forever(os: Os) -> bool {
    exit_action(os, ExitReason::SystemExit, true) == ExitAction::Keep
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "/A/Linea.app/Contents/MacOS/linea";
    const PLAIN: &str = "/x/target/release/linea";

    #[test]
    fn bundles_that_replace_themselves_self_update() {
        for (bundle, exe) in [(BundleType::App, APP), (BundleType::AppImage, "/tmp/x/usr/bin/linea"), (BundleType::Nsis, "C:/L/linea.exe")] {
            assert_eq!(policy(Some(bundle), Path::new(exe), false, true), UpdatePolicy::SelfUpdate, "{exe}");
        }
    }

    #[test]
    fn an_unwritable_install_dir_only_notifies() {
        for (bundle, exe) in [(BundleType::App, APP), (BundleType::AppImage, "/tmp/x/usr/bin/linea")] {
            assert_eq!(policy(Some(bundle), Path::new(exe), false, false), UpdatePolicy::NotifyOnly, "{exe}");
        }
    }

    #[test]
    fn deb_installs_only_notify() {
        for writable in [true, false] {
            assert_eq!(policy(Some(BundleType::Deb), Path::new("/usr/bin/linea"), false, writable), UpdatePolicy::NotifyOnly);
        }
    }

    #[test]
    fn a_bare_binary_and_a_dev_run_ask_nobody() {
        assert_eq!(policy(Some(BundleType::App), Path::new(PLAIN), false, true), UpdatePolicy::Off, "a bare Mac binary");
        assert_eq!(policy(None, Path::new(PLAIN), false, true), UpdatePolicy::Off, "no bundle");
        for bundle in [BundleType::App, BundleType::AppImage, BundleType::Nsis, BundleType::Deb] {
            assert_eq!(policy(Some(bundle), Path::new(APP), true, true), UpdatePolicy::Off, "dev");
        }
    }

    #[cfg(unix)]
    #[test]
    fn mac_replaceable_checks_the_bundle_and_its_parent() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: no arguments, never fails.
        if unsafe { libc::geteuid() } == 0 {
            return; // root writes anywhere
        }
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Linea.app");
        let macos = app.join("Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let exe = macos.join("linea");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        assert!(replaceable(&exe, None));
        for locked in [app.as_path(), dir.path()] {
            mode(locked, 0o555);
            assert!(!replaceable(&exe, None), "{}", locked.display());
            mode(locked, 0o755);
        }
        assert_eq!(std::fs::read_dir(&macos).unwrap().count(), 0, "nothing was written in it");
        // Unpacked by hand, an AppImage is no file to replace.
        assert!(!replaceable(&dir.path().join("squashfs-root/usr/bin/linea"), None));
        // An AppImage: its folder alone.
        let file = dir.path().join("Linea.AppImage");
        assert!(replaceable(Path::new("/tmp/x/usr/bin/linea"), Some(&file)));
        mode(dir.path(), 0o555);
        assert!(!replaceable(Path::new("/tmp/x/usr/bin/linea"), Some(&file)));
        mode(dir.path(), 0o755);
    }

    #[test]
    fn exit_action_follows_the_table() {
        use ExitAction::{Install, InstallAndRestart, Keep};
        use ExitReason::{Quit, RestartNow, SystemExit};
        for (os, reason, action) in [
            (Os::Mac, Quit, Install),
            (Os::Mac, RestartNow, InstallAndRestart),
            (Os::Mac, SystemExit, Install),
            (Os::Linux, Quit, Install),
            (Os::Linux, RestartNow, InstallAndRestart),
            (Os::Linux, SystemExit, Keep),
            (Os::Windows, Quit, Install),
            (Os::Windows, RestartNow, InstallAndRestart),
            (Os::Windows, SystemExit, Keep),
        ] {
            assert_eq!(exit_action(os, reason, true), action, "{os:?} {reason:?}");
            assert_eq!(exit_action(os, reason, false), ExitAction::Nothing, "{os:?} {reason:?}, nothing waits");
        }
    }
}
