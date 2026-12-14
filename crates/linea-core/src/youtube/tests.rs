use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::data_api::*;
use super::innertube::*;
use super::*;

/// A real InnerTube answer, trimmed by `scripts/fixtures/capture-innertube.sh`.
const INNERTUBE_SEARCH: &str = include_str!("fixtures/innertube-search.json");
const INNERTUBE_EMPTY: &str = include_str!("fixtures/innertube-empty.json");
/// Hand-made from the Data API's documented shape (no key to capture with).
const DATA_API_SEARCH: &str = include_str!("fixtures/data-api-search.json");
const DATA_API_VIDEOS: &str = include_str!("fixtures/data-api-videos.json");

/// One request as the fake server saw it: the request line and the whole body.
#[derive(Debug, Clone)]
struct Seen {
    line: String,
    body: String,
}

struct Fake {
    url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Fake {
    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// A local HTTP server: it reads each request whole (headers, then `Content-Length` bytes of
/// body), keeps it, and answers `answer(path)` as `(status, JSON body)`. Status `0` never answers.
async fn fake(answer: fn(&str) -> (u16, &'static str)) -> Fake {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut data = Vec::new();
            let mut buf = [0u8; 8192];
            let (head, body) = loop {
                let n = socket.read(&mut buf).await.unwrap_or(0);
                data.extend_from_slice(&buf[..n]);
                if let Some(end) = find(&data, b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..end]).to_string();
                    let length = head
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    if data.len() >= end + 4 + length || n == 0 {
                        break (head, String::from_utf8_lossy(&data[end + 4..]).to_string());
                    }
                } else if n == 0 {
                    break (String::from_utf8_lossy(&data).to_string(), String::new());
                }
            };
            let line = head.lines().next().unwrap_or_default().to_string();
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
            log.lock().unwrap().push(Seen { line, body });
            let (status, body) = answer(&path);
            if status == 0 {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    });
    Fake { url, seen }
}

/// A base URL where nothing listens, for as long as it lives: its port stays bound without a
/// listen, so a connection is refused and no other test's server can take the port meanwhile
/// (dropping a listener freed the port for the next `fake()` of a test running in parallel).
struct Refused {
    url: String,
    _socket: tokio::net::TcpSocket,
}

fn refused() -> Refused {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    Refused { url, _socket: socket }
}

fn innertube(base: &str) -> InnerTube {
    InnerTube::new(base.to_string(), Some("pt-BR".into()))
}

fn data_api_answer(path: &str) -> (u16, &'static str) {
    if path.starts_with("/youtube/v3/search?") {
        (200, DATA_API_SEARCH)
    } else if path.starts_with("/youtube/v3/videos?") {
        (200, DATA_API_VIDEOS)
    } else {
        (404, "{}")
    }
}

#[tokio::test]
async fn innertube_results_parse_id_title_channel_duration_thumbnail() {
    assert_eq!(length_ms("3:34"), Some(214_000));
    assert_eq!(length_ms("1:02:03"), Some(3_723_000));
    assert_eq!(length_ms("0:07"), Some(7_000));
    assert_eq!(length_ms("75:00"), Some(4_500_000), "only the first field may pass 59");
    for bad in ["", "3:", ":34", "ao vivo", "1:2:3:4", "3:3a", "3:99", "3:60", "1:60:00"] {
        assert_eq!(length_ms(bad), None, "{bad:?}");
    }

    let fake = fake(|_| (200, INNERTUBE_SEARCH)).await;
    let results = innertube(&fake.url).search("Olivia Rodrigo the cure").await.unwrap();
    assert_eq!(
        results[0],
        SearchResult {
            video_id: "9Fnn91hjFQE".into(),
            title: "Olivia Rodrigo - a cura (Ao vivo da The Unraveled Tour)".into(),
            channel: "Olivia Rodrigo".into(),
            duration_ms: 307_000,
            // The largest of the two (360x202, 720x404).
            thumbnail_url: Some("https://i.ytimg.com/vi/9Fnn91hjFQE/hq720.jpg?sqp=-oaymwEXCNAFEJQDSFryq4qpAwkIARUAAIhCGAE=&rs=AOn4CLCgqEtNuCuepZiGg7WpOJBL22ARTA".into()),
            from: ItemSource::Innertube,
        }
    );
    let ids: Vec<_> = results.iter().map(|r| r.video_id.as_str()).collect();
    assert_eq!(ids, ["9Fnn91hjFQE", "B402rKl4bUg", "LJTZXZWxEAY", "9hVuwcKjaKk", "LuxizOvIbog", "UbbrZTfjkdk"]);
    assert_eq!(results[2].channel, "BBCRadio1VEVO");
    assert_eq!(results[4].duration_ms, 298_000);
}

