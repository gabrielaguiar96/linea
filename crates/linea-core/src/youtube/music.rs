//! The YouTube search: YouTube Music's own (`youtubei/v1/search` with the `WEB_REMIX` client), with
//! no key. One search is two calls, always both: the search gives the order and what each result
//! is (a song or a video), then `music/get_queue` gives the kept ids their title, artist, length
//! and thumbnail (the search itself carries no length). Only songs and videos are kept, in YouTube
//! Music's order, its top result first; artists, albums, playlists, podcast episodes and profiles
//! are left out, and so is anything without a length (live streams).
use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{largest, network, within, ResultKind, SearchError, SearchResult, Searcher, MAX_RESULTS, SEARCH_DEADLINE};

pub const YOUTUBE_MUSIC_BASE_URL: &str = "https://music.youtube.com";
/// The WEB_REMIX client version, fixed (the one music.youtube.com sent on 2026-12-15). The capture
/// script reads it from here, so the fixtures and the code send the same one.
pub const YOUTUBE_MUSIC_CLIENT_VERSION: &str = "1.20261213.16.00";
/// YouTube Music answers its own origin; the header is fixed, whatever the base URL.
const ORIGIN: &str = "https://music.youtube.com";

/// The `hl` values YouTube offers in its own language menu (`account/account_menu`, read on
/// 2026-12-14). Any other `hl` makes the whole search answer 400 (measured on WEB, and again on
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

/// Cheap to clone: the clones share one connection pool.
#[derive(Clone)]
pub struct YouTubeMusic {
    base_url: String,
    hl: Option<String>,
    gl: Option<String>,
    client: reqwest::Client,
    deadline: Duration,
}

impl YouTubeMusic {
    /// `locale` is the system language (`pt-BR`, `pt_BR.UTF-8`, `en`): it gives `hl` and, when it
    /// has a region, `gl` ([`language_and_region`]).
    pub fn new(base_url: String, locale: Option<String>) -> Self {
        let (hl, gl) = locale.as_deref().map(language_and_region).unwrap_or_default();
        YouTubeMusic { base_url, hl, gl, client: reqwest::Client::new(), deadline: SEARCH_DEADLINE }
    }

    /// The test seam for the search deadline.
    #[cfg(test)]
    pub(crate) fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    /// The request body: the WEB_REMIX client, the fixed version, and `fields` (the query, or the ids).
    pub(crate) fn body(&self, fields: Value) -> Value {
        let mut client = json!({"clientName": "WEB_REMIX", "clientVersion": YOUTUBE_MUSIC_CLIENT_VERSION});
        if let Some(hl) = &self.hl {
            client["hl"] = json!(hl);
        }
        if let Some(gl) = &self.gl {
            client["gl"] = json!(gl);
        }
        let mut body = json!({"context": {"client": client}});
        if let (Some(body), Value::Object(fields)) = (body.as_object_mut(), fields) {
            body.extend(fields);
        }
        body
    }

    /// One call to `youtubei/v1/<endpoint>`, as JSON.
    async fn call(&self, endpoint: &str, fields: Value) -> Result<Value, SearchError> {
        let url = format!("{}/youtubei/v1/{endpoint}?prettyPrint=false", self.base_url.trim_end_matches('/'));
        let response = self.client.post(url).header("origin", ORIGIN).json(&self.body(fields)).send().await.map_err(network)?;
        let status = response.status();
        if !status.is_success() {
            return Err(SearchError::Network(format!("status {status}")));
        }
        let text = response.text().await.map_err(network)?;
        // A 200 that is not JSON (a consent or anti-bot page) is a shape the parser does not know.
        serde_json::from_str(&text).map_err(|_| SearchError::Changed)
    }

    /// The search itself; [`Searcher::search`] puts the deadline around both calls.
    async fn fetch(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let found = found_in(&self.call("search", json!({"query": query})).await?)?;
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<&str> = found.iter().map(|(id, _)| id.as_str()).collect();
        let details = details_in(&self.call("music/get_queue", json!({"videoIds": ids})).await?)?;
        Ok(found.into_iter().filter_map(|(id, kind)| details.get(&id).map(|d| d.result(id, kind))).collect())
    }
}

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
fn text_of(field: &Value) -> Option<String> {
    if let Some(text) = field["simpleText"].as_str() {
        return Some(text.to_string());
    }
    let runs = field["runs"].as_array()?;
    Some(runs.iter().filter_map(|run| run["text"].as_str()).collect())
}

