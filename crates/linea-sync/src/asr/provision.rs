//! The model and the CrispASR binary, downloaded on first use and verified before use
//! (`linea_runtime::download`).
use std::path::{Path, PathBuf};

use linea_runtime::download::{download_verified, install_archive, lock_target};

use super::{AsrError, Backend};

/// The Cohere Transcribe 2 Nano GGUF (q8_0), pinned to a revision of `cstr/cohere-transcribe-2.0-nano-GGUF`.
pub(crate) const MODEL_FILE: &str = "cohere-transcribe-2-nano-q8_0.gguf";
const MODEL_URL: &str = "https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF/resolve/9a191d6b52e9f34aeb69411cb801c0ec4931f857/cohere-transcribe-2-nano-q8_0.gguf";
pub(crate) const MODEL_SHA256: &str = "190d17c4cc5eb57cea55d4b8dae41ec1c033c6f7e8a7bd1efcd526d0cc4e9037";
/// CrispASR v0.8.57 (commit 328e046), the official release builds.
const CRISPASR_RELEASE: &str = "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.57";
/// The model in `<cache>/models`, downloaded first when missing; `progress` gets 0–100.
pub async fn ensure_model(cache: &Path, progress: impl Fn(u8) + Send) -> Result<PathBuf, AsrError> {
    let dir = cache.join("models");
    let model = dir.join(MODEL_FILE);
    let _only_caller = lock_target(&model).await;
    // Only a verified download is ever renamed to this name.
    if model.is_file() {
        return Ok(model);
    }
    tokio::fs::create_dir_all(&dir).await?;
    Ok(download_verified(MODEL_URL, MODEL_SHA256, &model, progress).await?)
}

/// The CrispASR v0.8.57 binary. Linux and Windows: the release build for `backend`, kept with its
/// folder (the libraries next to it) in `<cache>/bin`. Mac: `mac_binary`, always Metal.
pub async fn ensure_crispasr(cache: &Path, backend: Backend, mac_binary: Option<&Path>) -> Result<PathBuf, AsrError> {
    if cfg!(target_os = "macos") {
        // There is no macOS release build: scripts/macos/build-crispasr.sh makes one (Metal), and the caller says where it is.
        return mac_binary.filter(|bin| bin.is_file()).map(Path::to_path_buf).ok_or_else(|| AsrError::NoMacBinary(mac_binary.map(Path::to_path_buf)));
    }
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let (asset, sha256) = crispasr_asset(os, arch, backend).ok_or_else(|| AsrError::Unsupported(format!("{os} {arch}")))?;
    let folder = install_archive(&cache.join("bin"), &format!("{CRISPASR_RELEASE}/{asset}"), asset, sha256).await?;
    Ok(folder.join(if os == "windows" { "crispasr.exe" } else { "crispasr" }))
}

/// The release asset and its sha256 for an OS and architecture (`std::env::consts`).
pub(crate) fn crispasr_asset(os: &str, arch: &str, backend: Backend) -> Option<(&'static str, &'static str)> {
    Some(match (os, arch, backend) {
        ("linux", "x86_64", Backend::Vulkan) => {
            ("crispasr-linux-x86_64-vulkan.tar.gz", "91b77cb22ad0f9a5a6ec292655525c7a0181dbc8c192957a5655279217ef0f60")
        }
        ("linux", "x86_64", Backend::Cpu) => {
            ("crispasr-linux-x86_64.tar.gz", "fbe7f34ce647eb0c76e020bc2295c37d17ae8f166a3a9f009c16877aaec838d4")
        }
        ("windows", "x86_64", Backend::Vulkan) => {
            ("crispasr-windows-x86_64-vulkan.zip", "71170db79c9d0e42f1d652a98eabca19198e5eaceb517201437c9d28a38db568")
        }
        ("windows", "x86_64", Backend::Cpu) => {
            ("crispasr-windows-x86_64-cpu.zip", "08beddf6eb2fed9e4c099211945e0ddb591c16b8825edee46b664a2b2d04807e")
        }
        _ => return None,
    })
}
