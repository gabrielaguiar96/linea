//! What this machine has that the speech server depends on.
//!
//! What a Windows machine must have before CrispASR can start there. The release builds load DLLs
//! they do not ship: without them the program cannot even load. Checked up front, by presence: a
//! sync session checks it before it downloads anything (yt-dlp, the track, the model, CrispASR).
use std::path::{Path, PathBuf};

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

/// The graphics cards of this machine and their drivers, told apart by what changes when one does. Nothing is started for it.
pub(crate) fn graphics() -> Vec<String> {
    let mut all = if cfg!(windows) { linea_proc::display_adapters() } else { graphics_under(Path::new("/")) };
    all.sort();
    all
}

/// Linux's, from the files under `root`:
/// - the cards on the PCI bus (class 03), whether or not a driver took them;
/// - the kernel, where the drivers of AMD and Intel are, and NVIDIA's own;
/// - the Vulkan drivers installed: each has a manifest, which its package writes again with every version.
pub(crate) fn graphics_under(root: &Path) -> Vec<String> {
    let inside = |dir: &str| std::fs::read_dir(root.join(dir)).into_iter().flatten().flatten().map(|entry| entry.path());
    let read = |path: PathBuf| std::fs::read_to_string(path).unwrap_or_default().trim().to_string();
    let cards = inside("sys/bus/pci/devices")
        .filter(|card| read(card.join("class")).starts_with("0x03"))
        .map(|card| ["card".to_string(), read(card.join("vendor")), read(card.join("device")), read(card.join("revision"))].join(" "));
    let kernel = ["proc/sys/kernel/osrelease", "sys/module/nvidia/version"].map(|file| format!("{file} {}", read(root.join(file))));
    let manifests = ["etc/vulkan/icd.d", "usr/share/vulkan/icd.d", "usr/local/share/vulkan/icd.d"].into_iter().flat_map(inside).map(|path| {
        let file = std::fs::metadata(&path).ok();
        let written = file.as_ref().and_then(|file| file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok());
        format!("{} {} {}", path.display(), file.map_or(0, |file| file.len()), written.map_or(0, |at| at.as_secs()))
    });
    cards.chain(kernel).chain(manifests).collect()
}
