//! What a Windows machine must have before CrispASR can start there. The release builds load DLLs
//! they do not ship: without them the program cannot even load. Checked up front, by presence: a
//! sync session checks it before it downloads anything (yt-dlp, the track, the model, CrispASR).
use std::path::PathBuf;

use super::AsrError;

/// The MSVC runtime and OpenMP (the Visual C++ redistributable) and Media Foundation (absent on
/// Windows "N" editions). Installing the redistributable is the installer's job (plan 8).
pub(crate) const WINDOWS_RUNTIME_DLLS: [&str; 6] =
    ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "VCOMP140.dll", "MFPlat.dll", "MFReadWrite.dll"];
/// The Vulkan loader, installed with a GPU driver; `ggml-vulkan.dll` imports it.
pub(crate) const VULKAN_LOADER_DLL: &str = "vulkan-1.dll";

/// The `required` DLLs absent from `present` (file names; Windows compares them without case).
pub(crate) fn missing_dlls(required: &[&str], present: &[String]) -> Vec<String> {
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

/// Windows: every runtime DLL must be in the system directory (System32, `GetSystemDirectoryW`).
/// Only that directory is checked: the pinned release builds ship none of these DLLs next to the
/// binary, so the check needs no CrispASR on disk yet. Otherwise `WindowsRuntimeMissing` with the
/// missing names. Other systems: nothing to check.
pub(crate) fn check_windows_runtime() -> Result<(), AsrError> {
    if !cfg!(windows) {
        return Ok(());
    }
    let dirs: Vec<PathBuf> = linea_proc::system_dir().into_iter().collect();
    let missing = missing_dlls(&WINDOWS_RUNTIME_DLLS, &present_in(&dirs, &WINDOWS_RUNTIME_DLLS));
    if missing.is_empty() {
        Ok(())
    } else {
        Err(AsrError::WindowsRuntimeMissing(missing))
    }
}

/// Windows: the Vulkan loader is in the system directory. Elsewhere a missing loader only makes the
/// Vulkan build exit at once (no dialog), which the probe reads as "no device": always `true`.
pub(crate) fn vulkan_loader_present() -> bool {
    if !cfg!(windows) {
        return true;
    }
    let dirs: Vec<PathBuf> = linea_proc::system_dir().into_iter().collect();
    missing_dlls(&[VULKAN_LOADER_DLL], &present_in(&dirs, &[VULKAN_LOADER_DLL])).is_empty()
}
