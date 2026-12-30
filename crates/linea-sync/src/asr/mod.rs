//! Speech to timed words, used only to sync lyrics that already exist (AGENTS.md rule 2): a resident
//! CrispASR server running Cohere Transcribe 2 Nano, the provisioning of its model and binary
//! (pinned and verified), and the rule that picks the Vulkan or the CPU build.

mod crisp;
pub(crate) mod provision;
mod rest;
mod system;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

pub use crisp::CrispServer;
pub use provision::{ensure_crispasr, ensure_model};
pub use rest::InUse;
pub(crate) use system::check_windows_runtime;

use crisp::Proof;

use crate::align::Word;
use crate::on_demand::OnDemand;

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
    /// Where it was looked for, when the caller had a place for it.
    #[error("{}", match .0 { Some(path) => format!("the CrispASR binary is missing: {}", path.display()), None => "no CrispASR binary for this Mac".into() })]
    NoMacBinary(Option<PathBuf>),
    #[error("no CrispASR build for {0}")]
    Unsupported(String),
    /// The disk has no room for a download; nothing of it is there.
    #[error("{name} needs {need} bytes free, and the disk has {free}")]
    NoSpace { name: String, need: u64, free: u64 },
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

impl AsrError {
    /// The disk has no room, known before a write or by one. The session reports it as `unavailable("no-space")`.
    pub(crate) fn is_disk_full(&self) -> bool {
        match self {
            Self::NoSpace { .. } => true,
            Self::Io(error) => is_full(error),
            _ => false,
        }
    }
}

/// Whether a write failed for lack of room: the disk's, or this person's share of it.
pub(crate) fn is_full(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)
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

    /// Held by a session for as long as it lasts: what it transcribes with does not go meanwhile. `None`: it never goes.
    fn in_use(&self) -> Option<InUse> {
        None
    }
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

/// The capability rule (AGENTS.md rule 1), decided once by one proof, before any song and never by a song that failed: Vulkan
/// when the Vulkan build transcribed with the model on this machine ([`crisp::prove`]) and lists at least one device
/// (`ggml_vulkan: N = <name>`) that is not a software rasterizer; otherwise the CPU build.
pub(crate) fn choose_backend(proof: &Proof) -> Backend {
    let hardware = device_line().captures_iter(&proof.log).any(|device| {
        let name = device[1].to_lowercase();
        !SOFTWARE_DEVICES.iter().any(|software| name.contains(software))
    });
    if proof.works && hardware {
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
    /// What it was decided for ([`machine`]): it stands for as long as this does. A choice of before this was kept has none,
    /// and is made again.
    machine: Vec<String>,
}

/// What the choice depends on: the Vulkan build itself, whether there is a Vulkan loader, and the graphics cards with their drivers.
fn machine(vulkan_loader_present: bool) -> Vec<String> {
    let engine = provision::crispasr_asset(std::env::consts::OS, std::env::consts::ARCH, Backend::Vulkan).map(|(_, sha256)| format!("engine {sha256}"));
    engine.into_iter().chain([format!("vulkan loader: {vulkan_loader_present}")]).chain(system::graphics()).collect()
}

/// The backend remembered in `models_dir/backend.json` for this very `machine`. Without one it is decided and written down
/// (one the disk does not take serves all the same):
/// - no Vulkan loader on the machine (`vulkan_loader_present` false, Windows only): the CPU build,
///   without starting the Vulkan build;
/// - otherwise [`choose_backend`] decides by what `probe` proved. A probe that could not even start the
///   build (its download, the disk) proves nothing: it is an error, and nothing is written.
pub(crate) async fn load_or_choose<F, Fut>(
    models_dir: &Path,
    machine: Vec<String>,
    vulkan_loader_present: bool,
    probe: F,
) -> Result<Backend, AsrError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<Proof, AsrError>>,
{
    let path = models_dir.join(BACKEND_FILE);
    let remembered = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<BackendChoice>(&bytes).ok());
    if let Some(choice) = remembered.filter(|choice| choice.machine == machine) {
        return Ok(choice.backend);
    }
    let backend = if vulkan_loader_present { choose_backend(&probe().await?) } else { Backend::Cpu };
    let written = serde_json::to_vec(&BackendChoice { backend, machine }).map_err(std::io::Error::other).and_then(|json| linea_core::disk::write_whole(&path, &json));
    if let Err(error) = written {
        tracing::warn!(%error, "the speech build was not written down: it is chosen again the next time");
    }
    Ok(backend)
}

