//! YouTube's own video search: the same `youtubei/v1/search` the YouTube web client calls (the WEB
//! client), with no key and the "Type: Video" filter, in the system language, up to 20 results; live
//! streams and premieres (no `lengthText`) are left out. One call. The audio sync uses it to find
//! the upload that is playing: every result is a video ([`ResultKind::Video`]).
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{language_and_region, largest, length_ms, network, text_of, within, ResultKind, SearchError, SearchResult, Searcher, MAX_RESULTS, SEARCH_DEADLINE};

pub const YOUTUBE_BASE_URL: &str = "https://www.youtube.com";
/// The WEB client version, fixed (read from youtube.com's `ytcfg` on 2026-12-14). The capture
/// script reads it from here, so the fixtures and the code send the same one.
pub const YOUTUBE_WEB_CLIENT_VERSION: &str = "2.20261210.10.00";
/// The search filter "Type: Video", as the web client sends it (already URL-encoded).
const VIDEOS_ONLY: &str = "EgIQAQ%3D%3D";

/// Cheap to clone: the clones share one connection pool.
#[derive(Clone)]
pub struct YouTubeVideos {
    base_url: String,
    hl: Option<String>,
    gl: Option<String>,
    client: reqwest::Client,
    deadline: Duration,
}

impl YouTubeVideos {
    /// `locale` is the system language (`pt-BR`, `pt_BR.UTF-8`, `en`): it gives `hl` and, when it
    /// has a region, `gl` ([`language_and_region`]).
    pub fn new(base_url: String, locale: Option<String>) -> Self {
        let (hl, gl) = locale.as_deref().map(language_and_region).unwrap_or_default();
        YouTubeVideos { base_url, hl, gl, client: reqwest::Client::new(), deadline: SEARCH_DEADLINE }
    }

    /// The test seam for the search deadline.
    #[cfg(test)]
    pub(crate) fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    /// The request body: the WEB client, the fixed version, only videos.
    pub(crate) fn body(&self, query: &str) -> Value {
        let mut client = json!({"clientName": "WEB", "clientVersion": YOUTUBE_WEB_CLIENT_VERSION});
        if let Some(hl) = &self.hl {
            client["hl"] = json!(hl);
        }
        if let Some(gl) = &self.gl {
            client["gl"] = json!(gl);
        }
        json!({"context": {"client": client}, "query": query, "params": VIDEOS_ONLY})
    }

    /// The search itself; [`Searcher::search`] puts the deadline around it.
    async fn fetch(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let url = format!("{}/youtubei/v1/search?prettyPrint=false", self.base_url.trim_end_matches('/'));
        let response = self.client.post(url).json(&self.body(query)).send().await.map_err(network)?;
        let status = response.status();
        if !status.is_success() {
            return Err(SearchError::Network(format!("status {status}")));
        }
        let text = response.text().await.map_err(network)?;
        // A 200 that is not JSON (a consent or anti-bot page) is a shape the parser does not know.
        let answer: Value = serde_json::from_str(&text).map_err(|_| SearchError::Changed)?;
        results_from(&answer)
    }
}

/// One `videoRenderer` as a result; `None` without an id or a length (live streams, premieres).
pub(crate) fn video(renderer: &Value) -> Option<SearchResult> {
    let video_id = renderer["videoId"].as_str().filter(|id| !id.is_empty())?.to_string();
    let duration_ms = length_ms(renderer["lengthText"]["simpleText"].as_str()?)?;
    Some(SearchResult {
        video_id,
        title: text_of(&renderer["title"]).unwrap_or_default(),
        channel: text_of(&renderer["ownerText"]).or_else(|| text_of(&renderer["longBylineText"])).unwrap_or_default(),
        duration_ms,
        thumbnail_url: renderer["thumbnail"]["thumbnails"].as_array().and_then(largest),
        kind: ResultKind::Video,
        artists: Vec::new(),
        pair: None,
    })
}

/// The videos in a search answer, in YouTube's order.
/// - No `twoColumnSearchResultsRenderer`: `Changed`.
/// - Some `videoRenderer`: the videos (live ones left out, so maybe none).
/// - No `videoRenderer`, but YouTube's "no results" card (`backgroundPromoRenderer`), or nothing in
///   any section: no results.
/// - No `videoRenderer` and something else in a section: `Changed`, since results in a renderer
///   the parser does not read must not look like an empty search.
pub(crate) fn results_from(answer: &Value) -> Result<Vec<SearchResult>, SearchError> {
    let sections = answer
        .pointer("/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(SearchError::Changed)?;
    let items: Vec<&Value> = sections.iter().filter_map(|section| section["itemSectionRenderer"]["contents"].as_array()).flatten().collect();
    let renderers: Vec<&Value> = items.iter().filter_map(|item| item.get("videoRenderer")).collect();
    if renderers.is_empty() && !items.is_empty() && !items.iter().any(|item| item.get("backgroundPromoRenderer").is_some()) {
        return Err(SearchError::Changed);
    }
    Ok(renderers.into_iter().filter_map(video).take(MAX_RESULTS).collect())
}

#[async_trait]
impl Searcher for YouTubeVideos {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        within(self.deadline, self.fetch(query)).await
    }
}
