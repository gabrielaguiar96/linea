//! Lyric sources (LRCLIB, NetEase), LRC parsing and the provider interface.
pub mod lrclib;
pub mod netease;
pub mod parse;
pub mod provider;

pub use crate::types::*;
pub use parse::{parse_lrc_lines, parse_plain_lines, plain_to_wire_line};
pub use provider::{LrclibProvider, LyricsProvider, NetEaseProvider, ProviderError, ProviderHit};

/// Short, stable key for log lines about a track (the old code used the cache key here).
pub(crate) fn track_log_key(track: &LyricsTrackRequest) -> String {
    format!("{}|{}", track.artist, track.title)
}