/// What a YouTube Music video type is, by an explicit list: the art track (`ATV`) is a song; the
/// official video (`OMV`), anyone's upload (`UGC`) and an official channel's other uploads
/// (`OFFICIAL_SOURCE_MUSIC`, a "Vídeo" on YouTube Music's own page) are videos. Any other type
/// (`PODCAST_EPISODE`, say), or none (artists, albums, playlists, profiles), is left out.
pub(crate) fn kind_of(video_type: &str) -> Option<ResultKind> {
    match video_type {
        "MUSIC_VIDEO_TYPE_ATV" => Some(ResultKind::Song),
        "MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_UGC" | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" => Some(ResultKind::Video),
        _ => None,
    }
}

/// The song or video a `{"runs": [...]}` title links to: the first run's watch endpoint, as
/// (id, kind). `None` when it links nowhere to watch, or to a type [`kind_of`] leaves out.
fn watched(title: &Value) -> Option<(String, ResultKind)> {
    let watch = title["runs"].as_array()?.iter().find_map(|run| run["navigationEndpoint"].get("watchEndpoint"))?;
    let id = watch["videoId"].as_str().filter(|id| !id.is_empty())?;
    let kind = kind_of(watch.pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")?.as_str()?)?;
    Some((id.to_string(), kind))
}

/// The items a search section may hold besides results, which the parser knows it may skip.
const SKIPPED_ITEMS: [&str; 3] = ["didYouMeanRenderer", "showingResultsForRenderer", "messageRenderer"];

/// The songs and videos of a search answer, as (id, kind), in order, without repeats, at most
/// [`MAX_RESULTS`]: the top result's card (`musicCardShelfRenderer`) first, then the items of each
/// `itemSectionRenderer` or `musicShelfRenderer`.
/// - No `tabbedSearchResultsRenderer` section list: `Changed`.
/// - No song nor video, and a section or an item the parser does not know: `Changed`, since results
///   in a renderer it does not read must not look like an empty search. Otherwise no results.
pub(crate) fn found_in(answer: &Value) -> Result<Vec<(String, ResultKind)>, SearchError> {
    let sections = answer
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(SearchError::Changed)?;
    let mut found: Vec<(String, ResultKind)> = Vec::new();
    let mut unknown = false;
    for section in sections {
        if let Some(card) = section.get("musicCardShelfRenderer") {
            found.extend(watched(&card["title"]));
            continue;
        }
        let Some(items) = ["itemSectionRenderer", "musicShelfRenderer"].iter().find_map(|kind| section[*kind]["contents"].as_array()) else {
            unknown = true;
            continue;
        };
        for item in items {
            match item.get("musicResponsiveListItemRenderer") {
                Some(renderer) => found.extend(watched(&renderer["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"])),
                None => unknown |= !SKIPPED_ITEMS.iter().any(|known| item.get(*known).is_some()),
            }
        }
    }
    if found.is_empty() && unknown {
        return Err(SearchError::Changed);
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|(id, _)| seen.insert(id.clone()));
    found.truncate(MAX_RESULTS);
    Ok(found)
}

/// One video as `music/get_queue` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Details {
    title: String,
    channel: String,
    duration_ms: u64,
    thumbnail_url: Option<String>,
}

impl Details {
    fn result(&self, video_id: String, kind: ResultKind) -> SearchResult {
        SearchResult {
            video_id,
            title: self.title.clone(),
            channel: self.channel.clone(),
            duration_ms: self.duration_ms,
            thumbnail_url: self.thumbnail_url.clone(),
            kind,
        }
    }
}

/// One `playlistPanelVideoRenderer` as (id, details); `None` without an id or without a length
/// that is a duration (live streams).
pub(crate) fn panel(renderer: &Value) -> Option<(String, Details)> {
    let id = renderer["videoId"].as_str().filter(|id| !id.is_empty())?.to_string();
    let duration_ms = length_ms(&text_of(&renderer["lengthText"])?)?;
    let details = Details {
        title: text_of(&renderer["title"]).unwrap_or_default(),
        channel: text_of(&renderer["shortBylineText"]).unwrap_or_default(),
        duration_ms,
        thumbnail_url: renderer["thumbnail"]["thumbnails"].as_array().and_then(largest),
    };
    Some((id, details))
}

/// The videos a `music/get_queue` answer describes, by id. Each one comes either alone
/// (`playlistPanelVideoRenderer`) or as the primary of a song and its video
/// (`playlistPanelVideoWrapperRenderer`). No `queueDatas`: `Changed`.
pub(crate) fn details_in(answer: &Value) -> Result<HashMap<String, Details>, SearchError> {
    let queue = answer["queueDatas"].as_array().ok_or(SearchError::Changed)?;
    Ok(queue
        .iter()
        .filter_map(|data| {
            let content = &data["content"];
            content.get("playlistPanelVideoRenderer").or_else(|| content.pointer("/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer"))
        })
        .filter_map(panel)
        .collect())
}

#[async_trait]
impl Searcher for YouTubeMusic {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        within(self.deadline, self.fetch(query)).await
    }
}