#[test]
fn the_largest_thumbnail_wins_wherever_it_is() {
    // Largest first: picking the last one would pick the small one.
    let renderer = serde_json::json!({
        "videoId": "abc", "title": {"runs": [{"text": "t"}]}, "ownerText": {"runs": [{"text": "c"}]},
        "lengthText": {"simpleText": "3:34"},
        "thumbnail": {"thumbnails": [
            {"url": "https://i.ytimg.com/vi/abc/big.jpg", "width": 720, "height": 404},
            {"url": "https://i.ytimg.com/vi/abc/small.jpg", "width": 360, "height": 202}]},
    });
    assert_eq!(video(&renderer).unwrap().thumbnail_url.as_deref(), Some("https://i.ytimg.com/vi/abc/big.jpg"));
}

#[tokio::test]
async fn live_streams_are_left_out() {
    // The fixture's last video is a live stream: it has no lengthText.
    assert!(INNERTUBE_SEARCH.contains("rFZHOHl-L8A"));
    let fake = fake(|_| (200, INNERTUBE_SEARCH)).await;
    let results = innertube(&fake.url).search("q").await.unwrap();
    assert_eq!(results.len(), 6);
    assert!(results.iter().all(|r| r.video_id != "rFZHOHl-L8A"));
}

#[tokio::test]
async fn innertube_request_is_fixed() {
    let fake = fake(|_| (200, INNERTUBE_EMPTY)).await;
    innertube(&fake.url).search("the cure").await.unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].line.starts_with("POST /youtubei/v1/search?prettyPrint=false "), "{}", seen[0].line);
    let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "context": {"client": {"clientName": "WEB", "clientVersion": INNERTUBE_CLIENT_VERSION, "hl": "pt", "gl": "BR"}},
            "query": "the cure",
            "params": "EgIQAQ%3D%3D",
        })
    );
}

