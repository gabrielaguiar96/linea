//! The translation of the lyrics as the hub sees it: a provider starts one session per lyrics and sends what it has so far.
//! The engines (`linea-translate`) are wired in by the app, and speak these types.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};

use crate::lang::is_portuguese;
use crate::types::LyricLine;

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

    /// The person's, by the system's locale: the language the app speaks to them.
    pub fn of_system(locale: Option<&str>) -> Self {
        if is_portuguese(locale) { Self::Pt } else { Self::En }
    }
}

/// The lyrics to translate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationRequest {
    /// ISO-639-1, by the one detector (`lang::language_of`). `None`: none of its languages.
    pub language: Option<&'static str>,
    pub target: Target,
    /// The id and the text of each line with something to translate: no instrumental ones, no empty ones.
    pub lines: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum TranslationStatus {
    /// The engine's model is downloading (first use), then loading.
    Preparing { percent: u8 },
    /// `done` of the `total` lines went through the engine.
    Translating { done: usize, total: usize },
    Done,
    /// There will be no translation. `reason`:
    /// - `language`: the lyrics are in none of the languages the engines know;
    /// - `same-language`: they are in the person's already;
    /// - `model`, `runtime`, `windows-runtime`, `unsupported`: the engine cannot be had here (`linea_translate::TranslateError`).
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslationEvent {
    Status(TranslationStatus),
    /// All the translations so far, by line id. A line whose translation says the same as it does has none.
    Lines(HashMap<String, String>),
    /// The translation made before, whole and done: the only event of its session.
    Kept(HashMap<String, String>),
}

/// Starts the translation of a track's lyrics.
pub trait TranslationProvider: Send + Sync {
    /// Starts the session for `request` and returns at once. It stops when the receiver is dropped. A `Status` is always its
    /// first event, but for a `Kept`. `playhead` is the line being sung, by its place in `request.lines`, for as long as the session goes: those
    /// from it on come first. `None` (nothing is being sung, or the lyrics have no times): from the top.
    fn start(&self, request: TranslationRequest, playhead: watch::Receiver<Option<usize>>) -> mpsc::Receiver<TranslationEvent>;

    /// The person wants no translation any more: what it holds in memory goes now. Never waits, on any thread.
    fn release(&self);
}

/// What the UI and the control CLI read of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationState {
    pub status: TranslationStatus,
    pub target: Target,
    pub lines: HashMap<String, String>,
}

/// The lines of the lyrics with something to translate, with their places in them.
fn kept(lines: &[LyricLine]) -> impl Iterator<Item = (usize, &LyricLine)> {
    lines.iter().enumerate().filter(|(_, line)| !line.is_instrumental && !line.text.trim().is_empty())
}

pub(super) fn to_translate(lines: &[LyricLine]) -> Vec<(String, String)> {
    kept(lines).map(|(_, line)| (line.id.clone(), line.text.clone())).collect()
}

/// The place among those of the line being sung: `active`, by its place in the lyrics, or the next one kept.
pub(super) fn line_from(lines: &[LyricLine], active: Option<usize>) -> Option<usize> {
    kept(lines).position(|(at, _)| Some(at) >= active).filter(|_| active.is_some())
}
