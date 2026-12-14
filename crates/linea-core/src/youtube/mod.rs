//! YouTube search for the player mode. One owner per rule (AGENTS.md, rule 1): without the
//! person's own API key, the InnerTube (the web client's own search); with it, the Data API v3.
//! An error from one never falls back to the other.
mod data_api;
mod innertube;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::player::{ItemSource, QueueItem};

pub use data_api::{DataApi, DATA_API_BASE_URL};
pub use innertube::{InnerTube, INNERTUBE_BASE_URL, INNERTUBE_CLIENT_VERSION};

/// The whole search stops here, on both backends (the Data API's two calls included).
const SEARCH_DEADLINE: Duration = Duration::from_secs(10);
/// Both backends return at most this many videos.
const MAX_RESULTS: usize = 20;

/// One playable video: live streams and premieres (no duration) never get here. The UI sends it
/// back as it got it to add it to the queue: only `into_item` turns a result into a queue item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    /// The backend that found it: `Innertube` or `DataApi` (only these two come from a search).
    pub from: ItemSource,
}

impl SearchResult {
    /// The result as a queue item fetched at `now_ms`: the 30-day guard of `DataApi` items counts
    /// from there. Not marked unplayable: only the player can tell.
    pub fn into_item(self, now_ms: u64) -> QueueItem {
        QueueItem {
            video_id: self.video_id,
            title: Some(self.title),
            channel: Some(self.channel),
            duration_ms: Some(self.duration_ms),
            thumbnail_url: self.thumbnail_url,
            unplayable: None,
            from: self.from,
            fetched_at_ms: now_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    /// The request did not get an answer, or got one that is not a search (a 5xx, say).
    #[error("network: {0}")]
    Network(String),
    /// The InnerTube answered 200 in a shape the parser does not know: YouTube changed it.
    #[error("the search answer changed shape")]
    Changed,
    /// The person's key ran out of quota for the day.
    #[error("the API key is out of quota")]
    Quota,
    /// Google refused the person's key.
    #[error("the API key was rejected")]
    KeyRejected,
}

impl SearchError {
    /// The code the UI shows: `network | changed | quota | key-rejected`.
    pub fn code(&self) -> &'static str {
        match self {
            SearchError::Network(_) => "network",
            SearchError::Changed => "changed",
            SearchError::Quota => "quota",
            SearchError::KeyRejected => "key-rejected",
        }
    }
}

/// A network failure as a [`SearchError`], without the URL: the Data API URL carries the key.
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

/// The one rule: a key that is empty after `trim`, or none, searches the InnerTube; any other key
/// searches the Data API with it.
pub fn searcher_for(key: Option<&str>, innertube: InnerTube, data_api_base: String) -> Arc<dyn Searcher> {
    match key.map(str::trim).filter(|key| !key.is_empty()) {
        None => Arc::new(innertube),
        Some(key) => Arc::new(DataApi::new(data_api_base, key.to_string())),
    }
}
