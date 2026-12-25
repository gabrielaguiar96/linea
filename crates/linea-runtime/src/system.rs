//! What a Windows machine must have before a server of ours can start there. The release builds load DLLs they do not
//! ship: without them the program cannot even load. Checked up front, by presence.
use std::path::PathBuf;

/// The Vulkan loader, installed with a GPU driver; `ggml-vulkan.dll` imports it.
const VULKAN_LOADER_DLL: &str = "vulkan-1.dll";

/// The `required` DLLs absent from `present` (file names; Windows compares them without case).
pub fn missing_dlls(required: &[&str], present: &[String]) -> Vec<String> {
    required
        .iter()
        .filter(|dll| !present.iter().any(|name| name.eq_ignore_ascii_case(dll)))
        .map(|dll| dll.to_string())
        .collect()
}

/// Which of `names` exist as files in one of `dirs`.
fn present_in(dirs: &[PathBuf], names: &[&str]) -> Vec<String> {
    names.iter().filter(|name| dirs.iter().any(|dir| dir.join(name).is_file())).map(|name| name.to_string()).collect()
}

/// Windows: every DLL of `required` must be in the system directory (System32, `GetSystemDirectoryW`); the error has the
/// names of the missing ones. Only that directory is checked: the pinned release builds ship none of these next to the
/// binary, so the check needs no server on disk yet. Other systems: nothing to check.
pub fn check_windows_dlls(required: &[&str]) -> Result<(), Vec<String>> {
    if !cfg!(windows) {
        return Ok(());
    }
    let dirs: Vec<PathBuf> = linea_proc::system_dir().into_iter().collect();
    let missing = missing_dlls(required, &present_in(&dirs, required));
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing)
    }
}

/// Windows: the Vulkan loader is in the system directory. Elsewhere a missing loader only leaves the Vulkan build without
/// a device (no dialog), which the probe reads as such: always `true`.
pub fn vulkan_loader_present() -> bool {
    check_windows_dlls(&[VULKAN_LOADER_DLL]).is_ok()
}
