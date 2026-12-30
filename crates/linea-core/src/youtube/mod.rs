//! YouTube's searches, two decisions with one searcher each and no fallback between them (AGENTS.md,
//! rule 1), both with no key:
//! - the 🔍 of the player mode ("which song does the person want"): YouTube Music's own search
//!   ([`YouTubeMusic`], songs and videos), and so is the official video of a song it gives with no other recording
//!   ([`YouTubeMusic::other_recording`]);
//! - the audio sync's equivalent upload ("which exact video is playing"): YouTube's own video search
//!   ([`YouTubeVideos`], the WEB client with the "Type: Video" filter), which finds the playing
//!   upload where YouTube Music leaves it out (measured 2026-12-15: `crates/linea-sync/src/fetch/searched.rs`).
//!
//! And two readers of answers YouTube Music's own page gets, which ask for nothing themselves: what is on
//! its Home ([`home::shelves`]) and which songs a radio, an album, a playlist or a mix has ([`radio::songs`]).
pub mod home;
mod music;
pub mod radio;
mod recording;
mod videos;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::sync::OnceLock;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::player::{ItemSource, QueueItem};

pub use music::{YouTubeMusic, YOUTUBE_MUSIC_BASE_URL, YOUTUBE_MUSIC_CLIENT_VERSION};
pub use videos::{YouTubeVideos, YOUTUBE_BASE_URL, YOUTUBE_WEB_CLIENT_VERSION};

/// Whether `id` is a YouTube video id: exactly 11 characters of `[A-Za-z0-9_-]`. The one rule of every crate.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The whole search stops here, both of its calls included.
const SEARCH_DEADLINE: Duration = Duration::from_secs(10);
/// A search returns at most this many results.
const MAX_RESULTS: usize = 20;

/// Two recordings of a song whose lengths differ by this much at most are taken to start together, with no map of the two:
/// the player goes from one to the other at the same time, and the lyrics keep theirs. Measured on 2026-12-29 by the sound of
/// songs and their official videos, in the whole seconds YouTube Music gives: up to 1 s apart, both start within 0.3 s of each
/// other; at 2 s there is already another performance under the very same name, and at 3 s a clip that opens 2.7 s earlier.
pub(crate) const SAME_LENGTH_MS: u64 = 1_000;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<Pair>,
}

/// The other recording of the same song: a song's clip, or a clip's song. YouTube Music gives it with the song; where it says
/// there is none, its search may find it ([`YouTubeMusic::other_recording`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub video_id: String,
    /// What this one is; the item that has it is the other.
    pub kind: ResultKind,
    pub duration_ms: Option<u64>,
    pub thumbnail_url: Option<String>,
    /// The stretches both have, in YouTube Music's order; a clip's own scenes are in none. Empty when it gives no map.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<Segment>,
}

impl Pair {
    /// When a line the pair has at `pair_ms` comes in the item that has it: by the stretch it starts in, or the one before
    /// it, never past where the next one starts, so that the lines keep their order. `None` without a map.
    ///
    /// Not where the player goes from there (`same_point`): that skips what only the pair has, while a line sung as its
    /// stretch ends stays right after it. It is never later than that, so no turn leaves the lyrics behind.
    pub(crate) fn line_in_own(&self, pair_ms: u64) -> Option<u64> {
        let before = self.segments.iter().filter(|one| one.pair_ms <= pair_ms).max_by_key(|one| one.pair_ms);
        let one = before.or_else(|| self.segments.iter().min_by_key(|one| one.pair_ms))?;
        let next = self.segments.iter().filter(|next| next.pair_ms > one.pair_ms).min_by_key(|next| next.pair_ms);
        let own_ms = (one.own_ms.saturating_add(pair_ms)).saturating_sub(one.pair_ms);
        Some(next.map_or(own_ms, |next| own_ms.min(next.own_ms.max(one.own_ms))))
    }
}

/// A stretch that both recordings of a song have: where it starts in each, and how long it is.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// In the item that has the pair.
    pub own_ms: u64,
    /// In the pair.
    pub pair_ms: u64,
    pub length_ms: u64,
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
            pair: self.pair,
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

/// Both searches' client, made at the first question: the searches themselves are made while the app opens.
fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| crate::http::client_builder().build().expect("the searches' client builds"))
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