#[test]
fn the_system_language_gives_hl_and_gl() {
    let pair = |hl: Option<&str>, gl: Option<&str>| (hl.map(str::to_string), gl.map(str::to_string));
    // YouTube's own variants when it has them, the bare language when it does not.
    assert_eq!(language_and_region("pt-BR"), pair(Some("pt"), Some("BR")));
    assert_eq!(language_and_region("pt_BR.UTF-8"), pair(Some("pt"), Some("BR")));
    assert_eq!(language_and_region("pt-PT"), pair(Some("pt-PT"), Some("PT")));
    assert_eq!(language_and_region("en"), pair(Some("en"), None));
    assert_eq!(language_and_region("en-US"), pair(Some("en"), Some("US")));
    assert_eq!(language_and_region("en_GB"), pair(Some("en-GB"), Some("GB")));
    assert_eq!(language_and_region("fr-CA"), pair(Some("fr-CA"), Some("CA")));
    assert_eq!(language_and_region("es-419"), pair(Some("es-419"), None));
    assert_eq!(language_and_region("es-MX"), pair(Some("es"), Some("MX")));
    // Measured: "de-AT" as hl makes the search answer 400, so it goes as "de".
    assert_eq!(language_and_region("de-AT"), pair(Some("de"), Some("AT")));
    // Scripts and the codes YouTube spells its own way.
    assert_eq!(language_and_region("sr-Latn-RS"), pair(Some("sr-Latn"), Some("RS")));
    assert_eq!(language_and_region("zh"), pair(Some("zh-CN"), None));
    assert_eq!(language_and_region("zh-Hans-CN"), pair(Some("zh-CN"), Some("CN")));
    assert_eq!(language_and_region("zh-Hant"), pair(Some("zh-TW"), None));
    assert_eq!(language_and_region("zh-Hant-TW"), pair(Some("zh-TW"), Some("TW")));
    assert_eq!(language_and_region("zh_HK"), pair(Some("zh-HK"), Some("HK")));
    assert_eq!(language_and_region("he-IL"), pair(Some("iw"), Some("IL")));
    assert_eq!(language_and_region("nb-NO"), pair(Some("no"), Some("NO")));
    assert_eq!(language_and_region("tl"), pair(Some("fil"), None));
    // A language YouTube does not offer: no hl at all (one it refuses would fail the search).
    assert_eq!(language_and_region("eo"), pair(None, None));
    assert_eq!(language_and_region("ga-IE"), pair(None, Some("IE")));
    assert_eq!(language_and_region("C"), pair(None, None));
    assert_eq!(language_and_region(""), pair(None, None));
    // Without a region, the body has no gl at all; without a language, no hl.
    let body = InnerTube::new("http://x".into(), Some("en".into())).body("q");
    assert_eq!(body["context"]["client"]["hl"], "en");
    assert!(body["context"]["client"].get("gl").is_none());
    let body = InnerTube::new("http://x".into(), None).body("q");
    assert!(body["context"]["client"].get("hl").is_none());
}

