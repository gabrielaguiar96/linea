//! The lyrics YouTube Music shows for a video, by the video's own id: the last layer (spec 4.3), text without times. Two
//! calls, with no key and nobody signed in: `next` says which page has the lyrics, and `browse` reads it.
use async_trait::async_trait;
use serde_json::{json, Value};

use super::provider::{LyricsProvider, ProviderError, ProviderHit};
use super::{parse_plain_lines, plain_to_wire_line};
use crate::types::{LyricDocument, LyricsTrackRequest};
use crate::youtube::{SearchError, YouTubeMusic};

pub const YTM_SOURCE: &str = "ytm";
const LYRICS_PAGE: &str = "MUSIC_PAGE_TYPE_TRACK_LYRICS";

/// Over the same client, address and version as the 🔍's search.
pub struct YtmLyrics(YouTubeMusic);

impl YtmLyrics {
    pub fn new(music: YouTubeMusic) -> Self {
        Self(music)
    }
}

impl From<SearchError> for ProviderError {
    fn from(error: SearchError) -> Self {
        match error {
            SearchError::Network(said) => ProviderError::Http(said),
            SearchError::Changed => ProviderError::Changed("not JSON".into()),
        }
    }
}

#[async_trait]
impl LyricsProvider for YtmLyrics {
    fn name(&self) -> &'static str {
        YTM_SOURCE
    }

    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        let Some(video_id) = &track.video_id else { return Ok(None) };
        let Some(page) = lyrics_page(&self.0.call("next", json!({ "videoId": video_id })).await?)? else { return Ok(None) };
        let text = lyrics_text(&self.0.call("browse", json!({ "browseId": page })).await?)?;
        let lines: Vec<_> = parse_plain_lines(&text).into_iter().map(plain_to_wire_line).collect();
        if lines.is_empty() {
            return Ok(None);
        }
        let document = LyricDocument {
            source: YTM_SOURCE.into(),
            track_title: track.title.clone(),
            artist: track.artist.clone(),
            lines,
            ..Default::default()
        };
        Ok(Some(ProviderHit { document, exact: true, duration_ms: None, unanswered: false, instrumental: false, others: Vec::new() }))
    }
}

/// The page of a video's lyrics, by a `next` answer; `None` when its tab leads nowhere (`unselectable`) or there is none.
pub(crate) fn lyrics_page(answer: &Value) -> Result<Option<String>, ProviderError> {
    let tabs = answer
        .pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs")
        .and_then(Value::as_array)
        .ok_or_else(|| ProviderError::Changed("`next` has no tabs".into()))?;
    let page = tabs.iter().map(|tab| &tab["tabRenderer"]).filter(|tab| tab["unselectable"] != true).find_map(|tab| {
        let page = &tab["endpoint"]["browseEndpoint"];
        let kind = page.pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")?;
        (kind == LYRICS_PAGE).then(|| page["browseId"].as_str())?
    });
    Ok(page.map(String::from))
}

