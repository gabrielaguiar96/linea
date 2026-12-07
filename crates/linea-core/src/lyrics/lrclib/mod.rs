// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/mod.rs
//! LRCLIB lyrics client and processing pipeline.
//!
//! Split from a single 1,714-line `lrclib.rs` (C6 large-file refactor,
//! `docs/superpowers/specs/2026-06-13-c6-lrclib-split.md`). Sub-modules
//! are organized by responsibility:
//!
//! - `client` — HTTP client (reqwest, timeouts, retries, attempt logging)
//! - `fetch` — top-level `fetch_lyrics` orchestrator (title/artist
//!   candidate fan-out + score-ranked best-response selection)
//! - `scoring` — score helpers and best-response selection
//! - `normalizer` — track/artist title-candidate generation
//! - `conversion` — `LrcLibLyricsResponse` → `LyricDocument` mapping
//! - `types` — shared types (`LrcLibLyricsResponse`, `LrcLibError`,
//!   diagnostic structs)
//!
//! The public API is preserved at `lrclib::fetch_lyrics`,
//! `lrclib::LrcLibLyricsResponse`, etc. via re-exports below.

mod client;
mod conversion;
mod fetch;
mod normalizer;
mod scoring;
mod types;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use conversion::*;
pub use fetch::{fetch_lyrics, fetch_lyrics_with_match, fetch_synced_via_search, LrclibMatchKind, LRCLIB_BASE_URL};
#[allow(unused_imports)]
pub use types::*;
