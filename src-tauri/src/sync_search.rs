//! The sync's audio when it comes from YouTube: the equivalent upload is found by the same search
//! as the 🔍, YouTube Music's (`linea_core::youtube::YouTubeMusic`), and its audio is downloaded by
//! yt-dlp. That search replaced yt-dlp's own (`ytsearch5`), measured at 7.2–7.4 s a call on the Mac
//! against about 1 s (task 10): there is no fallback from one to the other. Which result carries
//! the same audio is still `pick_equivalent`'s alone; a song (the art track) counts as the studio
//! audio, as a "- Topic" upload did.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use linea_core::youtube::{equivalent_query, ResultKind, SearchResult, Searcher};
use linea_sync::fetch::{pick_equivalent, AudioFetcher, Candidate, FetchError, SourceKind};

/// How many results the rule sees: yt-dlp's `ytsearch5`, the search the rule was measured on
/// (spike: 12/12 browser clips, 10/12 app clips).
const RESULTS: usize = 5;

/// `find` by the YouTube Music search (`searcher`); `known` and `download` by `audio` (yt-dlp).
pub struct SearchedAudio {
    searcher: Arc<dyn Searcher>,
    audio: Arc<dyn AudioFetcher>,
}

impl SearchedAudio {
    pub fn new(searcher: Arc<dyn Searcher>, audio: Arc<dyn AudioFetcher>) -> Self {
        Self { searcher, audio }
    }
}

/// The query: the artist once, then the title with its labels (`equivalent_query`'s rule).
pub(crate) fn query(title: &str, artist: &str) -> String {
    equivalent_query(title, artist)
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
            art_track: r.kind == ResultKind::Song,
        })
        .collect()
}

#[async_trait::async_trait]
impl AudioFetcher for SearchedAudio {
    async fn find(&self, kind: SourceKind, title: &str, artist: &str, duration_ms: u64) -> Result<Option<String>, FetchError> {
        let started = std::time::Instant::now();
        let results = self.searcher.search(&query(title, artist)).await.map_err(|error| FetchError::Failed(format!("youtube music: {error}")))?;
        let candidates = candidates(&results);
        let chosen = pick_equivalent(kind, title, duration_ms, &candidates);
        let ids: Vec<&str> = candidates.iter().map(|c| c.id.as_str()).collect();
        tracing::info!(at_ms = linea_sync::timeline::at_ms(), how = "youtube-music", ms = started.elapsed().as_millis() as u64, ?ids, ?chosen, "sync search");
        Ok(chosen)
    }

    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        self.audio.known(video_id)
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
    impl AudioFetcher for NoAudio {
        async fn find(&self, _: SourceKind, _: &str, _: &str, _: u64) -> Result<Option<String>, FetchError> {
            unreachable!("the search is the app's, never the audio fetcher's")
        }
        fn known(&self, _: &str) -> Result<Option<String>, FetchError> {
            Ok(None)
        }
        async fn download(&self, _: &str, _: &Path) -> Result<PathBuf, FetchError> {
            unreachable!()
        }
    }

    fn result(id: &str, title: &str, channel: &str, duration_ms: u64) -> SearchResult {
        SearchResult { video_id: id.into(), title: title.into(), channel: channel.into(), duration_ms, thumbnail_url: None, kind: ResultKind::Video }
    }

    fn searched(results: Result<Vec<SearchResult>, SearchError>) -> (SearchedAudio, Arc<Fixed>) {
        let fixed = Arc::new(Fixed { results, queries: Mutex::default() });
        (SearchedAudio::new(fixed.clone(), Arc::new(NoAudio)), fixed)
    }

    /// A local YouTube Music that answers with the captured answers of the owner's track
    /// (`scripts/fixtures/capture-youtube-music.sh roses`), and keeps each request body it got.
    fn captured_roses() -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        const SEARCH: &str = include_str!("../../crates/linea-core/src/youtube/fixtures/ytm-search-roses.json");
        const QUEUE: &str = include_str!("../../crates/linea-core/src/youtube/fixtures/ytm-queue-roses.json");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let kept = bodies.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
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
                let answer = if line.contains("/youtubei/v1/search") { SEARCH } else { QUEUE };
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        (url, bodies)
    }

    /// The owner's track (2026-12-15), as Chrome reports it over MPRIS and as YouTube Music answered
    /// the query the app sends for it: the official video is the one, its 4:17 within 2 s of the
    /// 256 440 ms Chrome reports; the song (4:09) is too far.
    #[tokio::test]
    async fn the_owners_track_finds_its_official_video() {
        let (url, bodies) = captured_roses();
        let audio = SearchedAudio::new(Arc::new(linea_core::youtube::YouTubeMusic::new(url, Some("pt-BR".into()))), Arc::new(NoAudio));
        let found = audio.find(SourceKind::Browser, "Harry Styles - Coming Up Roses (Official Video)", "HarryStylesVEVO", 256_440).await.unwrap();
        assert_eq!(found.as_deref(), Some("M4qX5wzx-wY"));
        let search: serde_json::Value = serde_json::from_str(&bodies.lock().unwrap()[0]).unwrap();
        assert_eq!(search["query"], "Harry Styles Coming Up Roses (Official Video)");
    }

    /// A song is the studio audio to the app rule, as a "- Topic" upload was.
    #[tokio::test]
    async fn a_song_is_the_studio_audio() {
        let (audio, _) = searched(Ok(vec![
            result("video", "the cure", "Olivia Rodrigo", 214_000),
            SearchResult { kind: ResultKind::Song, ..result("song", "the cure", "Olivia Rodrigo", 215_000) },
        ]));
        assert_eq!(audio.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap().as_deref(), Some("song"));
    }

    /// The rule sees the first five results only, as it did with `ytsearch5`.
    #[tokio::test]
    async fn only_the_first_five_results_count() {
        let mut results: Vec<SearchResult> = (0..5).map(|i| result(&format!("far{i}"), "Song", "Artist", 100_000)).collect();
        results.push(result("sixth", "Song", "Artist", 200_000));
        let (audio, _) = searched(Ok(results));
        assert_eq!(audio.find(SourceKind::App, "Song", "Artist", 200_000).await.unwrap(), None);
    }

    /// A failed search is the session's `search` failure: nothing else is tried.
    #[tokio::test]
    async fn a_failed_search_is_an_error() {
        let (audio, _) = searched(Err(SearchError::Changed));
        assert!(matches!(audio.find(SourceKind::App, "Song", "Artist", 200_000).await, Err(FetchError::Failed(_))));
    }
}
