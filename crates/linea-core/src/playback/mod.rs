//! What is playing, where it is, and which lyric line is active.

mod active_line;
mod ahead;
mod auxiliary;
mod bell;
mod fake_source;
mod hub;
mod now_playing;
mod router;
mod sync;
mod translation;
#[cfg(test)]
mod tests;

pub use active_line::active_line_index;
pub use auxiliary::AuxPrefs;
pub use bell::Bell;
pub use fake_source::FakeSource;
pub use hub::{AppState, ArtworkState, ArtworkStatus, HubOptions, LyricsState, LyricsStatus, PlaybackHub};
pub use now_playing::{advanced_ms, now_ms, NowPlaying, NowPlayingSource, PlaybackAction};
pub use router::SourceRouter;
pub use sync::{CaptionTimes, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus};
pub use translation::{Target, Translated, TranslationProvider, TranslationRequest, TranslationState, TranslationStatus};
