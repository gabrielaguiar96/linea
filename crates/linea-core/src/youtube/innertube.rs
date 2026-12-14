//! The InnerTube search: the same `youtubei/v1/search` the YouTube web client calls, with no key.
//! Only videos (`params`), in the system language, up to 20; live streams and premieres (no
//! `lengthText`) are left out.
use async_trait::async_trait;
use serde_json::{json, Value};

use super::{http_client, network, SearchError, SearchResult, SearchSource, Searcher, MAX_RESULTS};

pub const INNERTUBE_BASE_URL: &str = "https://www.youtube.com";
/// The WEB client version, fixed (read from youtube.com's `ytcfg` on 2026-12-14). The capture
/// script reads it from here, so the fixtures and the code send the same one.
pub const INNERTUBE_CLIENT_VERSION: &str = "2.20261210.10.00";
/// The search filter "Type: Video", as the web client sends it (already URL-encoded).
const VIDEOS_ONLY: &str = "EgIQAQ%3D%3D";

pub struct InnerTube {
    base_url: String,
    hl: Option<String>,
    gl: Option<String>,
}

impl InnerTube {
    /// `locale` is the system language (`pt-BR`, `pt_BR.UTF-8`, `en`): its language becomes `hl`
    /// and its region, when there is one, `gl`.
    pub fn new(base_url: String, locale: Option<String>) -> Self {
        let (hl, gl) = locale.as_deref().map(language_and_region).unwrap_or_default();
        InnerTube { base_url, hl, gl }
    }

    /// The request body: the WEB client, the fixed version, only videos.
    pub(crate) fn body(&self, query: &str) -> Value {
        let mut client = json!({"clientName": "WEB", "clientVersion": INNERTUBE_CLIENT_VERSION});
        if let Some(hl) = &self.hl {
            client["hl"] = json!(hl);
        }
        if let Some(gl) = &self.gl {
            client["gl"] = json!(gl);
        }
        json!({"context": {"client": client}, "query": query, "params": VIDEOS_ONLY})
    }
}

/// `pt-BR` gives (`pt`, `BR`), `en` gives (`en`, none); `C` or garbage gives neither. A POSIX
/// locale (`pt_BR.UTF-8`) and a script subtag (`zh-Hans-CN`) are read too.
pub(crate) fn language_and_region(locale: &str) -> (Option<String>, Option<String>) {
    let tag = locale.split(['.', '@']).next().unwrap_or_default();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return (None, None);
    }
    let region = parts.find(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()));
    (Some(language.to_ascii_lowercase()), region.map(str::to_ascii_uppercase))
}

/// `"3:34"` → 214 000 ms, `"1:02:03"` → 3 723 000 ms; anything else is `None`.
pub(crate) fn length_ms(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0u64, |seconds, part| {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        seconds.checked_mul(60)?.checked_add(part.parse().ok()?)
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

/// One `videoRenderer` as a result; `None` without an id or a length (live streams, premieres).
fn video(renderer: &Value) -> Option<SearchResult> {
    let video_id = renderer["videoId"].as_str().filter(|id| !id.is_empty())?.to_string();
    let duration_ms = length_ms(renderer["lengthText"]["simpleText"].as_str()?)?;
    let thumbnail_url = renderer["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|all| all.iter().max_by_key(|t| t["width"].as_u64().unwrap_or(0) * t["height"].as_u64().unwrap_or(0)))
        .and_then(|t| t["url"].as_str())
        .map(str::to_string);
    Some(SearchResult {
        video_id,
        title: text_of(&renderer["title"]).unwrap_or_default(),
        channel: text_of(&renderer["ownerText"]).or_else(|| text_of(&renderer["longBylineText"])).unwrap_or_default(),
        duration_ms,
        thumbnail_url,
        from: SearchSource::Innertube,
    })
}

/// The videos in an InnerTube search answer. `Err(Changed)` when the answer has no
/// `twoColumnSearchResultsRenderer`; a known shape without videos is an empty list.
fn results_from(answer: &Value) -> Result<Vec<SearchResult>, SearchError> {
    let sections = answer
        .pointer("/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(SearchError::Changed)?;
    Ok(sections
        .iter()
        .filter_map(|section| section["itemSectionRenderer"]["contents"].as_array())
        .flatten()
        .filter_map(|item| item.get("videoRenderer"))
        .filter_map(video)
        .take(MAX_RESULTS)
        .collect())
}

#[async_trait]
impl Searcher for InnerTube {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let url = format!("{}/youtubei/v1/search?prettyPrint=false", self.base_url.trim_end_matches('/'));
        let response = http_client()?.post(url).json(&self.body(query)).send().await.map_err(network)?;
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
