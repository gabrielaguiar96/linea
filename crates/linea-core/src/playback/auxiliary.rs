//! The lines under the lyrics' own: what the person wants of them, and how the lyrics of the current track read. The hub
//! (`hub.rs`) says when.
use std::sync::Arc;

use super::translation::Target;
use crate::lang::romanize::{applies, Romanization};
use crate::types::LyricLine;

/// Which auxiliary lines the person wants (the app keeps the choice: its `aux_settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuxPrefs {
    /// How a line in Japanese, Chinese or Korean reads, in Latin letters.
    pub romanize: bool,
    /// The language the lines are translated into; `None`, they are not. Nothing is downloaded before there is one.
    pub translate: Option<Target>,
}

impl Default for AuxPrefs {
    fn default() -> Self {
        Self { romanize: true, translate: None }
    }
}

/// How the lyrics as found read, of one text of them: their times say nothing here.
pub(super) enum Reading {
    /// Nobody asked: there are no lyrics, or the person had it off as they came.
    Unread,
    Asked,
    /// Empty: they are in Latin letters already.
    Read(Romanization),
}

impl Reading {
    pub(super) fn lines(&self) -> Option<&Romanization> {
        match self {
            Self::Read(lines) if !lines.is_empty() => Some(lines),
            _ => None,
        }
    }
}

/// Who reads them: `romanize_lines`, which a test may count and hold.
pub(super) type Reader = Arc<dyn Fn(&[LyricLine]) -> Romanization + Send + Sync>;

/// Reads `lines` off the async threads: the first Japanese lyrics of a run open the dictionary (~50 ms). Lyrics with
/// nothing to read are answered at once.
pub(super) async fn read(reader: &Reader, lines: &[LyricLine]) -> Romanization {
    if !applies(lines) {
        return Romanization::new();
    }
    let (reader, lines) = (reader.clone(), lines.to_vec());
    tokio::task::spawn_blocking(move || reader(&lines)).await.unwrap_or_else(|error| {
        tracing::warn!(%error, "the lyrics were not romanized");
        Romanization::new()
    })
}
