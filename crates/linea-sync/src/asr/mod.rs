//! Speech to timed words, used only to sync lyrics that already exist (AGENTS.md rule 2): a resident
//! CrispASR server running Cohere Transcribe 2 Nano, the provisioning of its model and binary
//! (pinned and verified), and the rule that picks the Vulkan or the CPU build.

mod crisp;
pub(crate) mod provision;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use linea_runtime::backend::load_or_choose;
use linea_runtime::system::{check_windows_dlls, vulkan_loader_present};
use linea_runtime::{OnDemand, RuntimeError};

pub use crisp::CrispServer;
pub use linea_runtime::Backend;
pub use provision::{ensure_crispasr, ensure_model};

use crate::align::Word;

#[derive(Debug, thiserror::Error)]
pub enum AsrError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    /// The model or the CrispASR build could not be downloaded, verified or unpacked.
    #[error(transparent)]
    Runtime(#[from] RuntimeError),
    #[error("the speech server did not start: {0}")]
    Start(String),
    /// Where it was looked for, when the caller had a place for it.
    #[error("{}", match .0 { Some(path) => format!("the CrispASR binary is missing: {}", path.display()), None => "no CrispASR binary for this Mac".into() })]
    NoMacBinary(Option<PathBuf>),
    #[error("no CrispASR build for {0}")]
    Unsupported(String),
    /// Windows lacks DLLs the CrispASR build loads but does not ship (Visual C++ runtime, Media
    /// Foundation). The session reports it as `unavailable("windows-runtime")`.
    #[error("Windows is missing {0:?}")]
    WindowsRuntimeMissing(Vec<String>),
    /// This chunk was lost: the request failed, or the server could not be restarted for it. The
    /// next call starts over (restart with backoff). The session leaves the chunk out of what it
    /// keeps as heard, so a later session transcribes it again.
    #[error("the chunk was not transcribed: {0}")]
    ChunkFailed(String),
}

/// Speech to words with their times in the chunk.
#[async_trait::async_trait]
pub trait Transcriber: Send + Sync {
    /// The words heard in `wav` (16 kHz mono), spoken in `language` (ISO-639-1).
    ///
    /// Calls are served one at a time. A call that finds the server down waits for its restart:
    /// the backoff (1, 2, 4, 8, then 30 s) plus the model load. A failed request or restart is
    /// `Err(AsrError::ChunkFailed)`: only that chunk is lost, and the caller can tell it from a
    /// chunk where nothing was sung (`Ok(vec![])`).
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError>;

    /// Gets ready to transcribe (starts the speech server), so that the first chunk does not wait
    /// for it. A session calls it when it starts, beside its search and download. Ready already,
    /// or nothing to start: `Ok`.
    async fn warm(&self) -> Result<(), AsrError> {
        Ok(())
    }
}

/// What CrispASR's Windows builds load and do not ship: the MSVC runtime and OpenMP (the Visual C++
/// redistributable) and Media Foundation (absent on Windows "N" editions). Installing the redistributable is
/// the installer's job (plan 8).
const WINDOWS_RUNTIME_DLLS: [&str; 6] =
    ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "VCOMP140.dll", "MFPlat.dll", "MFReadWrite.dll"];

/// Windows: `WindowsRuntimeMissing` with the DLLs CrispASR needs and the system lacks. A sync session checks it
/// before it downloads anything (yt-dlp, the track, the model, CrispASR). Other systems: nothing to check.
pub(crate) fn check_windows_runtime() -> Result<(), AsrError> {
    check_windows_dlls(&WINDOWS_RUNTIME_DLLS).map_err(AsrError::WindowsRuntimeMissing)
}

/// The speech server for this machine. Linux and Windows: the remembered backend, or the one the
/// capability rule decides (the first time only). Mac: the Metal build, `mac_binary`.
pub async fn start_for_machine(cache: &Path, model: PathBuf, mac_binary: Option<&Path>) -> Result<CrispServer, AsrError> {
    if cfg!(target_os = "macos") {
        // The backend argument is ignored on the Mac.
        return CrispServer::start(ensure_crispasr(cache, Backend::Cpu, mac_binary).await?, model).await;
    }
    let backend = load_or_choose(&cache.join("models"), vulkan_loader_present(), || async {
        let vulkan = ensure_crispasr(cache, Backend::Vulkan, None).await?;
        crisp::startup_log(&vulkan, &model, crisp::HEALTH_WAIT).await
    })
    .await?;
    CrispServer::start(ensure_crispasr(cache, backend, None).await?, model).await
}

/// The speech server the app keeps for its whole life, started by the first sync session (`warm`,
/// when the session starts) or the first chunk it is asked to transcribe, never with the app: the
/// model is downloaded first when missing, then [`start_for_machine`] starts the server. A failed start (`WindowsRuntimeMissing`, ...) is that call's error and leaves
/// the server unstarted; a session ends on that error, so each session tries at most one start and
/// the next session tries again.
pub struct OnDemandServer(OnDemand<CrispServer, AsrError>);

impl OnDemandServer {
    /// Starts nothing: `cache` is where the model and the server binary live (`<cache>/models`, `<cache>/bin`);
    /// `mac_binary` is the Mac's Metal build, which no cache holds.
    pub fn new(cache: PathBuf, mac_binary: Option<PathBuf>) -> Self {
        Self(OnDemand::new(move || {
            let (cache, mac_binary) = (cache.clone(), mac_binary.clone());
            Box::pin(async move {
                let started = std::time::Instant::now();
                tracing::info!(at_ms = crate::timeline::at_ms(), "speech server starting");
                let model = ensure_model(&cache, |_| {}).await?;
                let server = start_for_machine(&cache, model, mac_binary.as_deref()).await?;
                tracing::info!(at_ms = crate::timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "speech server ready");
                Ok(server)
            })
        }))
    }

    /// When the server became ready and how long its start took (the model check, the backend
    /// choice and the model load); `None` until it started.
    pub fn started(&self) -> Option<(std::time::Instant, std::time::Duration)> {
        self.0.started()
    }
}

#[async_trait::async_trait]
impl Transcriber for OnDemandServer {
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError> {
        self.0.get().await?.transcribe(wav, language).await
    }

    /// Starts the server now (the model download included, when it is missing).
    async fn warm(&self) -> Result<(), AsrError> {
        self.0.get().await.map(drop)
    }
}
