//! The models and the server, downloaded on first use and verified before use (`linea_runtime::download`). Each is pinned
//! to a revision and its sha256. Nothing of it ships with the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use linea_runtime::download::{download_verified, install_archive_with, lock_target, ArchiveLayout};
use linea_runtime::Backend;

use crate::{Engine, TranslateError};

/// llama.cpp v1.2.0 (nightly build b13368, commit 7b923e6), the official release builds.
const LLAMA_RELEASE: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13368";
/// The folder in its `.tar.gz`. The `.zip` have none.
const LLAMA_FOLDER: ArchiveLayout = ArchiveLayout::Folder("llama-b13368");
/// Helsinki-NLP's models, converted by scripts/translate/convert-opus.sh.
const OPUS_RELEASE: &str = "https://github.com/gabrielaguiar96/linea/releases/download/translate-models-1";

/// One file to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    /// Its name here. An archive's is also the name of the folder it becomes, without the extension.
    pub file: &'static str,
    pub sha256: String,
}

impl Asset {
    fn in_release(release: &str, file: &'static str, sha256: &str) -> Self {
        Self { url: format!("{release}/{file}"), file, sha256: sha256.into() }
    }
}

/// Where everything comes from. [`Pins::default`] is what the app uses; the tests have a server of their own.
#[derive(Clone)]
pub struct Pins {
    pub model: Arc<dyn Fn(Engine) -> Asset + Send + Sync>,
    /// `None` when there is no build for this machine. The Mac's is always the Metal one.
    pub llama: Arc<dyn Fn(Backend) -> Option<Asset> + Send + Sync>,
}

impl Default for Pins {
    fn default() -> Self {
        let here = |backend| llama_asset(std::env::consts::OS, std::env::consts::ARCH, backend);
        Self { model: Arc::new(model_asset), llama: Arc::new(here) }
    }
}

/// The model of an engine. Qwen's is Unsloth's conversion of the official weights (Apache-2.0).
pub fn model_asset(engine: Engine) -> Asset {
    match engine {
        Engine::OpusEnPt => {
            Asset::in_release(OPUS_RELEASE, "opus-mt-tc-big-en-pt-ct2-int8.tar.gz", "1bc392fe9be1911731fc5145a128be6aa89a3d8bc28a86a282a7f2948fbf325d")
        }
        Engine::OpusItcPt => {
            Asset::in_release(OPUS_RELEASE, "opus-mt-tc-big-itc-itc-ct2-int8.tar.gz", "b31a8ec50de241d47b36b943c0c18b117b5b1f7987fa174bba6c37b6c1ffcff8")
        }
        Engine::Qwen => Asset::in_release(
            "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946bb6b655725eafa393f4a9745d460374c9",
            "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
            "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
        ),
    }
}

/// llama.cpp's build for an OS and architecture (`std::env::consts`).
pub fn llama_asset(os: &str, arch: &str, backend: Backend) -> Option<Asset> {
    let (file, sha256) = match (os, arch, backend) {
        ("linux", "x86_64", Backend::Vulkan) => {
            ("llama-b13368-bin-ubuntu-vulkan-x64.tar.gz", "cf3808175fe69d93f2b5283a9585638603cb61a7b4e6bb7e03fc2f8994ebddd5")
        }
        ("linux", "x86_64", Backend::Cpu) => {
            ("llama-b13368-bin-ubuntu-x64.tar.gz", "20bc773e5520fd593df1cd7f51d9845f4b7e565296fbda940db739727358ba83")
        }
        ("windows", "x86_64", Backend::Vulkan) => {
            ("llama-b13368-bin-win-vulkan-x64.zip", "77549767d85ad0fa04d8c5823394baad7b24ee032e2f444b065c65d51e125a07")
        }
        ("windows", "x86_64", Backend::Cpu) => {
            ("llama-b13368-bin-win-cpu-x64.zip", "6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f")
        }
        ("macos", "aarch64", _) => {
            ("llama-b13368-bin-macos-arm64.tar.gz", "615d610946ca893197d29d6fe4fced29db4a65aafc06c6883617902cdf8b066c")
        }
        _ => return None,
    };
    Some(Asset::in_release(LLAMA_RELEASE, file, sha256))
}

/// The model of `engine` in `<cache>/models`, downloaded first when missing; `progress` gets 0–100. Qwen's is a file, an
/// Opus-MT one a folder.
pub async fn ensure_model(cache: &Path, pins: &Pins, engine: Engine, progress: impl Fn(u8) + Send) -> Result<PathBuf, TranslateError> {
    let (dir, asset) = (cache.join("models"), (pins.model)(engine));
    if engine != Engine::Qwen {
        let folder = install_archive_with(&dir, &asset.url, asset.file, &asset.sha256, ArchiveLayout::Named, progress, || {}).await;
        return folder.map_err(TranslateError::Model);
    }
    let model = dir.join(asset.file);
    let _only_caller = lock_target(&model).await;
    // Only a verified download is ever renamed to this name.
    if model.is_file() {
        return Ok(model);
    }
    tokio::fs::create_dir_all(&dir).await.map_err(|error| TranslateError::Model(error.into()))?;
    download_verified(&asset.url, &asset.sha256, &model, progress).await.map_err(TranslateError::Model)
}

/// The build of llama.cpp for `backend` on this machine.
pub(crate) fn llama_of(pins: &Pins, backend: Backend) -> Result<Asset, TranslateError> {
    let machine = || format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    (pins.llama)(backend).ok_or_else(|| TranslateError::Unsupported(machine()))
}

/// `llama-server` of the build for `backend`, with its folder in `<cache>/bin` (the libraries next to it).
pub async fn ensure_llama(cache: &Path, pins: &Pins, backend: Backend) -> Result<PathBuf, TranslateError> {
    let asset = llama_of(pins, backend)?;
    let layout = if asset.file.ends_with(".zip") { ArchiveLayout::Flat } else { LLAMA_FOLDER };
    let folder = install_archive_with(&cache.join("bin"), &asset.url, asset.file, &asset.sha256, layout, |_| {}, || {}).await?;
    Ok(folder.join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" }))
}