/// The `hl` values YouTube offers in its own language menu (`account/account_menu`, read on
/// 2026-12-14), for both clients. Any other `hl` makes the whole search answer 400 (measured on WEB, and again on
/// WEB_REMIX on 2026-12-15: all 83 answer 200, `de-AT`, `pt-AO` and `xx` answer 400).
const YOUTUBE_LANGUAGES: [&str; 83] = [
    "af", "am", "ar", "as", "az", "be", "bg", "bn", "bs", "ca", "cs", "da", "de", "el", "en", "en-GB", "en-IN", "es", "es-419",
    "es-US", "et", "eu", "fa", "fi", "fil", "fr", "fr-CA", "gl", "gu", "hi", "hr", "hu", "hy", "id", "is", "it", "iw", "ja", "ka",
    "kk", "km", "kn", "ko", "ky", "lo", "lt", "lv", "mk", "ml", "mn", "mr", "ms", "my", "ne", "nl", "no", "or", "pa", "pl", "pt",
    "pt-PT", "ro", "ru", "si", "sk", "sl", "sq", "sr", "sr-Latn", "sv", "sw", "ta", "te", "th", "tr", "uk", "ur", "uz", "vi",
    "zh-CN", "zh-HK", "zh-TW", "zu",
];
/// Languages whose own code is not in YouTube's menu, and the code YouTube uses for them.
const LANGUAGE_ALIASES: [(&str, &str); 4] = [("he", "iw"), ("nb", "no"), ("nn", "no"), ("tl", "fil")];

/// The system language as (`hl`, `gl`). A POSIX locale (`pt_BR.UTF-8`) is read too.
/// - `hl` is the first of `language-Script`, `language-REGION` and `language` that is in
///   [`YOUTUBE_LANGUAGES`] (after [`LANGUAGE_ALIASES`]); Chinese, whose bare code is not there, goes
///   by region and script. None of them in the table: no `hl`, never one YouTube refuses.
/// - `gl` is the two-letter region, when there is one (YouTube accepts any, measured).
///
/// `pt-BR` gives (`pt`, `BR`), `pt-PT` (`pt-PT`, `PT`), `zh-Hant-TW` (`zh-TW`, `TW`), `C` neither.
pub(crate) fn language_and_region(locale: &str) -> (Option<String>, Option<String>) {
    let tag = locale.split(['.', '@']).next().unwrap_or_default();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default().to_ascii_lowercase();
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return (None, None);
    }
    let (mut script, mut region) = (None, None);
    for part in parts {
        if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) && script.is_none() && region.is_none() {
            script = Some(format!("{}{}", part[..1].to_ascii_uppercase(), part[1..].to_ascii_lowercase()));
        } else if part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()) && region.is_none() {
            region = Some(part.to_ascii_uppercase());
        } else if part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()) && region.is_none() {
            region = Some(part.to_string());
        }
    }
    let language = LANGUAGE_ALIASES.iter().find(|(code, _)| *code == language).map_or(language.as_str(), |(_, alias)| alias);
    let hl = if language == "zh" {
        let traditional = script.as_deref() == Some("Hant");
        let hl = match region.as_deref() {
            Some("HK" | "MO") => "zh-HK",
            Some("TW") => "zh-TW",
            _ if traditional => "zh-TW",
            _ => "zh-CN",
        };
        Some(hl.to_string())
    } else {
        [script.as_ref().map(|s| format!("{language}-{s}")), region.as_ref().map(|r| format!("{language}-{r}")), Some(language.to_string())]
            .into_iter()
            .flatten()
            .find(|tag| YOUTUBE_LANGUAGES.contains(&tag.as_str()))
    };
    let gl = region.filter(|r| r.len() == 2);
    (hl, gl)
}

/// `"3:34"` → 214 000 ms, `"1:02:03"` → 3 723 000 ms; anything else is `None` (a live stream's
/// `"33.778:11:52"` too). Only the first field may be 60 or more (`"75:00"` is fine, `"3:99"` is not).
pub(crate) fn length_ms(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().enumerate().try_fold(0u64, |seconds, (at, part)| {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let value: u64 = part.parse().ok()?;
        if at > 0 && value >= 60 {
            return None;
        }
        seconds.checked_mul(60)?.checked_add(value)
    })?
    .checked_mul(1000)
}

/// The text of a `{"runs": [{"text": …}]}` or `{"simpleText": …}` field.
pub(crate) fn text_of(field: &Value) -> Option<String> {
    if let Some(text) = field["simpleText"].as_str() {
        return Some(text.to_string());
    }
    let runs = field["runs"].as_array()?;
    Some(runs.iter().filter_map(|run| run["text"].as_str()).collect())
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
