//! Lyric sources (LRCLIB, NetEase, YouTube Music), LRC parsing and the provider interface.
pub mod cache;
pub(crate) mod guards;
pub mod lrclib;
pub mod netease;
pub mod parse;
pub mod provider;
pub mod resolve;
pub(crate) mod wording;
pub mod ytm;
#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod resolve_tests;

pub use crate::types::*;
pub use parse::{parse_lrc_lines, parse_plain_lines, plain_to_wire_line};
pub use cache::{cache_key_for_track, LyricsCache};
pub use provider::{LrclibProvider, LyricsProvider, NetEaseProvider, ProviderError, ProviderHit};
pub use ytm::YtmLyrics;
pub use resolve::{Resolution, ResolutionOrigin, Resolver, PROVIDER_BUDGET};

/// Short, stable key for log lines about a track (the old code used the cache key here).
pub(crate) fn track_log_key(track: &LyricsTrackRequest) -> String {
    format!("{}|{}", track.artist, track.title)
}
