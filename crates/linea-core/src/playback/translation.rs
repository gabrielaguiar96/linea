//! The translation of the lyrics as the hub sees it: who gives it (`linea-translate`, wired in by the app) is asked for lyrics by
//! their number in the catalog they came from, never with a word of them.
use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::lang::language_of;
use crate::types::LyricDocument;

/// The language the lyrics are translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    /// Brazilian Portuguese.
    Pt,
}

impl Target {
    pub const ALL: [Self; 1] = [Self::Pt];

    /// ISO-639-1, as the lyrics' language comes.
    pub fn code(self) -> &'static str {
        match self {
            Self::Pt => "pt",
        }
    }
}

/// The lyrics to translate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationRequest {
    /// The catalog they are of: `lrclib` or `netease`.
    pub source: String,
    /// Their number in it.
    pub id: i64,
    /// ISO-639-1, by the one detector (`lang::language_of`).
    pub language: &'static str,
    pub target: Target,
    /// The id and the text of each line with something to translate: only to know, here, which line each translation is of.
    pub lines: Vec<(String, String)>,
}

impl TranslationRequest {
    /// `Err` is why `document` has no translation: its lyrics have no number in a catalog, or are in no known language.
    /// Reads all of the lyrics: never under a lock.
    pub(super) fn of(document: &LyricDocument, target: Target) -> Result<Self, &'static str> {
        let id = document.catalog_id.ok_or("no-catalog")?;
        let kept = document.lines.iter().filter(|line| !line.is_instrumental && !line.text.trim().is_empty());
        let lines: Vec<_> = kept.map(|line| (line.id.clone(), line.text.clone())).collect();
        let language = language_of(&lines.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>()).ok_or("language")?;
        Ok(Self { source: document.source.clone(), id, language, target, lines })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum TranslationStatus {
    Translating,
    Done,
    /// There is none, and the person is told nothing of it. `reason`, for the log and the control CLI:
    /// - `no-catalog`: the lyrics are of a source that gives them no number;
    /// - `language`: they are in the person's language already, or in one that is not translated;
    /// - `none`: there is no translation of them;
    /// - `later`: it could not be had now, and is asked for again a few times while the song plays.
    Unavailable { reason: &'static str },
}

/// What came of asking for a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Translated {
    /// What the lines say, by their id. A line with nothing to show has none.
    Lines(HashMap<String, String>),
    /// There will be none of these lyrics.
    Never,
    /// Not now: no network, or the server is busy or has spent what it may. Not to be asked again before `after`.
    Later { after: Duration },
}

/// Who gives the translation of a track's lyrics.
#[async_trait]
pub trait TranslationProvider: Send + Sync {
    /// Whether lyrics in `language` are translated into `target`: if not, nobody asks.
    fn speaks(&self, language: &str, target: Target) -> bool;

    /// The one that was kept, whatever its age, at once and with nobody asked: it is shown while [`translate`](Self::translate)
    /// sees whether there is a better one, or none any more.
    async fn kept(&self, request: &TranslationRequest) -> Option<HashMap<String, String>>;

    /// It is kept for the next time by who gives it.
    async fn translate(&self, request: &TranslationRequest) -> Translated;
}

/// What the UI and the control CLI read of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationState {
    pub status: TranslationStatus,
    pub target: Target,
    pub lines: HashMap<String, String>,
}
