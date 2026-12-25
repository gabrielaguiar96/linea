// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/types.rs
use serde::{Deserialize, Serialize};

/// One LRCLIB API response, deserialized from either the `/api/get`
/// exact-match endpoint or the `/api/search` results array.
///
/// Field aliases accept both `camelCase` (the public LRCLIB wire format)
/// and `snake_case` (test fixtures).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LrcLibLyricsResponse {
    pub id: i64,
    #[serde(alias = "trackName")]
    pub track_name: String,
    #[serde(alias = "artistName")]
    pub artist_name: String,
    #[serde(default, alias = "albumName")]
    pub album_name: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub instrumental: bool,
    #[serde(default, alias = "plainLyrics")]
    pub plain_lyrics: Option<String>,
    #[serde(default, alias = "syncedLyrics")]
    pub synced_lyrics: Option<String>,
}

impl LrcLibLyricsResponse {
    pub fn duration_ms(&self) -> Option<u64> {
        self.duration.filter(|seconds| *seconds > 0.0).map(|seconds| (seconds * 1_000.0).round() as u64)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LrcLibError {
    #[error("LRCLIB request failed: {0}")]
    Request(#[from] crate::http::ReadError),
}

impl From<reqwest::Error> for LrcLibError {
    fn from(error: reqwest::Error) -> Self {
        LrcLibError::Request(error.into())
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LrcLibAttemptDiagnostic {
    pub(super) cache_key: String,
    pub(super) requested_title: String,
    pub(super) requested_artist: String,
    pub(super) video_id: Option<String>,
    pub(super) source_url: Option<String>,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) duration_seconds: Option<u64>,
    pub(super) status: Option<u16>,
    pub(super) outcome: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LrcLibSelectionDiagnostic {
    pub(super) response_id: i64,
    pub(super) track_name: String,
    pub(super) artist_name: String,
    pub(super) album_name: Option<String>,
    pub(super) duration: Option<f64>,
    pub(super) synced: bool,
    pub(super) plain: bool,
    pub(super) score: i32,
}
