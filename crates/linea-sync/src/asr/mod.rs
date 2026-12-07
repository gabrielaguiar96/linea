//! Speech to timed words, used only to sync lyrics that already exist (AGENTS.md rule 2): a resident
//! CrispASR server running Cohere Transcribe 2 Nano, the provisioning of its model and binary
//! (pinned and verified), and the rule that picks the Vulkan or the CPU build.

mod crisp;
mod provision;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

pub use crisp::CrispServer;
pub use provision::{ensure_crispasr, ensure_model};

use crate::align::Word;

#[derive(Debug, thiserror::Error)]
pub enum AsrError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("download failed: {0}")]
    Download(String),
    #[error("{name}: sha256 {actual}, expected {expected}")]
    Checksum { name: String, expected: String, actual: String },
    #[error("cannot unpack {0}")]
    Archive(String),
    #[error("the speech server did not start: {0}")]
    Start(String),
    #[error("LINEA_CRISPASR_BIN does not name the CrispASR binary (scripts/macos/build-crispasr.sh)")]
    NoMacBinary,
    #[error("no CrispASR build for {0}")]
    Unsupported(String),
}

/// Speech to words with their times in the chunk.
#[async_trait::async_trait]
pub trait Transcriber: Send + Sync {
    /// The words heard in `wav` (16 kHz mono), spoken in `language` (ISO-639-1).
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError>;
}

/// The CrispASR build for Linux and Windows. The Mac always runs its Metal build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Vulkan,
    Cpu,
}

/// Vulkan devices that are the CPU in disguise: the CPU build is faster than them.
const SOFTWARE_DEVICES: [&str; 3] = ["llvmpipe", "lavapipe", "swiftshader"];
/// Where the choice is remembered, in `<cache>/models`.
const BACKEND_FILE: &str = "backend.json";

/// The capability rule (AGENTS.md rule 1: no "try Vulkan, fall back on failure"): Vulkan when the
/// Vulkan build's startup log lists at least one device (`ggml_vulkan: N = <name>`) that is not a
/// software rasterizer; otherwise the CPU build. The Vulkan build never falls back to the CPU itself.
pub fn choose_backend(vulkan_startup_log: &str) -> Backend {
    let hardware = device_line().captures_iter(vulkan_startup_log).any(|device| {
        let name = device[1].to_lowercase();
        !SOFTWARE_DEVICES.iter().any(|software| name.contains(software))
    });
    if hardware {
        Backend::Vulkan
    } else {
        Backend::Cpu
    }
}

/// `ggml_vulkan: 0 = AMD Radeon RX 6750 XT (RADV NAVI22) (radv) | uma: 0 | …`: the name runs up to the first `|`.
fn device_line() -> &'static Regex {
    static DEVICE: OnceLock<Regex> = OnceLock::new();
    DEVICE.get_or_init(|| Regex::new(r"(?m)^ggml_vulkan: \d+ = ([^|\r\n]+)").expect("valid regex"))
}

#[derive(Serialize, Deserialize)]
struct BackendChoice {
    backend: Backend,
}

/// The backend remembered in `models_dir/backend.json`; without a readable one, `probe` gives the
/// Vulkan build's startup log, the rule decides, and the choice is written down.
pub(crate) async fn load_or_choose<F, Fut>(models_dir: &Path, probe: F) -> Result<Backend, AsrError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<String, AsrError>>,
{
    let path = models_dir.join(BACKEND_FILE);
    let remembered = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<BackendChoice>(&bytes).ok());
    if let Some(choice) = remembered {
        return Ok(choice.backend);
    }
    let backend = choose_backend(&probe().await?);
    std::fs::create_dir_all(models_dir)?;
    let json = serde_json::to_vec(&BackendChoice { backend }).map_err(std::io::Error::other)?;
    std::fs::write(&path, json)?;
    Ok(backend)
}

/// The speech server for this machine. Linux and Windows: the remembered backend, or the one the
/// Vulkan build's startup log decides (the first time only). Mac: the Metal build.
pub async fn start_for_machine(cache: &Path, model: PathBuf) -> Result<CrispServer, AsrError> {
    if cfg!(target_os = "macos") {
        // The backend argument is ignored on the Mac.
        return CrispServer::start(ensure_crispasr(cache, Backend::Cpu).await?, model).await;
    }
    let backend = load_or_choose(&cache.join("models"), || async {
        let vulkan = ensure_crispasr(cache, Backend::Vulkan).await?;
        Ok(crisp::startup_log(&vulkan, &model).await)
    })
    .await?;
    CrispServer::start(ensure_crispasr(cache, backend).await?, model).await
}
