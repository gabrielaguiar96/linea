//! The sync's audio when it comes from YouTube: the equivalent upload is found by YouTube's own video
//! search (`linea_core::youtube::YouTubeVideos`, the WEB client, one call), and its audio is
//! downloaded by yt-dlp ([`AudioDownload`]). That search replaced yt-dlp's own (`ytsearch5`, removed),
//! measured at 7.2–7.4 s a call on the Mac against about 1 s (task 10): the app and the examples
//! search only this way. Which result carries the same audio is still `pick_equivalent`'s alone.
//!
//! The sync's question is not the 🔍's: it needs the exact upload that is playing (the same length,
//! the same intro), and the 🔍 (YouTube Music) is for the song a person wants. Measured on
//! 2026-12-15 with six official uploads (English, Spanish), 10 spaced calls each, the query being
//! the artist and the title as the browser reports them: the playing video was among the first five
//! results of YouTube's video search in 55 of 60 calls (the 5 misses were YouTube answering "no
//! results"), against 29 of 60 for YouTube Music with its "Videos" filter, which left out three of
//! the six videos most of the time.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use linea_core::youtube::{SearchResult, Searcher};

use super::{pick_equivalent, AudioDownload, AudioFetcher, Candidate, FetchError, SourceKind};

/// How many results the rule sees: yt-dlp's `ytsearch5`, the search the rule was measured on
/// (spike: 12/12 browser clips, 10/12 app clips).
const RESULTS: usize = 5;

/// `find` by the video search (`searcher`); `known` and `download` by `audio` (yt-dlp).
pub struct SearchedAudio {
    searcher: Arc<dyn Searcher>,
    audio: Arc<dyn AudioDownload>,
}

impl SearchedAudio {
    pub fn new(searcher: Arc<dyn Searcher>, audio: Arc<dyn AudioDownload>) -> Self {
        Self { searcher, audio }
    }
}

/// The query yt-dlp was given: the artist, then the title, as the source reports them.
pub(crate) fn query(title: &str, artist: &str) -> String {
    format!("{artist} {title}").trim().to_string()
}

/// The first results, as the rule's candidates.
pub(crate) fn candidates(results: &[SearchResult]) -> Vec<Candidate> {
    results
        .iter()
        .take(RESULTS)
        .map(|r| Candidate {
            id: r.video_id.clone(),
            title: r.title.clone(),
            channel: r.channel.clone(),
            duration_ms: r.duration_ms,
        })
        .collect()
}