/// The speech server for this machine. Linux and Windows: the remembered backend, or the one the
/// capability rule decides (the first time, and when the machine's graphics or the engine change). Mac: the Metal build, `mac_binary`.
pub async fn start_for_machine(cache: &Path, model: PathBuf, mac_binary: Option<&Path>) -> Result<CrispServer, AsrError> {
    if cfg!(target_os = "macos") {
        // The backend argument is ignored on the Mac.
        return CrispServer::start(ensure_crispasr(cache, Backend::Cpu, mac_binary).await?, model).await;
    }
    let loader = system::vulkan_loader_present();
    let backend = load_or_choose(&cache.join("models"), machine(loader), loader, || async {
        let vulkan = ensure_crispasr(cache, Backend::Vulkan, None).await?;
        crisp::prove(&vulkan, &model, crisp::HEALTH_WAIT).await
    })
    .await?;
    CrispServer::start(ensure_crispasr(cache, backend, None).await?, model).await
}

/// The app's one speech server, which rests while nobody needs it ([`OnDemandServer::rest`]), started by the first sync session (`warm`,
/// when the session starts) or the first chunk it is asked to transcribe, never with the app: the
/// model is downloaded first when missing, then [`start_for_machine`] starts the server. A failed start (`WindowsRuntimeMissing`, ...) is that call's error and leaves
/// the server unstarted; a session ends on that error, so each session tries at most one start and
/// the next session tries again.
pub struct OnDemandServer {
    server: OnDemand<CrispServer, AsrError>,
    uses: rest::Uses,
}

impl OnDemandServer {
    /// Starts nothing: `cache` is where the model and the server binary live (`<cache>/models`, `<cache>/bin`);
    /// `mac_binary` is the Mac's Metal build, which no cache holds.
    pub fn new(cache: PathBuf, mac_binary: Option<PathBuf>) -> Self {
        let server = OnDemand::new(move || {
            let (cache, mac_binary) = (cache.clone(), mac_binary.clone());
            Box::pin(async move {
                let started = std::time::Instant::now();
                tracing::info!(at_ms = crate::timeline::at_ms(), "speech server starting");
                let model = ensure_model(&cache, |_| {}).await?;
                let server = start_for_machine(&cache, model, mac_binary.as_deref()).await?;
                tracing::info!(at_ms = crate::timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "speech server ready");
                Ok(server)
            })
        });
        Self { server, uses: rest::Uses::default() }
    }

    /// Stops the server when it is due ([`rest::is_due`]). `left`: how long until the track that plays ends, `None` with none
    /// playing. The app calls it over and over.
    pub fn rest(&self, now: std::time::Instant, left: Option<std::time::Duration>) {
        let Some(server) = self.server.there() else { return };
        if server.rest(|| self.uses.idle_at(now).is_some_and(|idle| rest::is_due(idle, left))) {
            tracing::info!("speech server rests: not needed for a while");
        }
    }

    /// Whether a session holds it now ([`Transcriber::in_use`]).
    pub fn is_in_use(&self) -> bool {
        self.uses.idle_at(std::time::Instant::now()).is_none()
    }

    /// When the server became ready and how long its start took (the model check, the backend
    /// choice and the model load); `None` until it started.
    pub fn started(&self) -> Option<(std::time::Instant, std::time::Duration)> {
        self.server.started()
    }
}

#[async_trait::async_trait]
impl Transcriber for OnDemandServer {
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError> {
        self.server.get().await?.transcribe(wav, language).await
    }

    /// Starts the server now (the model download included, when it is missing).
    async fn warm(&self) -> Result<(), AsrError> {
        self.server.get().await?.warm().await
    }

    fn in_use(&self) -> Option<InUse> {
        Some(self.uses.begin())
    }
}
