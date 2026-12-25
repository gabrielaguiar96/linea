//! The Vulkan or the CPU build of a server, on Linux and Windows: one choice for the speech server and the translator,
//! remembered in `<cache>/models/backend.json` by whichever starts first.
use std::future::Future;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::download::lock_target;
use crate::RuntimeError;

/// The build for Linux and Windows. The Mac always runs a Metal one.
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
/// Vulkan build's own log lists at least one device (`ggml_vulkan: N = <name>`) that is not a
/// software rasterizer; otherwise the CPU build. The Vulkan build never falls back to the CPU itself.
///
/// The rule reads only the device list (the plan's limit): a listed GPU whose driver later fails
/// to load the model is still chosen, and that start fails with its error.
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

/// `ggml_vulkan: 0 = AMD Radeon RX 6750 XT (RADV NAVI22) (radv) | uma: 0 | …`: the name runs up to the first `|`. Or what
/// llama.cpp's `--list-devices` says of it, `  Vulkan0: AMD Radeon RX 6750 XT (RADV NAVI22) (12272 MiB, 11900 MiB free)`.
fn device_line() -> &'static Regex {
    static DEVICE: OnceLock<Regex> = OnceLock::new();
    DEVICE.get_or_init(|| Regex::new(r"(?m)^(?:ggml_vulkan: \d+ = | *Vulkan\d+: )([^|\r\n]+)").expect("valid regex"))
}

#[derive(Serialize, Deserialize)]
struct BackendChoice {
    backend: Backend,
}

/// The backend remembered in `models_dir/backend.json`. Without a readable one it is decided and
/// written down:
/// - no Vulkan loader on the machine (`vulkan_loader_present` false, Windows only): the CPU build,
///   without starting the Vulkan build;
/// - otherwise `probe` gives the Vulkan build's startup log and [`choose_backend`] decides. A probe
///   that could not run the build, or saw no end of its start, is an error, and nothing is written.
///
/// One caller at a time: the speech server and the translator may start together, and the second finds the choice made.
pub async fn load_or_choose<E, F, Fut>(models_dir: &Path, vulkan_loader_present: bool, probe: F) -> Result<Backend, E>
where
    E: From<RuntimeError>,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<String, E>>,
{
    let path = models_dir.join(BACKEND_FILE);
    let _only_caller = lock_target(&path).await;
    let remembered = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<BackendChoice>(&bytes).ok());
    if let Some(choice) = remembered {
        return Ok(choice.backend);
    }
    let backend = if vulkan_loader_present { choose_backend(&probe().await?) } else { Backend::Cpu };
    let json = serde_json::to_vec(&BackendChoice { backend }).map_err(|e| RuntimeError::Io(e.into()))?;
    linea_core::disk::write_whole(&path, &json).map_err(RuntimeError::Io)?;
    Ok(backend)
}

