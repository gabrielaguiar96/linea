//! What the speech server (`linea-sync`) and the translator (`linea-translate`) have in common, each with one owner here:
//! `download` (models and binaries, pinned and verified), `on_demand` (nothing starts before its first use), `while_used`
//! (what holds GB goes once nothing needs it), `backend`
//! (the Vulkan or the CPU build, one choice for both), `system` (what Windows must have), `server` (a resident local
//! server, supervised) and `accelerator` (the sync's turn comes before the translation's).

pub mod accelerator;
pub mod backend;
pub mod download;
pub mod on_demand;
pub mod server;
pub mod system;
pub mod while_used;
#[cfg(test)]
mod tests;

pub use accelerator::Accelerator;
pub use backend::Backend;
pub use on_demand::OnDemand;
pub use while_used::{Use, WhileUsed};

/// A download, an unpacking or a file of the runtime that failed.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("download failed: {0}")]
    Download(String),
    #[error("{name}: sha256 {actual}, expected {expected}")]
    Checksum { name: String, expected: String, actual: String },
    #[error("cannot unpack {0}")]
    Archive(String),
}
