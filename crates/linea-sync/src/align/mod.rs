//! Pure alignment of lyric lines to timed transcript words: word matching, the early offset
//! gate, per-section offsets, chunk planning and word-stream merging. No I/O, no clocks.

mod anchors;
mod chunks;
mod gate;
mod sections;
mod tokenize;
mod zh;

#[cfg(test)]
mod tests;

pub use anchors::{align_unsynced, word_anchors};
pub(crate) use anchors::lines_said;
pub use chunks::{chunk_plan, merge_words};
pub use gate::{early_offset_gate, line_times};
pub use tokenize::tokenize;

/// A transcribed word with its time range in the audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// One lyric line; `timestamp_ms` is `None` for unsynced lyrics.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub id: String,
    pub text: String,
    pub timestamp_ms: Option<u64>,
}

/// A lyric line located in the audio: `lyric_ms` is its LRC time, `audio_ms` where it was heard.
#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    pub line: usize,
    pub audio_ms: u64,
    pub lyric_ms: u64,
    pub score: f64,
}

/// What is known of a track's audio so far. Every range is `[start, end)` in ms.
#[derive(Debug, Clone, Copy, Default)]
pub struct HeardAudio<'a> {
    pub duration_ms: u64,
    /// The transcribed parts: a silence is a pause of the voice only inside one of them.
    pub covered: &'a [(u64, u64)],
    /// The words heard in them, by start.
    pub words: &'a [Word],
    /// Where the sound itself, not only the voice, almost vanishes.
    pub quiet: &'a [(u64, u64)],
}

/// Verdict of the early offset gate over a set of anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub trusted: bool,
    pub offset_ms: Option<i64>,
    pub inliers: usize,
    pub reason: &'static str,
}

/// JavaScript `Math.round`: halves go toward +infinity (Rust's `round` goes away from zero).
pub(crate) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}
