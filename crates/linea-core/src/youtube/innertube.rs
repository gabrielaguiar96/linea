//! The InnerTube search: the same `youtubei/v1/search` the YouTube web client calls, with no key.
//! Only videos (`params`), in the system language, up to 20; live streams and premieres (no
//! `lengthText`) are left out.
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use super::{largest, network, within, SearchError, SearchResult, Searcher, MAX_RESULTS, SEARCH_DEADLINE};
use crate::player::ItemSource;

pub const INNERTUBE_BASE_URL: &str = "https://www.youtube.com";
/// The WEB client version, fixed (read from youtube.com's `ytcfg` on 2026-12-14). The capture
/// script reads it from here, so the fixtures and the code send the same one.
pub const INNERTUBE_CLIENT_VERSION: &str = "2.20261210.10.00";
/// The search filter "Type: Video", as the web client sends it (already URL-encoded).
const VIDEOS_ONLY: &str = "EgIQAQ%3D%3D";

/// The `hl` values YouTube offers in its own language menu (`account/account_menu`, read on
/// 2026-12-14). Any other `hl` can make the whole search answer 400 (measured: `de-AT`, `pt-AO`).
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
pub struct InnerTube {
    base_url: String,
    hl: Option<String>,
    gl: Option<String>,
    client: reqwest::Client,
    deadline: Duration,
}

impl InnerTube {
    /// `locale` is the system language (`pt-BR`, `pt_BR.UTF-8`, `en`): it gives `hl` and, when it
    /// has a region, `gl` ([`language_and_region`]).
    pub fn new(base_url: String, locale: Option<String>) -> Self {
        let (hl, gl) = locale.as_deref().map(language_and_region).unwrap_or_default();
        InnerTube { base_url, hl, gl, client: reqwest::Client::new(), deadline: SEARCH_DEADLINE }
    }

    /// The test seam for the search deadline.
    #[cfg(test)]
    pub(crate) fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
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

/// `"3:34"` → 214 000 ms, `"1:02:03"` → 3 723 000 ms; anything else is `None`. Only the first
/// field may be 60 or more (`"75:00"` is fine, `"3:99"` is not).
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
        from: ItemSource::Innertube,
    })
}

/// The videos in an InnerTube search answer.
/// - No `twoColumnSearchResultsRenderer`: `Changed`.
/// - Some `videoRenderer`: the videos (live ones left out, so maybe none).
/// - No `videoRenderer`, but YouTube's "no results" card (`backgroundPromoRenderer`), or nothing in
///   any section: no results.
/// - No `videoRenderer` and something else in a section: `Changed`, since results in a renderer
///   the parser does not read must not look like an empty search.
fn results_from(answer: &Value) -> Result<Vec<SearchResult>, SearchError> {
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
impl Searcher for InnerTube {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        within(self.deadline, self.fetch(query)).await
    }
}
