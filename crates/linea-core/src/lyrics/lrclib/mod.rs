// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/mod.rs
//! LRCLIB lyrics client and processing pipeline.
//!
//! Split from a single 1,714-line `lrclib.rs` (C6 large-file refactor,
//! `docs/superpowers/specs/2026-06-13-c6-lrclib-split.md`). Sub-modules
//! are organized by responsibility:
//!
//! - `client` — HTTP client (reqwest, timeouts, attempt logging)
//! - `fetch` — top-level `fetch_lyrics`: which names are asked for, and which answer is taken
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
pub(in crate::lyrics) use client::lrclib_client;
pub(in crate::lyrics) use normalizer::likeliest_name;
#[cfg(test)]
pub(in crate::lyrics) use normalizer::names_for_test;
pub use fetch::{fetch_lyrics, LRCLIB_BASE_URL};
#[allow(unused_imports)]
pub use types::*;