#[tokio::test]
async fn an_unknown_shape_is_changed_not_empty() {
    let fake_shape = fake(|_| (200, r#"{"contents":{"singleColumnSearchResultsRenderer":{}}}"#)).await;
    assert_eq!(innertube(&fake_shape.url).search("q").await, Err(SearchError::Changed));
    let not_json = fake(|_| (200, "<html>consent</html>")).await;
    assert_eq!(innertube(&not_json.url).search("q").await, Err(SearchError::Changed));
    // The real answer with its videos in a renderer the parser does not read is no empty search.
    let lockups = fake(|_| (200, INNERTUBE_LOCKUPS.get_or_init(|| INNERTUBE_SEARCH.replace("\"videoRenderer\"", "\"lockupViewModel\"")).as_str())).await;
    assert_eq!(innertube(&lockups.url).search("q").await, Err(SearchError::Changed));
}

/// The real search answer with `lockupViewModel` where it had `videoRenderer`.
static INNERTUBE_LOCKUPS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[tokio::test]
async fn no_results_is_an_empty_list() {
    // The real empty answer: YouTube's "no results" card (backgroundPromoRenderer), no videos.
    let real = fake(|_| (200, INNERTUBE_EMPTY)).await;
    assert_eq!(innertube(&real.url).search("zqxjv wpfkq").await, Ok(vec![]));
    let empty_sections = fake(|_| (200, r#"{"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[]}}]}}}}}"#)).await;
    assert_eq!(innertube(&empty_sections.url).search("q").await, Ok(vec![]));
}

#[tokio::test]
async fn innertube_server_errors_are_network_errors() {
    let fake = fake(|_| (503, "{}")).await;
    assert!(matches!(innertube(&fake.url).search("q").await, Err(SearchError::Network(_))));
    let refused = refused();
    assert!(matches!(innertube(&refused.url).search("q").await, Err(SearchError::Network(_))));
}

#[tokio::test]
async fn data_api_needs_two_calls_and_reads_iso_durations() {
    assert_eq!(iso_duration_ms("PT3M34S"), Some(214_000));
    assert_eq!(iso_duration_ms("PT1H2M3S"), Some(3_723_000));
    assert_eq!(iso_duration_ms("PT45S"), Some(45_000));
    assert_eq!(iso_duration_ms("P1DT2H"), Some(93_600_000));
    assert_eq!(iso_duration_ms("P0D"), Some(0));
    for bad in ["", "3:34", "PT", "PT3X", "T3M", "PT3M34"] {
        assert_eq!(iso_duration_ms(bad), None, "{bad:?}");
    }

    let fake = fake(data_api_answer).await;
    let results = DataApi::new(fake.url.clone(), "k".into()).search("the cure").await.unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 2, "search, then videos");
    let first = &seen[0].line;
    assert!(first.starts_with("GET /youtube/v3/search?"), "{first}");
    for part in ["part=snippet", "type=video", "videoEmbeddable=true", "maxResults=20", "q=the+cure", "key=k"] {
        assert!(first.contains(part), "{part} in {first}");
    }
    let second = &seen[1].line;
    assert!(second.starts_with("GET /youtube/v3/videos?"), "{second}");
    for part in ["part=contentDetails", "id=dataapivid1%2Cdataapivid2%2Cdataapilive", "key=k"] {
        assert!(second.contains(part), "{part} in {second}");
    }
    // The live one (P0D) is left out; the order is the search's, not the videos answer's.
    assert_eq!(
        results,
        vec![
            SearchResult {
                video_id: "dataapivid1".into(),
                title: "Olivia Rodrigo - the cure (Official Video)".into(),
                channel: "Olivia Rodrigo".into(),
                duration_ms: 214_000,
                thumbnail_url: Some("https://i.ytimg.com/vi/dataapivid1/hqdefault.jpg".into()),
                from: ItemSource::DataApi,
            },
            SearchResult {
                video_id: "dataapivid2".into(),
                // The Data API escapes HTML in titles and channel names.
                title: "Don't Stop & Listen: the cure, full set".into(),
                channel: "Rock & Roll Sessions".into(),
                duration_ms: 3_723_000,
                thumbnail_url: Some("https://i.ytimg.com/vi/dataapivid2/hqdefault.jpg".into()),
                from: ItemSource::DataApi,
            },
        ]
    );
}

#[tokio::test]
async fn data_api_with_no_videos_makes_one_call() {
    let fake = fake(|_| (200, r#"{"kind":"youtube#searchListResponse","items":[]}"#)).await;
    assert_eq!(DataApi::new(fake.url.clone(), "k".into()).search("q").await, Ok(vec![]));
    assert_eq!(fake.seen().len(), 1);
}

const QUOTA: &str = r#"{"error":{"code":403,"message":"The request cannot be completed because you have exceeded your <a href=\"/youtube/v3/getting-started#quota\">quota</a>.","errors":[{"message":"quota","domain":"youtube.quota","reason":"quotaExceeded"}]}}"#;

#[tokio::test]
async fn data_api_quota_is_its_own_error() {
    let on_search = fake(|_| (403, QUOTA)).await;
    assert_eq!(DataApi::new(on_search.url.clone(), "k".into()).search("q").await, Err(SearchError::Quota));
    // Google sends it with 403, but the reason decides, whatever the status.
    let other_status = fake(|_| (429, QUOTA)).await;
    assert_eq!(DataApi::new(other_status.url.clone(), "k".into()).search("q").await, Err(SearchError::Quota));
    // The quota can also run out between the two calls.
    let on_videos = fake(|path| if path.starts_with("/youtube/v3/search?") { (200, DATA_API_SEARCH) } else { (403, QUOTA) }).await;
    assert_eq!(DataApi::new(on_videos.url.clone(), "k".into()).search("q").await, Err(SearchError::Quota));
}

#[tokio::test]
async fn a_rejected_key_is_its_own_error() {
    let key_invalid = fake(|_| (400, r#"{"error":{"code":400,"message":"Bad Request","errors":[{"message":"Bad Request","domain":"usageLimits","reason":"keyInvalid"}]}}"#)).await;
    // Google's general error model: the reason is in details[] (ErrorInfo), errors[] says badRequest.
    let api_key_invalid = fake(|_| (400, r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","errors":[{"message":"API key not valid. Please pass a valid API key.","domain":"global","reason":"badRequest"}],"status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#)).await;
    let forbidden = fake(|_| (403, r#"{"error":{"code":403,"message":"Forbidden","errors":[{"message":"Forbidden","domain":"global","reason":"forbidden"}]}}"#)).await;
    // A key whose project never enabled the Data API.
    let disabled = fake(|_| (403, r#"{"error":{"code":403,"message":"YouTube Data API v3 has not been used in project 0 before or it is disabled.","errors":[{"message":"disabled","domain":"usageLimits","reason":"accessNotConfigured"}],"status":"PERMISSION_DENIED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"SERVICE_DISABLED","domain":"googleapis.com"}]}}"#)).await;
    for fake in [key_invalid, api_key_invalid, forbidden, disabled] {
        assert_eq!(DataApi::new(fake.url.clone(), "k".into()).search("q").await, Err(SearchError::KeyRejected));
    }
    // A 4xx with another reason is not a key problem.
    let other = fake(|_| (400, r#"{"error":{"code":400,"errors":[{"reason":"invalidSearchFilter"}]}}"#)).await;
    assert!(matches!(DataApi::new(other.url.clone(), "k".into()).search("q").await, Err(SearchError::Network(_))));
}

#[tokio::test]
async fn a_network_error_never_shows_the_key() {
    let refused = refused();
    let Err(SearchError::Network(message)) = DataApi::new(refused.url.clone(), "sekret".into()).search("q").await else {
        panic!("a refused connection is a network error")
    };
    assert!(!message.contains("sekret"), "{message}");
    let server = fake(|_| (500, "{}")).await;
    let Err(SearchError::Network(message)) = DataApi::new(server.url.clone(), "sekret".into()).search("q").await else {
        panic!("a 500 is a network error")
    };
    assert!(!message.contains("sekret"), "{message}");
}

#[tokio::test]
async fn the_deadline_covers_the_whole_search() {
    let deadline = Duration::from_millis(300);
    // The Data API answers the search, then never answers the durations.
    let data = fake(|path| if path.starts_with("/youtube/v3/search?") { (200, DATA_API_SEARCH) } else { (0, "") }).await;
    let started = Instant::now();
    let outcome = DataApi::new(data.url.clone(), "k".into()).with_deadline(deadline).search("q").await;
    assert!(matches!(outcome, Err(SearchError::Network(_))), "{outcome:?}");
    assert_eq!(data.seen().len(), 2, "the first call answered");
    assert!(started.elapsed() < deadline * 3, "{:?}", started.elapsed());
    // The InnerTube, under the same deadline.
    let inner = fake(|_| (0, "")).await;
    let started = Instant::now();
    let outcome = innertube(&inner.url).with_deadline(deadline).search("q").await;
    assert!(matches!(outcome, Err(SearchError::Network(_))), "{outcome:?}");
    assert!(started.elapsed() < deadline * 3, "{:?}", started.elapsed());
}

#[tokio::test]
async fn the_key_decides_the_backend() {
    for key in [None, Some(""), Some("  ")] {
        let inner = fake(|_| (200, INNERTUBE_EMPTY)).await;
        let data = fake(data_api_answer).await;
        searcher_for(key, innertube(&inner.url), data.url.clone()).search("q").await.unwrap();
        assert_eq!((inner.seen().len(), data.seen().len()), (1, 0), "{key:?} searches the InnerTube");
    }
    let inner = fake(|_| (200, INNERTUBE_EMPTY)).await;
    let data = fake(data_api_answer).await;
    let results = searcher_for(Some("k"), innertube(&inner.url), data.url.clone()).search("q").await.unwrap();
    assert_eq!((inner.seen().len(), data.seen().len()), (0, 2), "a key searches the Data API");
    assert!(results.iter().all(|r| r.from == ItemSource::DataApi));
    // An error from the Data API stays an error: nothing falls back to the InnerTube.
    let inner = fake(|_| (200, INNERTUBE_SEARCH)).await;
    let data = fake(|_| (403, QUOTA)).await;
    let outcome = searcher_for(Some("k"), innertube(&inner.url), data.url.clone()).search("q").await;
    assert_eq!(outcome, Err(SearchError::Quota));
    assert_eq!(inner.seen().len(), 0);
}

#[test]
fn search_errors_have_ui_codes() {
    assert_eq!(SearchError::Network("x".into()).code(), "network");
    assert_eq!(SearchError::Changed.code(), "changed");
    assert_eq!(SearchError::Quota.code(), "quota");
    assert_eq!(SearchError::KeyRejected.code(), "key-rejected");
}

/// The real YouTube, from a residential IP only: `cargo test -p linea-core -- --ignored innertube_live --nocapture`.
#[tokio::test]
#[ignore]
async fn innertube_live_search_finds_a_known_clip() {
    let searcher = InnerTube::new(INNERTUBE_BASE_URL.into(), Some("pt-BR".into()));
    let started = std::time::Instant::now();
    let results = searcher.search("Olivia Rodrigo the cure").await.unwrap();
    eprintln!("innertube live search: {} results in {} ms", results.len(), started.elapsed().as_millis());
    assert!(results.iter().any(|r| r.video_id == "OA2YUsJyQI0"), "{results:#?}");
}

fn result(from: ItemSource) -> SearchResult {
    SearchResult {
        video_id: "OA2YUsJyQI0".into(),
        title: "Olivia Rodrigo - the cure".into(),
        channel: "Olivia Rodrigo".into(),
        duration_ms: 214_000,
        thumbnail_url: Some("https://i.ytimg.com/vi/OA2YUsJyQI0/hqdefault.jpg".into()),
        from,
    }
}

#[test]
fn a_search_result_becomes_a_queue_item() {
    let item = result(ItemSource::DataApi).into_item(1_700_000_000_000);
    assert_eq!(
        item,
        QueueItem {
            video_id: "OA2YUsJyQI0".into(),
            title: Some("Olivia Rodrigo - the cure".into()),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: Some(214_000),
            thumbnail_url: Some("https://i.ytimg.com/vi/OA2YUsJyQI0/hqdefault.jpg".into()),
            unplayable: None,
            from: ItemSource::DataApi,
            fetched_at_ms: 1_700_000_000_000,
        }
    );
    assert_eq!(result(ItemSource::Innertube).into_item(0).from, ItemSource::Innertube);
}

#[test]
fn a_search_result_comes_back_from_the_ui_as_it_went() {
    let sent = result(ItemSource::DataApi);
    let back: SearchResult = serde_json::from_value(serde_json::to_value(&sent).unwrap()).unwrap();
    assert_eq!(back, sent);
}

#[tokio::test]
async fn a_refused_url_stays_refused_while_other_servers_start() {
    let refused = refused();
    let mut servers = Vec::new();
    for _ in 0..64 {
        servers.push(fake(|_| (200, INNERTUBE_EMPTY)).await);
    }
    assert!(servers.iter().all(|server| server.url != refused.url), "no server took the refused port");
    assert!(matches!(innertube(&refused.url).search("q").await, Err(SearchError::Network(_))));
}

#[test]
fn a_result_without_a_thumbnail_becomes_an_item_without_one() {
    let without = SearchResult { thumbnail_url: None, ..result(ItemSource::Innertube) };
    assert_eq!(without.into_item(0).thumbnail_url, None);
}

#[test]
fn the_search_source_keeps_its_wire_names() {
    let innertube = serde_json::to_value(result(ItemSource::Innertube)).unwrap();
    assert_eq!(innertube["from"], "innertube");
    assert_eq!(innertube["videoId"], "OA2YUsJyQI0");
    assert_eq!(serde_json::to_value(result(ItemSource::DataApi)).unwrap()["from"], "data-api");
    // The item a result becomes keeps the same name in queue.json.
    let item = serde_json::to_value(result(ItemSource::DataApi).into_item(5)).unwrap();
    assert_eq!((item["from"].as_str(), item["fetchedAtMs"].as_u64()), (Some("data-api"), Some(5)));
}
