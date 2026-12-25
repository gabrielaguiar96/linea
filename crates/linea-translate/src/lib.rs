//! Linea translate: the lines of the lyrics in the person's language, by models that run on their machine (spec 4.6). It
//! only translates lines that already exist: lyrics never come from a model (AGENTS.md rule 2).
//!
//! `route` says which engine translates what; `provision` downloads the engines, pinned; `llama` and `opus` run them,
//! behind [`Local`]; `prompt` is what Qwen is asked; `session` translates one track, from the line being sung on, and
//! `cache` keeps what it made.

pub mod cache;
mod llama;
mod local;
mod opus;
pub mod prompt;
pub mod provision;
pub mod route;
pub mod session;
#[cfg(test)]
mod tests;

use linea_runtime::RuntimeError;
use serde::{Deserialize, Serialize};

pub use local::Local;
pub use route::{route, Engine};

/// The language the lyrics are translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    /// Brazilian Portuguese.
    Pt,
    En,
}

impl Target {
    /// ISO-639-1, as the lyrics' language comes.
    pub fn code(self) -> &'static str {
        match self {
            Self::Pt => "pt",
            Self::En => "en",
        }
    }
}

/// 0–100 of a download.
pub type Progress = Box<dyn Fn(u8) + Send + Sync>;

/// A batch already translated: its lines, and what was said for each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub lines: Vec<String>,
    pub said: Vec<Option<String>>,
}

#[async_trait::async_trait]
pub trait Translator: Send + Sync {
    /// Gets `engine` ready: its model (downloaded first when missing, told to `progress`), and it loaded. Returns how many
    /// lines this machine should translate at a time ([`route::batch_size`]).
    async fn prepare(&self, engine: Engine, progress: Progress) -> Result<usize, TranslateError>;

    /// `lines`, in the language `source`, in `target`'s: one answer for each, in their order, `None` for a line the engine
    /// said nothing for. An error is of the whole batch, and only of it. `before` are the batches of the same song so far, in
    /// the order they were done: an engine that reads context (Qwen) keeps to them.
    async fn translate(&self, engine: Engine, source: &str, target: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError>;
}

#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    /// The download or the check of a model.
    #[error("model: {0}")]
    Model(RuntimeError),
    /// The download of the server, or the choice of its build.
    #[error("runtime: {0}")]
    Runtime(#[from] RuntimeError),
    #[error("the translator did not start: {0}")]
    Start(String),
    #[error("no translator for {0}")]
    Unsupported(String),
    /// Windows lacks DLLs the server loads and does not ship (the Visual C++ runtime).
    #[error("Windows is missing {0:?}")]
    WindowsRuntimeMissing(Vec<String>),
    /// These lines were not translated; the next batch starts over.
    #[error("the lines were not translated: {0}")]
    Batch(String),
}

impl TranslateError {
    /// The `reason` of the session's `Unavailable`.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Model(_) => "model",
            Self::Runtime(_) | Self::Start(_) | Self::Batch(_) => "runtime",
            Self::WindowsRuntimeMissing(_) => "windows-runtime",
            Self::Unsupported(_) => "unsupported",
        }
    }
}
