//! The YouTube Data API v3, with the person's own key: `search.list` for the videos (100 units),
//! then `videos.list` for their durations (1 unit). Results keep the search's order; a video with
//! no duration (live, `P0D`; upcoming, none at all) is left out.
use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use crate::player::ItemSource;
use super::{largest, network, within, SearchError, SearchResult, Searcher, MAX_RESULTS, SEARCH_DEADLINE};

pub const DATA_API_BASE_URL: &str = "https://www.googleapis.com";

/// The error reasons that mean Google refused the key for this API. `keyInvalid` and `forbidden`
/// are the YouTube error table's; `API_KEY_INVALID` is the `ErrorInfo` reason of Google's general
/// error model, which answers a bad key with `badRequest` in `errors[]`; `accessNotConfigured`
/// (`SERVICE_DISABLED` in `details[]`) is a key whose project never enabled the Data API: only the
/// key or its project fixes it, so it is a refused key, not a network error.
const KEY_REJECTED: [&str; 5] = ["keyInvalid", "forbidden", "API_KEY_INVALID", "accessNotConfigured", "SERVICE_DISABLED"];

pub struct DataApi {
    base_url: String,
    key: String,
    client: reqwest::Client,
    deadline: Duration,
}

impl DataApi {
    pub fn new(base_url: String, key: String) -> Self {
        DataApi { base_url, key, client: reqwest::Client::new(), deadline: SEARCH_DEADLINE }
    }

    /// The test seam for the search deadline.
    #[cfg(test)]
    pub(crate) fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    /// One GET with the key; a non-2xx answer becomes its [`SearchError`].
    async fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, SearchError> {
        let url = format!("{}{path}", self.base_url.trim_end_matches('/'));
        let response = self
            .client
            .get(url)
            .query(params)
            .query(&[("key", self.key.as_str())])
            .send()
            .await
            .map_err(network)?;
        let status = response.status();
        let text = response.text().await.map_err(network)?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        match body {
            Some(body) if status.is_success() => Ok(body),
            _ if status.is_success() => Err(SearchError::Network("the answer is not JSON".into())),
            body => Err(error_for(status.as_u16(), body.as_ref().unwrap_or(&Value::Null))),
        }
    }
}

/// The error of a non-2xx answer: `quotaExceeded` is the quota, whatever the status (Google sends
/// it with 403); a key reason on a 400 or 403 is a rejected key; anything else is a network error
/// with its status and first reason.
fn error_for(status: u16, body: &Value) -> SearchError {
    let error = &body["error"];
    let reasons: Vec<&str> = ["errors", "details"]
        .iter()
        .filter_map(|list| error[*list].as_array())
        .flatten()
        .filter_map(|entry| entry["reason"].as_str())
        .collect();
    if reasons.contains(&"quotaExceeded") {
        SearchError::Quota
    } else if matches!(status, 400 | 403) && reasons.iter().any(|reason| KEY_REJECTED.contains(reason)) {
        SearchError::KeyRejected
    } else {
        SearchError::Network(format!("status {status} {}", reasons.first().unwrap_or(&"")).trim_end().to_string())
    }
}

/// An ISO 8601 duration (`PT3M34S`, `PT1H2M3S`, `P1DT2H`) in ms; `None` for anything else.
pub(crate) fn iso_duration_ms(text: &str) -> Option<u64> {
    let rest = text.strip_prefix('P')?;
    let (days, time) = match rest.split_once('T') {
        Some((_, "")) => return None,
        Some((days, time)) => (days, time),
        None if rest.is_empty() => return None,
        None => (rest, ""),
    };
    let seconds = units(days, &[('D', 86_400)])?.checked_add(units(time, &[('H', 3_600), ('M', 60), ('S', 1)])?)?;
    seconds.checked_mul(1000)
}

/// `3H2M` with `[('H', 3600), ('M', 60), …]` as seconds: each number needs a unit, in that order.
fn units(text: &str, order: &[(char, u64)]) -> Option<u64> {
    let mut total = 0u64;
    let mut number: Option<u64> = None;
    let mut next = 0;
    for c in text.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(number.unwrap_or(0).checked_mul(10)?.checked_add(u64::from(digit))?);
            continue;
        }
        let at = order[next..].iter().position(|(unit, _)| *unit == c)? + next;
        total = total.checked_add(number.take()?.checked_mul(order[at].1)?)?;
        next = at + 1;
    }
    number.is_none().then_some(total)
}

/// The few entities the Data API puts in titles and channel names (`&#39;`, `&amp;`, …).
fn unescape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let entity = &rest[1..end];
            let c = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = entity.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        match decoded {
            Some((c, length)) => {
                out.push(c);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

impl DataApi {
    /// The search itself; [`Searcher::search`] puts the deadline around it.
    async fn fetch(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let max = MAX_RESULTS.to_string();
        let found = self
            .get(
                "/youtube/v3/search",
                &[("part", "snippet"), ("type", "video"), ("videoEmbeddable", "true"), ("maxResults", &max), ("q", query)],
            )
            .await?;
        let items: Vec<&Value> = found["items"].as_array().into_iter().flatten().filter(|item| item["id"]["videoId"].is_string()).collect();
        if items.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<&str> = items.iter().filter_map(|item| item["id"]["videoId"].as_str()).collect();
        let details = self.get("/youtube/v3/videos", &[("part", "contentDetails"), ("id", &ids.join(","))]).await?;
        // Joined by id: `videos.list` neither keeps the order nor answers for every id.
        let durations: HashMap<&str, u64> = details["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|video| Some((video["id"].as_str()?, iso_duration_ms(video["contentDetails"]["duration"].as_str()?)?)))
            .collect();
        Ok(items
            .into_iter()
            .filter_map(|item| {
                let video_id = item["id"]["videoId"].as_str()?;
                let duration_ms = durations.get(video_id).copied().filter(|&ms| ms > 0)?;
                let snippet = &item["snippet"];
                Some(SearchResult {
                    video_id: video_id.to_string(),
                    title: unescape_html(snippet["title"].as_str().unwrap_or_default()),
                    channel: unescape_html(snippet["channelTitle"].as_str().unwrap_or_default()),
                    duration_ms,
                    thumbnail_url: snippet["thumbnails"].as_object().and_then(|all| largest(all.values())),
                    from: ItemSource::DataApi,
                })
            })
            .take(MAX_RESULTS)
            .collect())
    }
}

#[async_trait]
impl Searcher for DataApi {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        within(self.deadline, self.fetch(query)).await
    }
}
