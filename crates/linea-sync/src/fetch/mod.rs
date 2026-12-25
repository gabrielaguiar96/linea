//! The audio of the track being played, from YouTube. [`SearchedAudio`] is the one way the sync finds
//! it: `find` searches YouTube's videos (`linea_core::youtube::YouTubeVideos`) and picks the upload
//! that carries the same audio (`equivalent`), and `known` takes the video the player names without a
//! search. A pinned, verified yt-dlp only downloads ([`AudioDownload`]): the audio stream (format 251,
//! Opus in WebM, else 140, AAC in M4A) or the captions somebody wrote ([`Subtitles`]). Every yt-dlp process is tied to Linea (`linea-proc`) and dies
//! with a dropped call.

mod equivalent;
mod searched;
#[cfg(test)]
mod tests;
mod ytdlp;

use std::path::{Path, PathBuf};

pub use equivalent::{pick_equivalent, source_kind, Candidate, SourceKind};
pub use searched::SearchedAudio;
pub use ytdlp::{ensure_ytdlp, OnDemandYtDlp, YtDlp};

use linea_runtime::RuntimeError;

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    /// Downloading or verifying the yt-dlp binary.
    #[error("yt-dlp binary: {0}")]
    Provision(#[from] RuntimeError),
    #[error("no yt-dlp build for {0}")]
    Unsupported(String),
    #[error("yt-dlp took longer than {0} s")]
    Timeout(u64),
    /// yt-dlp reported an error (its stderr).
    #[error("yt-dlp failed: {0}")]
    Failed(String),
    /// YouTube takes this network for a robot: it refused this download, or an earlier one less than
    /// 30 minutes ago, and then nothing was asked.
    #[error("YouTube asks to confirm we are not a robot: no download for 30 minutes")]
    Robot,
    /// The search for the equivalent upload failed (YouTube's video search: `SearchedAudio`).
    #[error("youtube video search: {0}")]
    Search(String),
    #[error("not a YouTube video id: {0:?}")]
    BadVideoId(String),
    /// The audio a test gave the control build (`LINEA_SYNC_OFFLINE`): none was given, or it is no
    /// longer the one asked for.
    #[error("local audio: {0}")]
    LocalAudio(String),
}

/// Finds and downloads the audio equivalent to a playing track.
#[async_trait::async_trait]
pub trait AudioFetcher: Send + Sync {
    /// The id of the upload carrying the same audio as `title` by `artist` (±2 s of `duration_ms`),
    /// by the rule for `kind`; `None` when no result qualifies.
    async fn find(&self, kind: SourceKind, title: &str, artist: &str, duration_ms: u64) -> Result<Option<String>, FetchError>;

    /// The id to download for the video the player names, `video_id`, without any search or
    /// network: `None` when this fetcher has no audio for it, an error when it is not an id this
    /// fetcher can take.
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError>;

    /// Whether a `download` would end at once, with nothing asked: [`FetchError::Robot`] happened less
    /// than 30 minutes ago, in this run of the app or an earlier one.
    async fn paused(&self) -> bool;

    /// Download the audio of `video_id` to `dir/<id>.webm` (format 251) or `dir/<id>.m4a` (140).
    /// Deleting the file after decoding is the caller's job: there is no audio cache.
    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError>;
}

/// The audio of a video already chosen: what yt-dlp does ([`YtDlp`], [`OnDemandYtDlp`]). It never
/// searches; [`SearchedAudio`] finds the video and hands its download here.
#[async_trait::async_trait]
pub trait AudioDownload: Send + Sync {
    /// As [`AudioFetcher::known`].
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError>;

    /// As [`AudioFetcher::paused`].
    async fn paused(&self) -> bool;

    /// As [`AudioFetcher::download`].
    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError>;
}

/// The captions a person wrote for a video.
#[async_trait::async_trait]
pub trait Subtitles: Send + Sync {
    /// The files, in YouTube's `json3`, of the video's captions in the language `lang` and its kinds, by name; none when
    /// nobody wrote any. The automatic ones never count.
    async fn subtitles(&self, video_id: &str, lang: &str) -> Result<Vec<String>, FetchError>;
}
