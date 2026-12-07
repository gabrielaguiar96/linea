//! What is playing, where it is, and which lyric line is active.

mod active_line;
mod fake_source;
mod hub;
mod now_playing;
mod router;
#[cfg(test)]
mod tests;

pub use active_line::active_line_index;
pub use fake_source::FakeSource;
pub use hub::{AppState, ArtworkState, ArtworkStatus, LyricsState, LyricsStatus, PlaybackHub};
pub use now_playing::{NowPlaying, NowPlayingSource, PlaybackAction};
pub use router::SourceRouter;