#[async_trait::async_trait]
impl AudioFetcher for SearchedAudio {
    async fn find(&self, kind: SourceKind, title: &str, artist: &str, duration_ms: u64) -> Result<Option<String>, FetchError> {
        let started = std::time::Instant::now();
        let results = self.searcher.search(&query(title, artist)).await.map_err(|error| FetchError::Search(error.to_string()))?;
        let candidates = candidates(&results);
        let chosen = pick_equivalent(kind, title, duration_ms, &candidates);
        let ids: Vec<&str> = candidates.iter().map(|c| c.id.as_str()).collect();
        tracing::info!(at_ms = crate::timeline::at_ms(), how = "youtube-videos", ms = started.elapsed().as_millis() as u64, ?ids, ?chosen, "sync search");
        Ok(chosen)
    }

    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        self.audio.known(video_id)
    }

    async fn paused(&self) -> bool {
        self.audio.paused().await
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        self.audio.download(video_id, dir).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::youtube::SearchError;
    use std::sync::Mutex;

    struct Fixed {
        results: Result<Vec<SearchResult>, SearchError>,
        queries: Mutex<Vec<String>>,
    }

    #[async_trait::async_trait]
    impl Searcher for Fixed {
        async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
            self.queries.lock().unwrap().push(query.to_string());
            match &self.results {
                Ok(results) => Ok(results.clone()),
                Err(_) => Err(SearchError::Changed),
            }
        }
    }

    struct NoAudio;
    #[async_trait::async_trait]
    impl AudioDownload for NoAudio {
        fn known(&self, _: &str) -> Result<Option<String>, FetchError> {
            Ok(None)
        }
        async fn paused(&self) -> bool {
            false
        }
        async fn download(&self, _: &str, _: &Path) -> Result<PathBuf, FetchError> {
            unreachable!()
        }
    }

    fn result(id: &str, title: &str, channel: &str, duration_ms: u64) -> SearchResult {
        SearchResult { video_id: id.into(), title: title.into(), channel: channel.into(), duration_ms, thumbnail_url: None, kind: linea_core::youtube::ResultKind::Video, artists: Vec::new(), pair: None }
    }

    fn searched(results: Result<Vec<SearchResult>, SearchError>) -> (SearchedAudio, Arc<Fixed>) {
        let fixed = Arc::new(Fixed { results, queries: Mutex::default() });
        (SearchedAudio::new(fixed.clone(), Arc::new(NoAudio)), fixed)
    }

    /// A local YouTube that answers with the captured answer for the owner's track
    /// (`scripts/fixtures/capture-youtube-videos.sh roses`), and keeps the request body it got.
    fn captured_roses() -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        const SEARCH: &str = include_str!("../../../linea-core/src/youtube/fixtures/videos-roses.json");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let kept = bodies.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                kept.lock().unwrap().push(String::from_utf8(body).unwrap());
                let (status, answer) = if line.starts_with("POST /youtubei/v1/search?") { ("200 OK", SEARCH) } else { ("404 Not Found", "{}") };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        (url, bodies)
    }

    /// The owner's track (2026-12-15), as Chrome reports it over MPRIS: the query is the artist and
    /// the title as they come, and the official video is the one, its 4:17 within 2 s of the
    /// 256 440 ms Chrome reports.
    #[tokio::test]
    async fn the_owners_track_finds_its_official_video() {
        let (url, bodies) = captured_roses();
        let audio = SearchedAudio::new(Arc::new(linea_core::youtube::YouTubeVideos::new(url, Some("pt-BR".into()))), Arc::new(NoAudio));
        let found = audio.find(SourceKind::Browser, "Harry Styles - Coming Up Roses (Official Video)", "HarryStylesVEVO", 256_440).await.unwrap();
        assert_eq!(found.as_deref(), Some("M4qX5wzx-wY"));
        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 1, "one call");
        let search: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
        assert_eq!(search["query"], "HarryStylesVEVO Harry Styles - Coming Up Roses (Official Video)");
        assert_eq!(search["context"]["client"]["clientName"], "WEB");
    }

    /// The query is the artist and the title, trimmed, nothing reworded.
    #[test]
    fn the_query_is_the_artist_and_the_title_as_reported() {
        assert_eq!(query("Harry Styles - Coming Up Roses (Official Video)", "HarryStylesVEVO"), "HarryStylesVEVO Harry Styles - Coming Up Roses (Official Video)");
        assert_eq!(query("the cure", "Olivia Rodrigo"), "Olivia Rodrigo the cure");
        assert_eq!(query("Song", ""), "Song");
    }

    /// YouTube's video search names an art track by its "- Topic" channel: the studio audio, which
    /// the app rule takes within the 2 s, as the search hands it over.
    #[tokio::test]
    async fn a_topic_upload_is_the_studio_audio() {
        let (audio, _) = searched(Ok(vec![
            result("video", "the cure", "Olivia Rodrigo", 214_000),
            result("topic", "the cure", "Olivia Rodrigo - Topic", 215_000),
        ]));
        assert_eq!(audio.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap().as_deref(), Some("topic"));
    }

    /// The rule sees the first five results only, as it did with `ytsearch5`.
    #[tokio::test]
    async fn only_the_first_five_results_count() {
        let mut results: Vec<SearchResult> = (0..5).map(|i| result(&format!("far{i}"), "Song", "Artist", 100_000)).collect();
        results.push(result("sixth", "Song", "Artist", 200_000));
        let (audio, _) = searched(Ok(results));
        assert_eq!(audio.find(SourceKind::App, "Song", "Artist", 200_000).await.unwrap(), None);
    }

    /// A failed search is the session's `search` failure: nothing else is tried, and its error says
    /// the search failed (not yt-dlp, which never searches).
    #[tokio::test]
    async fn a_failed_search_is_an_error() {
        let (audio, _) = searched(Err(SearchError::Changed));
        let error = audio.find(SourceKind::App, "Song", "Artist", 200_000).await.unwrap_err();
        assert!(matches!(&error, FetchError::Search(_)), "{error:?}");
        assert_eq!(error.to_string(), "youtube video search: the search answer changed shape");
    }
}
