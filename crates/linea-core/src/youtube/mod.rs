//! YouTube search for the player mode and for the sync's equivalent upload: one searcher,
//! YouTube Music's own search ([`YouTubeMusic`]), with no key and no other backend to fall back to
//! (AGENTS.md, rule 1).
mod music;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::player::{ItemSource, QueueItem};

pub use music::{YouTubeMusic, YOUTUBE_MUSIC_BASE_URL, YOUTUBE_MUSIC_CLIENT_VERSION};

/// The query that finds the upload with a playing track's audio (the audio sync's search), from the
/// title and artist as the source reports them. One rule, the same for every source:
/// - a channel name gives its artist back ("HarryStylesVEVO" → "Harry Styles", "X - Topic" → "X");
///   any other artist is kept as it is;
/// - the title loses its own "Artist - " prefix when that is the same artist, and keeps the rest,
///   its labels included: "(Official Video)" is what tells YouTube Music which upload is meant
///   (measured 2026-12-15: with it the official video is first, without it the video is missing);
/// - the artist, then the title.
pub fn equivalent_query(title: &str, artist: &str) -> String {
    use crate::track_normalization::{is_channel_artist, normalize_for_match, split_artist_title_parts, strip_vevo_suffix};
    let artist = if is_channel_artist(artist) { strip_vevo_suffix(artist) } else { artist.trim().to_string() };
    let title = title.trim();
    let title = match split_artist_title_parts(title) {
        Some((named, song)) if !song.trim().is_empty() && !artist.is_empty() && normalize_for_match(named) == normalize_for_match(&artist) => song.trim(),
        _ => title,
    };
    format!("{artist} {title}").trim().to_string()
}

/// The whole search stops here, both of its calls included.
const SEARCH_DEADLINE: Duration = Duration::from_secs(10);
/// A search returns at most this many results.
const MAX_RESULTS: usize = 20;

/// What a result is, as YouTube Music labels it: a song (the art track, album art for a picture)
/// or a video.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResultKind {
    Song,
    /// What a result sent without a kind (the control CLI's `player choose`) is.
    #[default]
    Video,
}

/// One playable song or video: live streams (no duration) never get here. The UI sends it back as
/// it got it to add it to the queue: only `into_item` turns a result into a queue item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub kind: ResultKind,
}

impl SearchResult {
    /// The result as a queue item. Not marked unplayable: only the player can tell.
    pub fn into_item(self) -> QueueItem {
        QueueItem {
            video_id: self.video_id,
            title: Some(self.title),
            channel: Some(self.channel),
            duration_ms: Some(self.duration_ms),
            thumbnail_url: self.thumbnail_url,
            unplayable: None,
            from: ItemSource::Innertube,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    /// A call did not get an answer, or got one that is not a search (a 5xx, say).
    #[error("network: {0}")]
    Network(String),
    /// YouTube Music answered 200 in a shape the parser does not know: it changed.
    #[error("the search answer changed shape")]
    Changed,
}

impl SearchError {
    /// The code the UI shows: `network | changed`.
    pub fn code(&self) -> &'static str {
        match self {
            SearchError::Network(_) => "network",
            SearchError::Changed => "changed",
        }
    }
}

/// A network failure as a [`SearchError`], without the URL.
fn network(error: reqwest::Error) -> SearchError {
    SearchError::Network(error.without_url().to_string())
}

/// `search` within `deadline`; past it, a network error.
async fn within<T>(deadline: Duration, search: impl Future<Output = Result<T, SearchError>>) -> Result<T, SearchError> {
    tokio::time::timeout(deadline, search)
        .await
        .unwrap_or_else(|_| Err(SearchError::Network(format!("no answer in {} ms", deadline.as_millis()))))
}

/// The URL of the largest (`width` × `height`) of some `{url, width, height}` thumbnails.
fn largest<'a>(thumbnails: impl IntoIterator<Item = &'a Value>) -> Option<String> {
    thumbnails
        .into_iter()
        .max_by_key(|t| t["width"].as_u64().unwrap_or(0) * t["height"].as_u64().unwrap_or(0))
        .and_then(|t| t["url"].as_str())
        .map(str::to_string)
}

#[async_trait]
pub trait Searcher: Send + Sync {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError>;
}