/// The text of a page of lyrics. Its footer names who YouTube has it from, and is no part of it.
pub(crate) fn lyrics_text(answer: &Value) -> Result<String, ProviderError> {
    let sections = answer.pointer("/contents/sectionListRenderer/contents").and_then(Value::as_array);
    let runs = sections.and_then(|all| all.iter().find_map(|section| section.pointer("/musicDescriptionShelfRenderer/description/runs")?.as_array()));
    let runs = runs.ok_or_else(|| ProviderError::Changed("the page of the lyrics has none".into()))?;
    Ok(runs.iter().filter_map(|run| run["text"].as_str()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const NEXT: &str = include_str!("fixtures/ytm-next.json");
    const NO_LYRICS: &str = include_str!("fixtures/ytm-no-lyrics.json");
    const BROWSE: &str = include_str!("fixtures/ytm-browse.json");

    /// A YouTube Music that answers `next` and `browse` with these, and what it was asked.
    async fn music(next: &'static str, browse: &'static str) -> (YtmLyrics, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (mut request, mut piece) = (Vec::new(), [0u8; 4096]);
                // The body comes after the head, in one more piece or in the same: it ends with the request's own brace.
                while !String::from_utf8_lossy(&request).split_once("\r\n\r\n").is_some_and(|(_, body)| serde_json::from_str::<Value>(body).is_ok()) {
                    match socket.read(&mut piece).await {
                        Ok(n) if n > 0 => request.extend_from_slice(&piece[..n]),
                        _ => break,
                    }
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let (head, body) = request.split_once("\r\n\r\n").unwrap_or_default();
                let next_one = head.contains("/youtubei/v1/next?");
                let body: Value = serde_json::from_str(body).unwrap_or_default();
                kept.lock().unwrap().push(format!("{} {}", if next_one { "next" } else { "browse" }, body[if next_one { "videoId" } else { "browseId" }].as_str().unwrap_or("?")));
                let answer = if next_one { next } else { browse };
                let _ = socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await;
            }
        });
        (YtmLyrics::new(YouTubeMusic::new(url, None)), asked)
    }

    fn track(video_id: Option<&str>) -> LyricsTrackRequest {
        LyricsTrackRequest { title: "a title".into(), artist: "an artist".into(), featured_artists: vec![], album: None, duration_ms: None, video_id: video_id.map(String::from), source_url: None }
    }

    #[tokio::test]
    async fn ytm_lyrics_are_unsynced_lines() {
        let (ytm, asked) = music(NEXT, BROWSE).await;
        let hit = ytm.fetch(&track(Some("lineaTest01"))).await.unwrap().expect("lyrics");
        let lines: Vec<_> = hit.document.lines.iter().map(|line| (line.text.as_str(), line.timestamp_ms)).collect();
        assert_eq!(lines, [("invented line one", None), ("invented line two", None), ("invented line three", None), ("invented line four", None)]);
        assert_eq!((hit.exact, hit.document.synced, hit.document.source.as_str()), (true, false, "ytm"));
        assert_eq!(*asked.lock().unwrap(), ["next lineaTest01", "browse MPLYt_lineaTest01"]);
    }

    #[tokio::test]
    async fn a_video_with_no_lyrics_is_a_clean_miss() {
        let (ytm, asked) = music(NO_LYRICS, "").await;
        assert_eq!(ytm.fetch(&track(Some("lineaTest02"))).await, Ok(None));
        assert_eq!(asked.lock().unwrap().len(), 1, "a tab that leads nowhere is not followed");
        assert_eq!(lyrics_page(&json!({"contents": {"singleColumnMusicWatchNextResultsRenderer": {"tabbedRenderer": {"watchNextTabbedResultsRenderer": {"tabs": []}}}}})), Ok(None));
    }

    #[tokio::test]
    async fn without_a_video_id_nobody_is_asked() {
        let (ytm, asked) = music(NEXT, BROWSE).await;
        assert_eq!(ytm.fetch(&track(None)).await, Ok(None));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn ytm_unknown_shape_is_changed() {
        for (next, browse) in [("{}", BROWSE), ("<html>", BROWSE), (NEXT, "{}"), (NEXT, r#"{"contents": {"sectionListRenderer": {"contents": [{"newRenderer": {}}]}}}"#)] {
            let (ytm, _) = music(next, browse).await;
            assert!(matches!(ytm.fetch(&track(Some("lineaTest01"))).await, Err(ProviderError::Changed(_))), "{next} {browse}");
        }
    }

    /// The real one: `cargo test -p linea-core -- --ignored ytm_live`, from a residential IP.
    #[tokio::test]
    #[ignore]
    async fn ytm_live_lyrics_for_a_known_video() {
        let ytm = YtmLyrics::new(YouTubeMusic::new(crate::youtube::YOUTUBE_MUSIC_BASE_URL.into(), None));
        let started = std::time::Instant::now();
        let hit = ytm.fetch(&track(Some("OA2YUsJyQI0"))).await.unwrap().expect("lyrics");
        println!("{} lines in {} ms", hit.document.lines.len(), started.elapsed().as_millis());
        assert!(hit.document.lines.len() > 10);
        assert_eq!(ytm.fetch(&track(Some("jNQXAC9IVRw"))).await, Ok(None), "a video that is no song");
    }
}
