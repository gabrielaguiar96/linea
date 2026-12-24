//! The other supplier of a track's audio: the page that plays it. Linea's own player is a page, and
//! what it hands its media source is the same audio yt-dlp downloads, as it loads. This is the whole
//! contract between the page's driver, which gives, and the session, which takes; nothing in this
//! crate knows a page.
//!
//! **What the driver does:**
//! - copies the bytes of each `appendBuffer` of an audio `SourceBuffer` and the `timestampOffset` it
//!   had, and reads nothing else there (never `buffered`: it throws on a buffer the page has dropped);
//! - says whose each `SourceBuffer` is once, when it is made: the player's video id and whether an ad
//!   shows then. Asked later, the player may already name the next song;
//! - keeps what came before the session asked, up to a limit of its own, and lets go of what it gave;
//! - gives pieces of at most [`PART_BYTES`], in order, through a channel of [`PARTS`]: it reads the page
//!   only when the channel has room, so what the session has not taken stays bounded;
//! - closes the channel when no more will come: the song or the player left, the page plays through a
//!   worker, which hides its media source, or in a format that is not WebM/Opus in the clear.

use tokio::sync::mpsc;

/// The largest piece, in bytes.
pub const PART_BYTES: usize = 256 * 1024;
/// How many pieces wait for the session at most.
pub const PARTS: usize = 4;

/// A piece of what one `SourceBuffer` was given.
#[derive(Debug, Clone, PartialEq)]
pub struct PagePart {
    /// Which `SourceBuffer`: they count up as the page makes them, and all the pieces of one come before
    /// the first of the next.
    pub stream: u32,
    /// The video the player named when the `SourceBuffer` was made.
    pub video_id: String,
    /// An ad was showing then.
    pub ad: bool,
    /// `SourceBuffer.timestampOffset` when the bytes were appended, in ms.
    pub offset_ms: f64,
    /// `SourceBuffer.abort` or `changeType` was called since the piece before this one: what that one
    /// left unfinished will not be finished.
    pub restart: bool,
    /// Cut anywhere.
    pub bytes: Vec<u8>,
}

/// The page, as the session sees it.
pub trait PageAudio: Send + Sync {
    /// The audio the page has loaded and still loads for `video_id`; `None` when that video does not play
    /// in it. Dropping the receiver ends it: the driver stops reading the page. Pieces of an ad or of
    /// another video may come, and are left out.
    fn listen(&self, video_id: &str) -> Option<mpsc::Receiver<PagePart>>;
}

/// No page plays anything: every audio is downloaded.
pub struct NoPage;

impl PageAudio for NoPage {
    fn listen(&self, _: &str) -> Option<mpsc::Receiver<PagePart>> {
        None
    }
}
