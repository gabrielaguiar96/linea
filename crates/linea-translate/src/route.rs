//! Which engine translates what: one table, by the lyrics' language and the person's (spec 4.6, the owner's decisions 4
//! and 5 in docs/plans/2026-12-14-fase1-traducao-romanizacao.md). No engine is tried in the place of another.

use crate::Target;

/// The languages the lyrics can be in: the 14 that the sync's detector tells apart.
pub const LANGUAGES: [&str; 14] = ["ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Engine {
    /// `opus-mt-tc-big-en-pt`: small and fast, line by line.
    OpusEnPt,
    /// `opus-mt-tc-big-itc-itc`, among the languages that come from Latin.
    OpusItcPt,
    /// Qwen3 4B Instruct 2507: everything else.
    Qwen,
}

impl Engine {
    /// The token that asks an Opus-MT model for its language. Without it, both write the Portuguese of Portugal. Both have
    /// `>>pob<<` in their vocabulary.
    pub fn target_token(self) -> Option<&'static str> {
        match self {
            Self::OpusEnPt | Self::OpusItcPt => Some(">>pob<<"),
            Self::Qwen => None,
        }
    }
}

/// The engine for lyrics in `source`. `None`: they are in `target`'s language already, or in none of [`LANGUAGES`].
pub fn route(source: &str, target: Target) -> Option<Engine> {
    if source == target.code() || !LANGUAGES.contains(&source) {
        return None;
    }
    Some(match (source, target) {
        ("en", Target::Pt) => Engine::OpusEnPt,
        ("es", Target::Pt) => Engine::OpusItcPt,
        _ => Engine::Qwen,
    })
}

/// How many lines go at a time. On a GPU, as many as Qwen translates in some 3 s, which is how long a chunk of the sync
/// may have one beside it; on the CPU, what a person waits for the first line. Opus-MT, always on the CPU, holds no chunk with
/// its 16 (measured), and with 4 the lyrics would take three times as long beside the sync: each batch waits for its turn.
pub fn batch_size(engine: Engine, on_gpu: bool) -> usize {
    match (engine, on_gpu) {
        (Engine::OpusEnPt | Engine::OpusItcPt, _) => 16,
        (Engine::Qwen, true) => 8,
        (Engine::Qwen, false) => 1,
    }
}
