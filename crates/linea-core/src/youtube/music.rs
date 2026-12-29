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

use super::recording::other_of;
use super::{language_and_region, largest, length_ms, network, text_of, within, Pair, ResultKind, SearchError, SearchResult, Searcher, Segment, MAX_RESULTS, SEARCH_DEADLINE};

pub const YOUTUBE_MUSIC_BASE_URL: &str = "https://music.youtube.com";
/// The WEB_REMIX client version, fixed (the one music.youtube.com sent on 2026-12-15). The capture
/// script reads it from here, so the fixtures and the code send the same one.
pub const YOUTUBE_MUSIC_CLIENT_VERSION: &str = "1.20261213.16.00";
/// YouTube Music answers its own origin; the header is fixed, whatever the base URL.
const ORIGIN: &str = "https://music.youtube.com";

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
    /// has a region, `gl` (`language_and_region`).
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
    pub(crate) async fn call(&self, endpoint: &str, fields: Value) -> Result<Value, SearchError> {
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

    /// The other recording of `video_id`, a song or an official video YouTube Music said it has none of: the search for its
    /// artist and title finds it, and [`other_of`] says whether it is the same recording. `None`: none is for sure. The two
    /// are described in one call, so that both have their names in the same words.
    pub async fn other_recording(&self, video_id: &str, title: &str, artist: &str) -> Result<Option<Pair>, SearchError> {
        within(self.deadline, async {
            let found = found_in(&self.call("search", json!({"query": format!("{artist} {title}").trim()})).await?)?;
            let mut ids: Vec<&str> = found.iter().map(|(id, _)| id.as_str()).filter(|id| *id != video_id).collect();
            if ids.is_empty() {
                return Ok(None);
            }
            ids.push(video_id);
            Ok(other_of(video_id, &details_in(&self.call("music/get_queue", json!({"videoIds": ids})).await?)?))
        })
        .await
    }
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

/// What a video type is when it is the artist's own recording: the art track or the official video, and no upload else.
fn official_kind(video_type: &str) -> Option<ResultKind> {
    match video_type {
        "MUSIC_VIDEO_TYPE_ATV" => Some(ResultKind::Song),
        "MUSIC_VIDEO_TYPE_OMV" => Some(ResultKind::Video),
        _ => None,
    }
}

/// The type YouTube Music gives the video a `watchEndpoint` plays ([`kind_of`]).
pub(crate) fn video_type(watch: &Value) -> Option<&str> {
    watch.pointer("/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")?.as_str()
}

/// The song or video a `{"runs": [...]}` title links to: the first run's watch endpoint, as
/// (id, kind). `None` when it links nowhere to watch, or to a type [`kind_of`] leaves out.
fn watched(title: &Value) -> Option<(String, ResultKind)> {
    let watch = title["runs"].as_array()?.iter().find_map(|run| run["navigationEndpoint"].get("watchEndpoint"))?;
    let id = watch["videoId"].as_str().filter(|id| !id.is_empty())?;
    let kind = kind_of(video_type(watch)?)?;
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
    pub(super) title: String,
    pub(super) channel: String,
    pub(super) duration_ms: u64,
    pub(super) thumbnail_url: Option<String>,
    /// What it is, of the artist's own recordings ([`official_kind`]).
    pub(super) official: Option<ResultKind>,
    pair: Option<Pair>,
}

impl Details {
    pub(crate) fn result(&self, video_id: String, kind: ResultKind) -> SearchResult {
        SearchResult {
            video_id,
            title: self.title.clone(),
            channel: self.channel.clone(),
            duration_ms: self.duration_ms,
            thumbnail_url: self.thumbnail_url.clone(),
            kind,
            pair: self.pair.clone().filter(|pair| pair.kind != kind),
        }
    }
}

/// The song or the video of one queue entry ([`panel_in`]), with its [`Pair`].
pub(crate) fn described(entry: &Value) -> Option<(String, Details)> {
    let (id, details) = panel(panel_in(entry)?)?;
    let pair = pair_in(entry).filter(|pair| pair.video_id != id);
    Some((id, Details { pair, ..details }))
}

/// The other recording of a song and its video (`playlistPanelVideoWrapperRenderer`); `None` when it is not one Linea plays.
fn pair_in(entry: &Value) -> Option<Pair> {
    let counterpart = entry.pointer("/playlistPanelVideoWrapperRenderer/counterpart/0")?;
    let renderer = &counterpart["counterpartRenderer"]["playlistPanelVideoRenderer"];
    let kind = kind_of(video_type(&renderer["navigationEndpoint"]["watchEndpoint"])?)?;
    let (video_id, details) = panel(renderer)?;
    let segments = segments_in(&counterpart["segmentMap"]);
    Some(Pair { video_id, kind, duration_ms: Some(details.duration_ms), thumbnail_url: details.thumbnail_url, segments })
}

/// The stretches of a `segmentMap`, whose times are texts in milliseconds; some maps have no list.
fn segments_in(map: &Value) -> Vec<Segment> {
    let ms = |value: &Value| value.as_str()?.parse().ok();
    let segments = map["segment"].as_array().into_iter().flatten();
    segments
        .filter_map(|one| {
            Some(Segment {
                own_ms: ms(&one["primaryVideoStartTimeMilliseconds"])?,
                pair_ms: ms(&one["counterpartVideoStartTimeMilliseconds"])?,
                length_ms: ms(&one["durationMilliseconds"])?,
            })
        })
        .collect()
}

/// One `playlistPanelVideoRenderer` as (id, details); `None` without an id or without a length
/// that is a duration (live streams).
fn panel(renderer: &Value) -> Option<(String, Details)> {
    let id = renderer["videoId"].as_str().filter(|id| !id.is_empty())?.to_string();
    let duration_ms = length_ms(&text_of(&renderer["lengthText"])?)?;
    let details = Details {
        title: text_of(&renderer["title"]).unwrap_or_default(),
        channel: text_of(&renderer["shortBylineText"]).unwrap_or_default(),
        duration_ms,
        thumbnail_url: renderer["thumbnail"]["thumbnails"].as_array().and_then(largest),
        official: video_type(&renderer["navigationEndpoint"]["watchEndpoint"]).and_then(official_kind),
        pair: None,
    };
    Some((id, details))
}

/// The `playlistPanelVideoRenderer` of one queue entry, which comes either alone or as the primary of a
/// song and its video (`playlistPanelVideoWrapperRenderer`). `None` for any other entry.
pub(crate) fn panel_in(entry: &Value) -> Option<&Value> {
    entry.get("playlistPanelVideoRenderer").or_else(|| entry.pointer("/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer"))
}

/// The videos a `music/get_queue` answer describes, by id ([`panel_in`]). No `queueDatas`: `Changed`.
pub(crate) fn details_in(answer: &Value) -> Result<HashMap<String, Details>, SearchError> {
    let queue = answer["queueDatas"].as_array().ok_or(SearchError::Changed)?;
    Ok(queue
        .iter()
        .filter_map(|data| described(&data["content"]))
        .collect())
}

#[async_trait]
impl Searcher for YouTubeMusic {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        within(self.deadline, self.fetch(query)).await
    }
}
