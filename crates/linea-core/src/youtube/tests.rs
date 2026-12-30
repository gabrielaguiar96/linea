use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::home::{sections, shelves, HomeItem, HomeShelf, Opens, Section};
use super::music::*;
use super::radio::{described_songs, songs};
use super::videos::*;
use super::*;

/// Real YouTube Music answers, trimmed by `scripts/fixtures/capture-youtube-music.sh`.
/// "exhibitionism": an album card (no song: left out), then songs, videos, artists, podcast
/// episodes, singles, albums, playlists and profiles. YouTube's own search answers the same query
/// with an age gate and no video at all (task 10, review 1).
const SEARCH_EXHIBITIONISM: &str = include_str!("fixtures/ytm-search-exhibitionism.json");
/// `music/get_queue` for its songs and videos, plus a live stream (`jfKfPfyJRdk`).
const QUEUE_EXHIBITIONISM: &str = include_str!("fixtures/ytm-queue-exhibitionism.json");
/// "Rebecca Black Exhibitionism": the official video as the top result's card, an
/// `OFFICIAL_SOURCE_MUSIC` video, and the song.
const SEARCH_REBECCA: &str = include_str!("fixtures/ytm-search-rebecca.json");
const QUEUE_REBECCA: &str = include_str!("fixtures/ytm-queue-rebecca.json");
/// "Rebecca Black Corsetry": the official video as the top result's card, and the song, which YouTube Music gives an account
/// with no other recording.
const SEARCH_CORSETRY: &str = include_str!("fixtures/ytm-search-corsetry.json");
const QUEUE_CORSETRY: &str = include_str!("fixtures/ytm-queue-corsetry.json");

/// One request as the fake server saw it: the request line and the whole body.
#[derive(Debug, Clone)]
struct Seen {
    line: String,
    head: String,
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
            log.lock().unwrap().push(Seen { line, head: head.clone(), body });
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

fn music(base: &str) -> YouTubeMusic {
    YouTubeMusic::new(base.to_string(), Some("pt-BR".into()))
}

/// The search answer for `/youtubei/v1/search`, the queue answer for `/youtubei/v1/music/get_queue`.
fn exhibitionism(path: &str) -> (u16, &'static str) {
    if path.starts_with("/youtubei/v1/search?") {
        (200, SEARCH_EXHIBITIONISM)
    } else if path.starts_with("/youtubei/v1/music/get_queue?") {
        (200, QUEUE_EXHIBITIONISM)
    } else {
        (404, "{}")
    }
}

fn rebecca(path: &str) -> (u16, &'static str) {
    if path.starts_with("/youtubei/v1/search?") {
        (200, SEARCH_REBECCA)
    } else if path.starts_with("/youtubei/v1/music/get_queue?") {
        (200, QUEUE_REBECCA)
    } else {
        (404, "{}")
    }
}

fn corsetry(path: &str) -> (u16, &'static str) {
    if path.starts_with("/youtubei/v1/search?") {
        (200, SEARCH_CORSETRY)
    } else if path.starts_with("/youtubei/v1/music/get_queue?") {
        (200, QUEUE_CORSETRY)
    } else {
        (404, "{}")
    }
}

fn ids(results: &[SearchResult]) -> Vec<&str> {
    results.iter().map(|r| r.video_id.as_str()).collect()
}

#[test]
fn lengths_read_as_durations() {
    assert_eq!(length_ms("3:34"), Some(214_000));
    assert_eq!(length_ms("1:02:03"), Some(3_723_000));
    assert_eq!(length_ms("0:07"), Some(7_000));
    assert_eq!(length_ms("75:00"), Some(4_500_000), "only the first field may pass 59");
    for bad in ["", "3:", ":34", "ao vivo", "1:2:3:4", "3:3a", "3:99", "3:60", "1:60:00", "33.778:11:52"] {
        assert_eq!(length_ms(bad), None, "{bad:?}");
    }
}

#[tokio::test]
async fn exhibitionism_finds_rebecca_blacks_song_first() {
    let fake = fake(exhibitionism).await;
    let results = music(&fake.url).search("exhibitionism").await.unwrap();
    assert_eq!(
        results[0],
        SearchResult {
            video_id: "FbuYgl5iMrA".into(),
            title: "Exhibitionism".into(),
            channel: "Rebecca Black".into(),
            duration_ms: 218_000,
            // get_queue's largest: the album art, square.
            thumbnail_url: Some(results[0].thumbnail_url.clone().filter(|url| url.contains("=w544-h544")).expect("the 544 × 544 album art")),
            kind: ResultKind::Song,
            pair: None,
        }
    );
    // Songs and videos only, in YouTube Music's order: the album card, the artists, the episodes
    // (which have an id but no video type), singles, albums, playlists and profiles are left out.
    assert_eq!(
        ids(&results),
        ["FbuYgl5iMrA", "_h79SsVMcC0", "B78ZpJ7036E", "GrpjztrP0PY", "7I4Oxu3cFTM", "cEi_Ya8TZzw", "Ee7k4GiQnTM", "cSdPALUDsnw", "VX0Bu_klgvo", "vjBFftpQxxM", "Q7TO91aNNsI", "S3_Pm1Yn0tA", "U8BlNEKq0r8"]
    );
    for episode in ["RIyzL1rA6pQ", "P6ghLDJMpGY", "i0W557DnHho"] {
        assert!(SEARCH_EXHIBITIONISM.contains(episode) && !ids(&results).contains(&episode), "{episode}: a podcast episode is no result");
    }
    let video = &results[1];
    assert_eq!((video.title.as_str(), video.channel.as_str(), video.kind), ("Exhibitionism", "Rebecca Black", ResultKind::Video));
    assert!(video.thumbnail_url.as_deref().is_some_and(|url| url.starts_with("https://i.ytimg.com/vi/_h79SsVMcC0/")), "a video's picture is its still");
    assert_eq!(results.iter().filter(|r| r.kind == ResultKind::Song).count(), 8);
}

#[tokio::test]
async fn the_top_result_card_comes_first() {
    let fake = fake(rebecca).await;
    let results = music(&fake.url).search("Rebecca Black Exhibitionism").await.unwrap();
    assert_eq!(
        ids(&results)[..4],
        ["_h79SsVMcC0", "FbuYgl5iMrA", "e-dgt7IQ3bo", "gFs36oIqltQ"],
        "the card's official video, the song (after an album left out), an official channel's other upload, a fan's"
    );
    assert_eq!(results[0].kind, ResultKind::Video);
    assert_eq!(results[0].duration_ms, 218_000);
    assert_eq!(results[2].kind, ResultKind::Video, "OFFICIAL_SOURCE_MUSIC is a video");
}

#[test]
fn video_types_follow_an_explicit_list() {
    assert_eq!(kind_of("MUSIC_VIDEO_TYPE_ATV"), Some(ResultKind::Song));
    for video in ["MUSIC_VIDEO_TYPE_OMV", "MUSIC_VIDEO_TYPE_UGC", "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC"] {
        assert_eq!(kind_of(video), Some(ResultKind::Video), "{video}");
    }
    for other in ["MUSIC_VIDEO_TYPE_PODCAST_EPISODE", "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK", ""] {
        assert_eq!(kind_of(other), None, "{other}");
    }
}

#[tokio::test]
async fn live_streams_are_left_out() {
    // The live stream's length is "33.778:11:52": no duration, so no result.
    let live = serde_json::from_str::<serde_json::Value>(QUEUE_EXHIBITIONISM).unwrap()["queueDatas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|data| data["content"]["playlistPanelVideoRenderer"]["videoId"] == "jfKfPfyJRdk")
        .cloned()
        .expect("the live stream is in the fixture");
    assert_eq!(described(&live["content"]), None);
    // An id that get_queue describes without a length (or not at all) is left out of the results.
    let mut answer: serde_json::Value = serde_json::from_str(QUEUE_EXHIBITIONISM).unwrap();
    answer["queueDatas"].as_array_mut().unwrap().retain(|data| data["content"]["playlistPanelVideoRenderer"]["videoId"] != "_h79SsVMcC0");
    let details = details_in(&answer).unwrap();
    assert!(!details.contains_key("_h79SsVMcC0") && details.contains_key("FbuYgl5iMrA"));
}

/// `get_queue` with its videos in reverse and one of them (`_h79SsVMcC0`) left without a length.
static QUEUE_REVERSED_ONE_LENGTHLESS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The second call only describes: the order is the search's whatever order `get_queue` answers in,
/// and an id it gives no length is dropped, never searched again.
#[tokio::test]
async fn the_queue_call_keeps_the_search_order_and_drops_an_id_without_a_length() {
    let fake = fake(|path| {
        if path.starts_with("/youtubei/v1/search?") {
            return (200, SEARCH_EXHIBITIONISM);
        }
        let queue = QUEUE_REVERSED_ONE_LENGTHLESS.get_or_init(|| {
            let mut answer: serde_json::Value = serde_json::from_str(QUEUE_EXHIBITIONISM).unwrap();
            let datas = answer["queueDatas"].as_array_mut().unwrap();
            datas.reverse();
            for data in datas.iter_mut() {
                for at in ["/content/playlistPanelVideoRenderer", "/content/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer"] {
                    if let Some(renderer) = data.pointer_mut(at).and_then(|r| r.as_object_mut()) {
                        if renderer.get("videoId").and_then(|id| id.as_str()) == Some("_h79SsVMcC0") {
                            renderer.remove("lengthText");
                        }
                    }
                }
            }
            answer.to_string()
        });
        (200, queue.as_str())
    })
    .await;
    let results = music(&fake.url).search("exhibitionism").await.unwrap();
    assert_eq!(
        ids(&results),
        ["FbuYgl5iMrA", "B78ZpJ7036E", "GrpjztrP0PY", "7I4Oxu3cFTM", "cEi_Ya8TZzw", "Ee7k4GiQnTM", "cSdPALUDsnw", "VX0Bu_klgvo", "vjBFftpQxxM", "Q7TO91aNNsI", "S3_Pm1Yn0tA", "U8BlNEKq0r8"]
    );
    assert_eq!(fake.seen().len(), 2, "two calls, no retry for the id without a length");
}

#[test]
fn a_song_with_its_video_is_read_from_the_wrapper() {
    // get_queue gives a song that has a video as the primary of a wrapper.
    let queue: serde_json::Value = serde_json::from_str(QUEUE_EXHIBITIONISM).unwrap();
    let song = queue["queueDatas"][0]["content"]["playlistPanelVideoRenderer"].clone();
    let mapped = |video_type: &str, map: serde_json::Value| serde_json::json!({"queueDatas": [{"content": {"playlistPanelVideoWrapperRenderer": {
        "primaryRenderer": {"playlistPanelVideoRenderer": song},
        "counterpart": [{"counterpartRenderer": {"playlistPanelVideoRenderer": {"videoId": "other", "lengthText": {"runs": [{"text": "3:38"}]},
            "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": video_type}}}}}}, "segmentMap": map}]}}}]});
    let pair = |video_type: &str, map, kind| {
        let details = details_in(&mapped(video_type, map)).unwrap();
        assert_eq!(details.keys().collect::<Vec<_>>(), ["FbuYgl5iMrA"], "the primary only, matched by id");
        details["FbuYgl5iMrA"].result("FbuYgl5iMrA".into(), kind).pair
    };
    let of = |video_type: &str, kind| pair(video_type, serde_json::Value::Null, kind);
    let clip = Pair { video_id: "other".into(), kind: ResultKind::Video, duration_ms: Some(218_000), thumbnail_url: None, segments: vec![] };
    assert_eq!(of("MUSIC_VIDEO_TYPE_OMV", ResultKind::Song), Some(clip));
    assert_eq!(of("MUSIC_VIDEO_TYPE_ATV", ResultKind::Song), None, "another song is no clip of it");
    assert_eq!(of("MUSIC_VIDEO_TYPE_PODCAST_EPISODE", ResultKind::Song), None, "nothing Linea plays");
    assert_eq!(details_in(&serde_json::json!({"nothing": []})), Err(SearchError::Changed));
    // Its map: the times are texts, and one that is no time takes only its stretch with it. Some maps have no list.
    let one = |own: &str, pair: &str, length: &str| serde_json::json!({"primaryVideoStartTimeMilliseconds": own, "counterpartVideoStartTimeMilliseconds": pair, "durationMilliseconds": length});
    let segments = |map| pair("MUSIC_VIDEO_TYPE_OMV", map, ResultKind::Song).unwrap().segments;
    let (first, third) = (Segment { own_ms: 0, pair_ms: 12_000, length_ms: 60_000 }, Segment { own_ms: 60_000, pair_ms: 92_000, length_ms: 50_000 });
    assert_eq!(segments(serde_json::json!({"segment": [one("0", "12000", "60000"), one("1", "-5", "60000"), one("60000", "92000", "50000")]})), [first, third]);
    assert_eq!(segments(serde_json::json!({})), []);
}

#[tokio::test]
async fn a_search_is_two_fixed_calls() {
    let fake = fake(exhibitionism).await;
    music(&fake.url).search("exhibitionism").await.unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].line.starts_with("POST /youtubei/v1/search?prettyPrint=false "), "{}", seen[0].line);
    assert!(seen[1].line.starts_with("POST /youtubei/v1/music/get_queue?prettyPrint=false "), "{}", seen[1].line);
    let client = serde_json::json!({"clientName": "WEB_REMIX", "clientVersion": YOUTUBE_MUSIC_CLIENT_VERSION, "hl": "pt", "gl": "BR"});
    let search: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(search, serde_json::json!({"context": {"client": client}, "query": "exhibitionism"}), "no filter: songs and videos in one order");
    let queue: serde_json::Value = serde_json::from_str(&seen[1].body).unwrap();
    assert_eq!(queue["context"]["client"], client);
    assert_eq!(queue["videoIds"].as_array().unwrap().len(), 13, "only the kept songs and videos, at most {MAX_RESULTS}");
    assert_eq!(queue["videoIds"][0], "FbuYgl5iMrA");
    for head in [&seen[0].head, &seen[1].head] {
        assert!(head.lines().any(|line| line.eq_ignore_ascii_case("origin: https://music.youtube.com")), "the fixed origin: {head}");
    }
}

#[test]
fn at_most_twenty_ids_go_to_the_queue_call() {
    let items: Vec<serde_json::Value> = (0..30)
        .map(|n| serde_json::json!({"musicResponsiveListItemRenderer": {"flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "t",
            "navigationEndpoint": {"watchEndpoint": {"videoId": format!("id{n}"), "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}}}]}}}]}}))
        .collect();
    let mut answer = search_with(vec![serde_json::json!({"itemSectionRenderer": {"contents": items}})]);
    // A repeat counts once.
    answer["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"]
        .as_array_mut()
        .unwrap()
        .insert(0, serde_json::json!({"musicCardShelfRenderer": {"title": {"runs": [{"text": "t", "navigationEndpoint": {"watchEndpoint": {"videoId": "id3", "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_OMV"}}}}}]}}}));
    let found = found_in(&answer).unwrap();
    assert_eq!(found.len(), MAX_RESULTS);
    assert_eq!(found[0], ("id3".to_string(), ResultKind::Video), "the card first, then never again");
    assert_eq!(found[1].0, "id0");
    assert_eq!(found.iter().filter(|(id, _)| id == "id3").count(), 1);
}

/// A search answer with these sections.
fn search_with(sections: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": sections}}}}]}}})
}

#[tokio::test]
async fn an_unknown_shape_is_changed_not_empty() {
    let fake_shape = fake(|_| (200, r#"{"contents":{"twoColumnSearchResultsRenderer":{}}}"#)).await;
    assert_eq!(music(&fake_shape.url).search("q").await, Err(SearchError::Changed));
    let not_json = fake(|_| (200, "<html>consent</html>")).await;
    assert_eq!(music(&not_json.url).search("q").await, Err(SearchError::Changed));
    // The real answer with its items in a renderer the parser does not read is no empty search.
    let renamed = SEARCH_EXHIBITIONISM.replace("\"musicResponsiveListItemRenderer\"", "\"musicTwoRowItemRenderer\"").replace("\"musicCardShelfRenderer\"", "\"musicNewCardRenderer\"");
    assert_eq!(found_in(&serde_json::from_str(&renamed).unwrap()), Err(SearchError::Changed));
    // A search that answers but whose queue call changed shape.
    let queue_changed = fake(|path| if path.starts_with("/youtubei/v1/search?") { (200, SEARCH_EXHIBITIONISM) } else { (200, "{}") }).await;
    assert_eq!(music(&queue_changed.url).search("q").await, Err(SearchError::Changed));
}

#[tokio::test]
async fn no_songs_nor_videos_is_an_empty_list_with_one_call() {
    // Only things that are no result (an artist, a "did you mean"), in renderers the parser knows.
    let artist = serde_json::json!({"musicResponsiveListItemRenderer": {"flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Rebecca Black"}]}}}]}});
    let answer = search_with(vec![
        serde_json::json!({"itemSectionRenderer": {"contents": [{"didYouMeanRenderer": {}}]}}),
        serde_json::json!({"itemSectionRenderer": {"contents": [artist]}}),
    ]);
    assert_eq!(found_in(&answer), Ok(vec![]));
    assert_eq!(found_in(&search_with(vec![])), Ok(vec![]));
    static EMPTY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    EMPTY.set(search_with(vec![serde_json::json!({"itemSectionRenderer": {"contents": []}})]).to_string()).unwrap();
    let fake = fake(|_| (200, EMPTY.get().unwrap().as_str())).await;
    assert_eq!(music(&fake.url).search("q").await, Ok(vec![]));
    assert_eq!(fake.seen().len(), 1, "nothing to describe: no queue call");
}

#[tokio::test]
async fn server_errors_are_network_errors() {
    let fake = fake(|_| (503, "{}")).await;
    assert!(matches!(music(&fake.url).search("q").await, Err(SearchError::Network(_))));
    let queue_down = fake_queue_down().await;
    assert!(matches!(music(&queue_down.url).search("q").await, Err(SearchError::Network(_))), "either call failing fails the search");
    let refused = refused();
    assert!(matches!(music(&refused.url).search("q").await, Err(SearchError::Network(_))));
}

async fn fake_queue_down() -> Fake {
    fake(|path| if path.starts_with("/youtubei/v1/search?") { (200, SEARCH_EXHIBITIONISM) } else { (500, "{}") }).await
}

#[tokio::test]
async fn the_deadline_covers_both_calls() {
    // The search answers at once; the queue call never does.
    let slow = fake(|path| if path.starts_with("/youtubei/v1/search?") { (200, SEARCH_EXHIBITIONISM) } else { (0, "") }).await;
    let deadline = Duration::from_millis(300);
    let started = Instant::now();
    let outcome = music(&slow.url).with_deadline(deadline).search("q").await;
    assert!(matches!(outcome, Err(SearchError::Network(ref message)) if message.contains("300 ms")), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(slow.seen().len(), 2, "the search answered, the queue call was cut");
}

#[test]
fn search_errors_have_ui_codes() {
    assert_eq!(SearchError::Network("x".into()).code(), "network");
    assert_eq!(SearchError::Changed.code(), "changed");
}

#[tokio::test]
#[ignore]
async fn live_search_finds_rebecca_blacks_song_first() {
    let searcher = YouTubeMusic::new(YOUTUBE_MUSIC_BASE_URL.into(), Some("pt-BR".into()));
    let started = std::time::Instant::now();
    let results = searcher.search("exhibitionism").await.unwrap();
    eprintln!("youtube music live search: {} results in {} ms: {:?}", results.len(), started.elapsed().as_millis(), ids(&results));
    assert_eq!(results.first().map(|r| r.video_id.as_str()), Some("FbuYgl5iMrA"), "{results:#?}");
}

fn result(kind: ResultKind) -> SearchResult {
    SearchResult {
        video_id: "OA2YUsJyQI0".into(),
        title: "Olivia Rodrigo - the cure".into(),
        channel: "Olivia Rodrigo".into(),
        duration_ms: 214_000,
        thumbnail_url: Some("https://i.ytimg.com/vi/OA2YUsJyQI0/hqdefault.jpg".into()),
        kind,
        pair: None,
    }
}

#[test]
fn a_search_result_becomes_a_queue_item() {
    assert_eq!(
        result(ResultKind::Song).into_item(),
        QueueItem {
            video_id: "OA2YUsJyQI0".into(),
            title: Some("Olivia Rodrigo - the cure".into()),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: Some(214_000),
            thumbnail_url: Some("https://i.ytimg.com/vi/OA2YUsJyQI0/hqdefault.jpg".into()),
            unplayable: None,
            pair: None,
            from: ItemSource::Innertube,
        }
    );
}

#[test]
fn a_search_result_comes_back_from_the_ui_as_it_went() {
    let sent = result(ResultKind::Song);
    let back: SearchResult = serde_json::from_value(serde_json::to_value(&sent).unwrap()).unwrap();
    assert_eq!(back, sent);
    // Without a kind (the control CLI's `player choose`), a video.
    let bare = serde_json::json!({"videoId": "a", "title": "t", "channel": "c", "durationMs": 1, "thumbnailUrl": null});
    assert_eq!(serde_json::from_value::<SearchResult>(bare).unwrap().kind, ResultKind::Video);
}

#[tokio::test]
async fn a_refused_url_stays_refused_while_other_servers_start() {
    let refused = refused();
    let mut servers = Vec::new();
    for _ in 0..64 {
        servers.push(fake(exhibitionism).await);
    }
    assert!(servers.iter().all(|server| server.url != refused.url), "no server took the refused port");
    assert!(matches!(music(&refused.url).search("q").await, Err(SearchError::Network(_))));
}

#[test]
fn a_result_without_a_thumbnail_becomes_an_item_without_one() {
    let without = SearchResult { thumbnail_url: None, ..result(ResultKind::Video) };
    assert_eq!(without.into_item().thumbnail_url, None);
}

#[test]
fn the_search_result_keeps_its_wire_names() {
    let song = serde_json::to_value(result(ResultKind::Song)).unwrap();
    assert_eq!((song["videoId"].as_str(), song["kind"].as_str()), (Some("OA2YUsJyQI0"), Some("song")));
    assert_eq!(serde_json::to_value(result(ResultKind::Video)).unwrap()["kind"], "video");
    assert!(song.get("from").is_none(), "one searcher: a result names no backend");
    let item = serde_json::to_value(result(ResultKind::Song).into_item()).unwrap();
    assert_eq!(item["from"], "innertube", "the name queue.json always had");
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
    // Measured (WEB, then WEB_REMIX): "de-AT" as hl makes the search answer 400, so it goes as "de".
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
    let body = YouTubeMusic::new("http://x".into(), Some("en".into())).body(serde_json::json!({"query": "q"}));
    assert_eq!(body["context"]["client"]["hl"], "en");
    assert!(body["context"]["client"].get("gl").is_none());
    let body = YouTubeMusic::new("http://x".into(), None).body(serde_json::json!({"query": "q"}));
    assert!(body["context"]["client"].get("hl").is_none());
}

// YouTube's own video search (the WEB client): the audio sync's search.

/// Real answers of YouTube's video search, trimmed by `scripts/fixtures/capture-youtube-videos.sh`:
/// "Olivia Rodrigo the cure" (6 videos, then a live stream with no length), a query with no results,
/// and the sync's query for the owner's track.
const VIDEOS_SEARCH: &str = include_str!("fixtures/videos-search.json");
const VIDEOS_EMPTY: &str = include_str!("fixtures/videos-empty.json");
const VIDEOS_ROSES: &str = include_str!("fixtures/videos-roses.json");

fn videos(base: &str) -> YouTubeVideos {
    YouTubeVideos::new(base.to_string(), Some("pt-BR".into()))
}

#[tokio::test]
async fn video_results_parse_id_title_channel_duration_thumbnail() {
    let fake = fake(|_| (200, VIDEOS_SEARCH)).await;
    let results = videos(&fake.url).search("Olivia Rodrigo the cure").await.unwrap();
    assert_eq!(
        results[0],
        SearchResult {
            video_id: "9Fnn91hjFQE".into(),
            title: "Olivia Rodrigo - a cura (Ao vivo da The Unraveled Tour)".into(),
            channel: "Olivia Rodrigo".into(),
            duration_ms: 307_000,
            // The largest of the two (360x202, 720x404).
            thumbnail_url: Some("https://i.ytimg.com/vi/9Fnn91hjFQE/hq720.jpg?sqp=-oaymwEXCNAFEJQDSFryq4qpAwkIARUAAIhCGAE=&rs=AOn4CLCgqEtNuCuepZiGg7WpOJBL22ARTA".into()),
            kind: ResultKind::Video,
            pair: None,
        }
    );
    assert_eq!(ids(&results), ["9Fnn91hjFQE", "B402rKl4bUg", "LJTZXZWxEAY", "9hVuwcKjaKk", "LuxizOvIbog", "UbbrZTfjkdk"]);
    assert_eq!(results[2].channel, "BBCRadio1VEVO");
    assert_eq!(results[4].duration_ms, 298_000);
    assert!(results.iter().all(|r| r.kind == ResultKind::Video), "the video search only finds videos");
}

#[test]
fn the_largest_video_thumbnail_wins_wherever_it_is() {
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
async fn live_videos_are_left_out() {
    // The fixture's last video is a live stream: it has no lengthText.
    assert!(VIDEOS_SEARCH.contains("rFZHOHl-L8A"));
    let fake = fake(|_| (200, VIDEOS_SEARCH)).await;
    let results = videos(&fake.url).search("q").await.unwrap();
    assert_eq!(results.len(), 6);
    assert!(results.iter().all(|r| r.video_id != "rFZHOHl-L8A"));
}

/// One call, always the same: the WEB client, its fixed version, the system language, only videos.
#[tokio::test]
async fn a_video_search_is_one_fixed_call() {
    let fake = fake(|_| (200, VIDEOS_EMPTY)).await;
    videos(&fake.url).search("the cure").await.unwrap();
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].line.starts_with("POST /youtubei/v1/search?prettyPrint=false "), "{}", seen[0].line);
    let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "context": {"client": {"clientName": "WEB", "clientVersion": YOUTUBE_WEB_CLIENT_VERSION, "hl": "pt", "gl": "BR"}},
            "query": "the cure",
            "params": "EgIQAQ%3D%3D",
        })
    );
    let body = YouTubeVideos::new("http://x".into(), None).body("q");
    assert!(body["context"]["client"].get("hl").is_none() && body["context"]["client"].get("gl").is_none());
}

#[tokio::test]
async fn an_unknown_video_answer_is_changed_not_empty() {
    let fake_shape = fake(|_| (200, r#"{"contents":{"singleColumnSearchResultsRenderer":{}}}"#)).await;
    assert_eq!(videos(&fake_shape.url).search("q").await, Err(SearchError::Changed));
    let not_json = fake(|_| (200, "<html>consent</html>")).await;
    assert_eq!(videos(&not_json.url).search("q").await, Err(SearchError::Changed));
    // The real answer with its videos in a renderer the parser does not read is no empty search.
    let lockups = fake(|_| (200, VIDEOS_LOCKUPS.get_or_init(|| VIDEOS_SEARCH.replace("\"videoRenderer\"", "\"lockupViewModel\"")).as_str())).await;
    assert_eq!(videos(&lockups.url).search("q").await, Err(SearchError::Changed));
}

/// The real search answer with `lockupViewModel` where it had `videoRenderer`.
static VIDEOS_LOCKUPS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[tokio::test]
async fn no_videos_is_an_empty_list() {
    // The real empty answer: YouTube's "no results" card (backgroundPromoRenderer), no videos.
    let real = fake(|_| (200, VIDEOS_EMPTY)).await;
    assert_eq!(videos(&real.url).search("zqxjv wpfkq").await, Ok(vec![]));
    let empty_sections = fake(|_| (200, r#"{"contents":{"twoColumnSearchResultsRenderer":{"primaryContents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[]}}]}}}}}"#)).await;
    assert_eq!(videos(&empty_sections.url).search("q").await, Ok(vec![]));
}

#[tokio::test]
async fn video_search_errors_are_network_errors_within_the_deadline() {
    let down = fake(|_| (503, "{}")).await;
    assert!(matches!(videos(&down.url).search("q").await, Err(SearchError::Network(_))));
    let refused = refused();
    assert!(matches!(videos(&refused.url).search("q").await, Err(SearchError::Network(_))));
    let silent = fake(|_| (0, "")).await;
    let deadline = Duration::from_millis(300);
    let started = Instant::now();
    let outcome = videos(&silent.url).with_deadline(deadline).search("q").await;
    assert!(matches!(outcome, Err(SearchError::Network(ref message)) if message.contains("300 ms")), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// The sync's query for the owner's track, the artist and the title as Chrome reports them, as
/// YouTube's video search answered it: the official video first, with its 4:17.
#[tokio::test]
async fn the_owners_track_finds_its_official_video_first() {
    let fake = fake(|_| (200, VIDEOS_ROSES)).await;
    let found = videos(&fake.url).search("HarryStylesVEVO Harry Styles - Coming Up Roses (Official Video)").await.unwrap();
    assert_eq!((found[0].video_id.as_str(), found[0].duration_ms), ("M4qX5wzx-wY", 257_000));
    assert_eq!(found[0].title, "Harry Styles - Coming Up Roses (Official Video)");
}

/// The real YouTube, from a residential IP only:
/// `cargo test -p linea-core -- --ignored live_video_search --nocapture`.
#[tokio::test]
#[ignore]
async fn live_video_search_finds_the_owners_official_video() {
    let searcher = YouTubeVideos::new(YOUTUBE_BASE_URL.into(), Some("pt-BR".into()));
    let started = Instant::now();
    let results = searcher.search("HarryStylesVEVO Harry Styles - Coming Up Roses (Official Video)").await.unwrap();
    eprintln!("youtube video live search: {} results in {} ms: {:?}", results.len(), started.elapsed().as_millis(), ids(&results));
    assert_eq!(results.first().map(|r| r.video_id.as_str()), Some("M4qX5wzx-wY"), "{results:#?}");
}

// YouTube Music's Home and its queues: answers its own page gets, read without asking for anything.

/// Real answers, signed out, trimmed by `scripts/fixtures/capture-youtube-music.sh`: the Home, the radio of
/// "Exhibitionism" (its first 8 songs, the seed first) and the album "exhibitionism" finds, by playlist id.
const HOME_SIGNED_OUT: &str = include_str!("fixtures/ytm-home-signed-out.json");
const NEXT_RADIO: &str = include_str!("fixtures/ytm-next-radio.json");
const NEXT_ALBUM: &str = include_str!("fixtures/ytm-next-album.json");
/// An account's Home, written by hand with invented titles, never captured: songs, an album, mixes, a
/// playlist, a video, and what Linea does not play (an episode, an artist, a podcast).
const HOME_ACCOUNT: &str = include_str!("fixtures/ytm-home-account.json");

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// A Home answer with these sections.
fn home_with(sections: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": sections}}}}]}}})
}

fn shelf_with(title: &str, cards: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"musicCarouselShelfRenderer": {"header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": title}]}}}, "contents": cards}})
}

/// The one card of the hand-written Home with this title.
fn account_card(title: &str) -> serde_json::Value {
    let home = json(HOME_ACCOUNT);
    let sections = home.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents").unwrap();
    let mut cards = sections.as_array().unwrap().iter().flat_map(|section| section["musicCarouselShelfRenderer"]["contents"].as_array().into_iter().flatten());
    cards.find(|card| card["musicTwoRowItemRenderer"]["title"]["runs"][0]["text"] == title).unwrap_or_else(|| panic!("no card {title}")).clone()
}

/// A `next` answer with these queue entries.
fn next_with(entries: Vec<serde_json::Value>) -> serde_json::Value {
    next_queue(serde_json::json!({"content": {"playlistPanelRenderer": {"contents": entries}}}))
}

fn next_queue(queue: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"contents": {"singleColumnMusicWatchNextResultsRenderer": {"tabbedRenderer": {"watchNextTabbedResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"musicQueueRenderer": queue}}}]}}}}})
}

/// The entries of the real radio answer.
fn radio_entries() -> Vec<serde_json::Value> {
    let radio = json(NEXT_RADIO);
    let queue = radio.pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer");
    queue.unwrap()["content"]["playlistPanelRenderer"]["contents"].as_array().unwrap().clone()
}

#[test]
fn the_signed_out_home_has_songs_and_playlists() {
    let home = shelves(&json(HOME_SIGNED_OUT)).unwrap();
    assert!(home.len() >= 2, "{home:#?}");
    assert!(home.iter().all(|shelf| !shelf.title.is_empty() && !shelf.items.is_empty()));
    let items: Vec<&HomeItem> = home.iter().flat_map(|shelf| &shelf.items).collect();
    assert!(items.iter().all(|item| !item.title.is_empty() && !item.detail.is_empty()), "{items:#?}");
    assert!(items.iter().all(|item| item.thumbnail_url.as_deref().is_some_and(|url| url.starts_with("https://yt3.googleusercontent.com/"))));
    let song = items.iter().find(|item| item.title == "Até Quando").expect("a song of the fixture");
    assert_eq!(song.opens, Opens::Video { video_id: "W40W7L1fhUM".into(), kind: ResultKind::Song });
    assert_eq!(song.detail, "Natanzinho Lima, Ronaldinho Gaúcho e Tu Musica", "the artists, without the play count");
    assert!(song.thumbnail_url.as_deref().unwrap().contains("=w120-h120"), "the largest");
    let list = items.iter().find(|item| item.title == "Sertanejo de boa").expect("a playlist of the fixture");
    assert_eq!(list.opens, Opens::Collection { id: "RDCLAK5uy_kNueKS0Wo4zrtTFdYSa571cAP4a6z8GcA".into() }, "the playlist its play button plays, not its page (VLRD…)");
    assert_eq!(list.detail, "Ana Castela, Lauana Prado, Matheus & Kauan, Jorge & Mateus");
}

#[test]
fn an_accounts_home_keeps_what_plays_and_drops_the_rest() {
    let home = shelves(&json(HOME_ACCOUNT)).unwrap();
    let titles: Vec<&str> = home.iter().map(|shelf| shelf.title.as_str()).collect();
    assert_eq!(titles, ["Seleção rápida", "Ouça de novo", "Mixes para você", "Suas playlists", "Vídeos para você"], "the shelves of artists and podcasts end empty and go");
    let song = |id: &str| Opens::Video { video_id: id.into(), kind: ResultKind::Song };
    let collection = |id: &str| Opens::Collection { id: id.into() };
    let cards = |shelf: &HomeShelf| shelf.items.iter().map(|item| (item.opens.clone(), item.title.clone(), item.detail.clone())).collect::<Vec<_>>();
    let card = |opens: Opens, title: &str, detail: &str| (opens, title.to_string(), detail.to_string());
    let clip = |id: &str| Opens::Video { video_id: id.into(), kind: ResultKind::Video };
    assert_eq!(
        cards(&home[0]),
        [
            card(song("inventsong3"), "Vento de Areia", ""),
            card(clip("inventclip2"), "Vento de Areia (Clipe)", ""),
            card(collection("OLAK5uy_invented002"), "Casa de Sal", ""),
            card(collection("RDTMAK5uy_invented002"), "Mix da manhã", ""),
        ],
        "the grid's cards have a title alone, and its artist is left out"
    );
    assert_eq!(home[0].items[0].thumbnail_url.as_deref(), Some("https://yt3.googleusercontent.com/song-inventsong3=w226-h226-l90-rj"));
    assert_eq!(
        cards(&home[1]),
        [
            card(song("inventsong1"), "Janela Acesa", "Marés de Vidro"),
            card(song("inventsong2"), "Trem das Nuvens", "Lia Quintal e Os Faróis"),
            card(collection("OLAK5uy_invented001"), "Estação Clara", "Álbum • Lia Quintal"),
            card(collection("OLAK5uy_invented003"), "Mapa do Farol", "Álbum • Lia Quintal"),
        ]
    );
    assert_eq!(
        cards(&home[2]),
        [
            card(collection("RDTMAK5uy_invented001"), "Mix de foco", "Marés de Vidro, Lia Quintal e outros"),
            card(collection("RDAMVMinventsong1"), "Mix de Janela Acesa", "Mix • YouTube Music"),
        ],
        "a mix with a page of its own, and one that only plays"
    );
    assert_eq!(cards(&home[3]), [card(collection("PLinvented001"), "Domingo devagar", "Playlist • 12 músicas")]);
    assert_eq!(cards(&home[4]), [card(clip("inventclip1"), "Janela Acesa (Ao Vivo)", "Marés de Vidro")], "the episode beside it is left out");
    assert_eq!(home[4].items[0].thumbnail_url.as_deref(), Some("https://i.ytimg.com/vi/inventclip1/hqdefault.jpg"));
}

#[test]
fn a_home_of_only_artists_and_podcasts_is_empty_not_changed() {
    let answer = home_with(vec![shelf_with("a", vec![account_card("Lia Quintal")]), shelf_with("b", vec![account_card("Rádio Farol"), account_card("Conversa sobre faróis")])]);
    assert_eq!(shelves(&answer), Ok(vec![]));
}

/// The episodes of an account's Home come in rows of their own shape: known, and nothing Linea plays.
#[test]
fn a_podcasts_episode_is_left_out_whatever_its_row() {
    let watch = serde_json::json!({"watchEndpoint": {"videoId": "inventepis1", "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_PODCAST_EPISODE"}}}});
    let row = serde_json::json!({"musicMultiRowListItemRenderer": {"title": {"runs": [{"text": "Conversa sobre marés"}]}, "onTap": watch}});
    let answer = home_with(vec![shelf_with("a", vec![row])]);
    assert_eq!(shelves(&answer), Ok(vec![]), "not a Home that changed");
    assert_eq!(sections(&answer)[0].cards, [("musicMultiRowListItemRenderer MUSIC_VIDEO_TYPE_PODCAST_EPISODE left-out".to_string(), 1)].into());
}

#[test]
fn an_empty_home_is_an_empty_list() {
    assert_eq!(shelves(&home_with(vec![])), Ok(vec![]));
    assert_eq!(shelves(&home_with(vec![shelf_with("a", vec![])])), Ok(vec![]));
    assert_eq!(shelves(&home_with(vec![serde_json::json!({"musicTastebuilderShelfRenderer": {}})])), Ok(vec![]), "the signed-out page's taste picker");
}

#[test]
fn an_unknown_home_is_changed_not_empty() {
    for answer in ["{}", r#"{"contents":{"twoColumnBrowseResultsRenderer":{}}}"#, r#"{"contents":{"singleColumnBrowseResultsRenderer":{"tabs":[{"tabRenderer":{"content":{}}}]}}}"#] {
        assert_eq!(shelves(&json(answer)), Err(SearchError::Changed), "{answer}");
    }
    // The real Home with its shelves, its cards, or where a card leads, under names the parser does not know.
    for (known, renamed) in [
        (vec!["\"musicCarouselShelfRenderer\""], "\"musicNewShelfRenderer\""),
        (vec!["\"musicTwoRowItemRenderer\"", "\"musicResponsiveListItemRenderer\""], "\"musicNewCardRenderer\""),
        (vec!["\"navigationEndpoint\""], "\"onTap\""),
        (vec!["\"musicCarouselShelfBasicHeaderRenderer\""], "\"musicNewHeaderRenderer\""),
    ] {
        let answer = known.iter().fold(HOME_SIGNED_OUT.to_string(), |text, known| text.replace(known, renamed));
        assert_eq!(shelves(&json(&answer)), Err(SearchError::Changed), "{renamed}");
    }
    // One shelf it can read is a Home, whatever comes with it.
    let answer = home_with(vec![serde_json::json!({"musicNewShelfRenderer": {}}), shelf_with("a", vec![account_card("Domingo devagar"), serde_json::json!({"musicNewCardRenderer": {}})])]);
    let home = shelves(&answer).unwrap();
    assert_eq!((home.len(), home[0].items.len()), (1, 1));
}

/// An album card whose play button plays nothing (not released yet, say) opens nothing in Linea.
#[test]
fn a_collection_without_a_play_button_is_left_out() {
    let mut card = account_card("Estação Clara");
    card["musicTwoRowItemRenderer"].as_object_mut().unwrap().remove("thumbnailOverlay");
    let home = shelves(&home_with(vec![shelf_with("a", vec![card, account_card("Domingo devagar")])])).unwrap();
    assert_eq!(home[0].items.iter().map(|item| item.title.as_str()).collect::<Vec<_>>(), ["Domingo devagar"]);
}

/// The song of a card with no second line has no artist, which is not an empty one: the player takes the page's.
#[test]
fn a_song_whose_card_names_no_artist_has_none_yet() {
    let song = |shelf: usize| shelves(&json(HOME_ACCOUNT)).unwrap()[shelf].items[0].clone().song().unwrap();
    assert_eq!((song(0).title.as_deref(), song(0).channel), (Some("Vento de Areia"), None));
    assert_eq!(song(1).channel.as_deref(), Some("Marés de Vidro"));
}

/// A card that names no video opens nothing: it is one the parser does not know, not a video.
#[test]
fn a_card_with_an_empty_video_id_is_not_a_video() {
    let mut card = account_card("Janela Acesa (Ao Vivo)");
    let id = card.pointer_mut("/musicTwoRowItemRenderer/navigationEndpoint/watchEndpoint/videoId").unwrap();
    *id = "".into();
    assert_eq!(shelves(&home_with(vec![shelf_with("a", vec![card])])), Err(SearchError::Changed));
}

/// The Home is kept on disk (`home.json`) and read back, and the page reads it.
#[test]
fn the_home_keeps_its_wire_names() {
    let home = shelves(&json(HOME_ACCOUNT)).unwrap();
    let wire = serde_json::to_value(&home).unwrap();
    assert_eq!(wire[1]["items"][0]["opens"], serde_json::json!({"type": "video", "videoId": "inventsong1", "kind": "song"}));
    assert_eq!(wire[1]["items"][2]["opens"], serde_json::json!({"type": "collection", "id": "OLAK5uy_invented001"}));
    assert!(wire[1]["items"][0]["thumbnailUrl"].is_string());
    assert_eq!(serde_json::from_value::<Vec<HomeShelf>>(wire).unwrap(), home);
}

#[test]
fn what_a_home_is_made_of_is_said_in_types_and_counts_alone() {
    let answer = json(HOME_ACCOUNT);
    let made = sections(&answer);
    let kept: usize = shelves(&answer).unwrap().iter().map(|shelf| shelf.items.len()).sum();
    let plays = |section: &Section| section.cards.iter().filter(|(card, _)| card.ends_with(" plays")).map(|(_, n)| n).sum::<usize>();
    assert_eq!(made.iter().map(plays).sum::<usize>(), kept);
    assert!(made[0].cards.keys().all(|card| card.split(' ').count() == 3), "{:?}", made[0]);
    // Of a card with a name where a type goes, and of a picture's address, nothing more is said.
    let item = |id: &str, url: &str| serde_json::json!({"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Somebody"}]},
        "navigationEndpoint": {"watchEndpoint": {"videoId": id, "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}},
        "thumbnailRenderer": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": url, "width": 9, "height": 9}]}}}}});
    let mut answer = json(HOME_ACCOUNT);
    *answer.pointer_mut("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents").unwrap() = serde_json::json!([
        {"musicCarouselShelfRenderer": {"contents": [item("x1", "https://www.gstatic.com/a"), item("x2", "https://new.example/somebody"), {"Some Body": {}}]}},
        {"musicImmersiveCarouselShelfRenderer": {}},
    ]);
    let made = serde_json::to_value(sections(&answer)).unwrap();
    assert_eq!(made, serde_json::json!([
        {"section": "musicCarouselShelfRenderer", "cards": {"musicTwoRowItemRenderer MUSIC_VIDEO_TYPE_ATV plays": 2, "other nowhere unknown": 1}, "pictures": {"www.gstatic.com": 1, "new.example refused": 1}},
        {"section": "musicImmersiveCarouselShelfRenderer", "cards": {}, "pictures": {}},
    ]));
}

#[test]
fn a_radio_is_its_songs_without_the_seed() {
    let radio = songs(&json(NEXT_RADIO), Some("FbuYgl5iMrA")).unwrap();
    assert_eq!(ids(&radio), ["JIymmK5-2Is", "FXk4oLgkKL0", "0YBrPK7Ro_w", "nyNm-dVBMoo", "jT2GwoGj8i8", "nt9eiOrDdL0", "9KcnxA36s04"]);
    let first = &radio[0];
    assert_eq!((first.title.as_str(), first.channel.as_str(), first.kind), ("Pistol", "Rebecca Black", ResultKind::Song));
    assert_eq!(first.duration_ms, 195_000);
    assert!(first.thumbnail_url.as_deref().is_some_and(|url| url.contains("=w544-h544")));
    // The seed goes wherever it is, and a radio of nothing else is empty.
    let mut entries = radio_entries();
    entries.push(entries[0].clone());
    assert!(!ids(&songs(&next_with(entries.clone()), Some("FbuYgl5iMrA")).unwrap()).contains(&"FbuYgl5iMrA"));
    assert_eq!(songs(&next_with(vec![entries[0].clone()]), Some("FbuYgl5iMrA")), Ok(vec![]));
}

#[test]
fn a_collection_is_all_its_tracks_in_order() {
    let album = songs(&json(NEXT_ALBUM), None).unwrap();
    assert_eq!(album.len(), 12, "the automix entry after the last track is no song");
    assert_eq!((album[0].video_id.as_str(), album[0].title.as_str(), album[0].kind), ("pu21o4LGtKs", "Anaheim Star", ResultKind::Video));
    assert_eq!((album[11].video_id.as_str(), album[11].duration_ms), ("WcHW89jq1kk", 230_000));
    // Without a seed nothing is taken out, and a playlist that has a song twice plays it twice.
    let mut entries = radio_entries();
    entries.push(entries[0].clone());
    assert_eq!(songs(&next_with(entries), None).unwrap().len(), 9);
}

#[test]
fn songs_come_from_the_wrapper_too_and_streams_and_episodes_are_left_out() {
    let entries = radio_entries();
    let wrapped = serde_json::json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": entries[1], "counterpart": [{"counterpartRenderer": entries[2]}]}});
    let mut stream = entries[3].clone();
    stream["playlistPanelVideoRenderer"].as_object_mut().unwrap().remove("lengthText");
    let mut episode = entries[4].clone();
    *episode.pointer_mut("/playlistPanelVideoRenderer/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType").unwrap() = "MUSIC_VIDEO_TYPE_PODCAST_EPISODE".into();
    assert_eq!(ids(&songs(&next_with(vec![wrapped, stream.clone(), episode.clone()]), None).unwrap()), ["JIymmK5-2Is"], "the song, not its video");
    assert_eq!(songs(&next_with(vec![stream, episode]), None), Ok(vec![]), "known, and nothing Linea plays");
}

#[test]
fn described_songs_come_with_their_other_recording() {
    let entries = radio_entries();
    let wrapped = serde_json::json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": entries[1], "counterpart": [{"counterpartRenderer": entries[2]}]}});
    let described = |contents: Vec<serde_json::Value>| described_songs(&serde_json::json!({"queueDatas": contents.into_iter().map(|content| serde_json::json!({"content": content})).collect::<Vec<_>>()}));
    let got = described(vec![entries[0].clone(), wrapped]).unwrap();
    assert_eq!(ids(&got), [&songs(&next_with(vec![entries[0].clone()]), None).unwrap()[0].video_id, "JIymmK5-2Is"]);
    assert_eq!(got[0].pair, None);
    assert_eq!(described(vec![]), Ok(vec![]));
    assert_eq!(described(vec![serde_json::json!({"newRenderer": {}})]), Err(SearchError::Changed));
    assert_eq!(described_songs(&serde_json::json!({})), Err(SearchError::Changed));
}

#[test]
fn a_list_without_end_is_read_up_to_a_thousand() {
    let entries = vec![radio_entries()[0].clone(); 1_001];
    assert_eq!(songs(&next_with(entries), None).unwrap().len(), 1_000);
}

#[test]
fn an_unknown_queue_is_changed_not_empty() {
    assert_eq!(songs(&json("{}"), None), Err(SearchError::Changed));
    assert_eq!(songs(&next_queue(serde_json::json!({"content": {"newPanelRenderer": {}}})), None), Err(SearchError::Changed));
    for (known, renamed) in [("\"playlistPanelVideoRenderer\"", "\"newVideoRenderer\""), ("\"musicVideoType\"", "\"newVideoType\"")] {
        assert_eq!(songs(&json(&NEXT_RADIO.replace(known, renamed)), None), Err(SearchError::Changed), "{renamed}");
    }
    // What YouTube Music answers for a playlist it does not have (measured): the queue, with no content.
    assert_eq!(songs(&next_queue(serde_json::json!({"header": {}})), None), Ok(vec![]));
    assert_eq!(songs(&next_with(vec![]), None), Ok(vec![]));
    assert_eq!(songs(&next_with(vec![serde_json::json!({"automixPreviewVideoRenderer": {}})]), None), Ok(vec![]));
}

#[test]
fn only_eleven_id_characters_are_a_video_id() {
    for id in ["OA2YUsJyQI0", "JleoAppaxi0", "a-_9ZbcdEF0"] {
        assert!(is_video_id(id), "{id}");
    }
    for not in ["", "abc", "OA2YUsJyQI", "OA2YUsJyQI0x", "../xxxxxxxx", "OA2YUsJyQ 0", "OA2YUsJyQé"] {
        assert!(!is_video_id(not), "{not}");
    }
}

// The other recording of a song YouTube Music said it has none of.

#[tokio::test]
async fn a_song_given_with_no_clip_has_its_official_video_by_the_search() {
    let fake = fake(corsetry).await;
    let clip = music(&fake.url).other_recording("6VQxCgQU8Do", "Corsetry", "Rebecca Black").await.unwrap().expect("its official video");
    assert_eq!((clip.video_id.as_str(), clip.kind, clip.duration_ms), ("vJcFbedIJkk", ResultKind::Video, Some(215_000)));
    assert!(clip.thumbnail_url.is_some_and(|url| url.contains("vJcFbedIJkk")));
    assert_eq!(clip.segments, [], "nobody said how the two go together");
    let seen = fake.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(serde_json::from_str::<Value>(&seen[0].body).unwrap()["query"], "Rebecca Black Corsetry");
    let described = serde_json::from_str::<Value>(&seen[1].body).unwrap()["videoIds"].clone();
    assert_eq!(described.as_array().unwrap().iter().filter(|id| *id == "6VQxCgQU8Do").count(), 1, "the song too, once");
    // And the clip has its song, by the same rule.
    let song = music(&fake.url).other_recording("vJcFbedIJkk", "Corsetry", "Rebecca Black").await.unwrap().expect("its song");
    assert_eq!((song.video_id.as_str(), song.kind), ("6VQxCgQU8Do", ResultKind::Song));
    // Another song of hers in the same answers has none.
    assert_eq!(music(&fake.url).other_recording("ipLo9enSiB4", "Speakerphone", "Rebecca Black").await, Ok(None));
}

#[tokio::test]
async fn a_search_that_failed_does_not_say_there_is_no_other_recording() {
    let gone = refused();
    assert!(matches!(music(&gone.url).other_recording("6VQxCgQU8Do", "Corsetry", "Rebecca Black").await, Err(SearchError::Network(_))));
    let changed = fake(|_| (200, "{}")).await;
    assert_eq!(music(&changed.url).other_recording("6VQxCgQU8Do", "Corsetry", "Rebecca Black").await, Err(SearchError::Changed));
    let no_queue = fake(|path| if path.contains("/search?") { (200, SEARCH_CORSETRY) } else { (503, "{}") }).await;
    assert!(matches!(music(&no_queue.url).other_recording("6VQxCgQU8Do", "Corsetry", "Rebecca Black").await, Err(SearchError::Network(_))));
}

/// A video as `music/get_queue` describes it.
fn described_as(id: &str, video_type: &str, title: &str, artist: &str, length: &str) -> Value {
    json!({"content": {"playlistPanelVideoRenderer": {
        "videoId": id, "title": {"runs": [{"text": title}]}, "shortBylineText": {"runs": [{"text": artist}]}, "lengthText": {"runs": [{"text": length}]},
        "navigationEndpoint": {"watchEndpoint": {"watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": format!("MUSIC_VIDEO_TYPE_{video_type}")}}}},
    }}})
}

/// The other recording of the first of some videos, each its type, title, artist and length.
fn other_of_the_first(videos: &[(&str, &str, &str, &str)]) -> Option<usize> {
    let queue: Vec<Value> = videos.iter().enumerate().map(|(at, (video_type, title, artist, length))| described_as(&at.to_string(), video_type, title, artist, length)).collect();
    super::recording::other_of("0", &details_in(&json!({"queueDatas": queue})).unwrap()).map(|pair| pair.video_id.parse().unwrap())
}

/// Songs and videos as YouTube Music gave them on 2026-12-29, but for the last ones.
#[test]
fn the_official_video_of_the_same_recording_is_its_clip() {
    for (song, video) in [
        (("Flowers", "Miley Cyrus", "3:21"), ("Flowers", "Miley Cyrus", "3:22")),
        (("Envolver", "Anitta", "3:14"), ("Envolver", "Anitta", "3:15")),
        (("Midnight Sky", "Miley Cyrus", "3:44"), ("Midnight Sky", "Miley Cyrus", "3:44")),
        // What says only that it is the clip, and whose; a guest, in the title of one and beside the artist of the other.
        (("Song", "Mara Vale", "3:00"), ("Mara Vale - Song (Official Music Video)", "Mara Vale", "3:01")),
        (("Song", "Mara Vale", "3:00"), ("Song [Official 4K Video]", "Mara Vale", "2:59")),
        (("노래", "마라", "3:00"), ("노래 (Official M/V)", "마라", "3:00")),
        (("Song (part. Ana Lima)", "Mara Vale", "3:00"), ("Song (Clipe Oficial)", "Mara Vale e Ana Lima", "3:00")),
        (("Song (part. Ana Lima)", "Mara Vale", "3:00"), ("Song (Official Video) (part. Ana Lima)", "Mara Vale", "3:00")),
    ] {
        let (song, video) = (("ATV", song.0, song.1, song.2), ("OMV", video.0, video.1, video.2));
        assert_eq!(other_of_the_first(&[song, video]), Some(1), "{song:?} / {video:?}");
        assert_eq!(other_of_the_first(&[video, song]), Some(1), "{video:?} / {song:?}");
    }
}

#[test]
fn a_video_that_may_be_another_recording_is_no_clip() {
    for (song, video) in [
        // Another performance under the very same name; a clip that opens before the song; and longer ones.
        (("Grenade", "Bruno Mars", "3:43"), ("OMV", "Grenade", "Bruno Mars", "3:45")),
        (("Houdini", "Dua Lipa", "3:06"), ("OMV", "Houdini", "Dua Lipa", "3:09")),
        (("M.I.A", "KATSEYE", "2:10"), ("OMV", "M.I.A", "KATSEYE", "2:22")),
        (("101", "Kim Petras", "3:15"), ("OMV", "Kim Petras - 101 (Visualizer)", "Kim Petras", "3:25")),
        // Whatever its length, one that says it is something else.
        (("Grenade", "Bruno Mars", "3:43"), ("OMV", "Bruno Mars - Grenade (lyrics)", "Bruno Mars", "3:43")),
        (("Breakin' Dishes", "Rihanna", "3:29"), ("OMV", "Breakin' Dishes (Control Room)", "Rihanna", "3:29")),
        (("Hips Don't Lie (part. Wyclef Jean)", "Shakira", "3:41"), ("OMV", "Hips Don't Lie (GRAMMYs on CBS)", "Shakira", "3:40")),
        (("アイドル", "YOASOBI", "3:34"), ("OMV", "アイドル (Live)", "YOASOBI", "3:34")),
        (("As It Was", "Harry Styles", "2:48"), ("OMV", "harry styles - as it was // slowed + reverb", "Harry Styles", "2:48")),
        (("vampire", "Olivia Rodrigo", "3:40"), ("OMV", "vampire in the Live Lounge", "Olivia Rodrigo", "3:40")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Mara Vale 'Song' Dance Practice", "Mara Vale", "3:00")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Song - Live at the Hall", "Mara Vale", "3:00")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Song (Official Live Video)", "Mara Vale", "3:00")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Song (Skrillex Remix)", "Mara Vale", "3:00")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Song (Sped Up)", "Mara Vale", "3:00")),
        // Nobody's official video.
        (("New Jeans", "NewJeans", "2:04"), ("OFFICIAL_SOURCE_MUSIC", "New Jeans", "NewJeans", "2:04")),
        (("Breakin' Dishes", "Rihanna", "3:21"), ("UGC", "Rihanna - Breakin' Dishes", "Babysnoop", "3:21")),
        (("Karma Police", "Radiohead", "4:25"), ("UGC", "Karma Police", "Radiohead", "4:25")),
        // Another artist's, or one with a guest the song has not.
        (("Good Luck, Babe!", "Chappell Roan", "3:48"), ("OMV", "Good Luck, Babe!", "Sabrina Carpenter", "3:48")),
        (("Anti-Hero", "Taylor Swift", "3:52"), ("OMV", "Anti-Hero (part. Bleachers)", "Taylor Swift", "3:52")),
        (("Song", "Mara Vale", "3:00"), ("OMV", "Song", "Mara Vale e Ana Lima", "3:00")),
        // The same song again is no other recording.
        (("Song", "Mara Vale", "3:00"), ("ATV", "Song", "Mara Vale", "3:00")),
    ] {
        let song = ("ATV", song.0, song.1, song.2);
        assert_eq!(other_of_the_first(&[song, video]), None, "{song:?} / {video:?}");
        if video.0 != "ATV" {
            assert_eq!(other_of_the_first(&[video, song]), None, "{video:?} / {song:?}");
        }
    }
}

/// The rule over all that the search found for 25 songs. No clip of another recording is taken. Two clips are missed that do
/// start with the song, 2 s shorter than it (As It Was, H5v3kku4y6Q, and Grenade, SR6iYWJxHqs): so long apart, others do not.
#[test]
fn of_25_songs_only_the_ones_whose_clip_is_for_sure_have_it() {
    let mut pairs = Vec::new();
    let found = include_str!("fixtures/ytm-other-recordings.tsv").replace("\r\n", "\n"); // as Git gives it on Windows
    let songs: Vec<&str> = found.split("\n= ").skip(1).collect();
    assert_eq!(songs.len(), 25);
    for answer in songs {
        let (song, videos) = answer.split_once('\n').unwrap();
        let videos: Vec<[&str; 5]> = videos.lines().map(|line| line.split('\t').collect::<Vec<_>>().try_into().unwrap()).collect();
        let entry = |[id, video_type, title, artist, length]: &[&str; 5]| described_as(id, video_type, title, artist, length);
        let described = details_in(&json!({"queueDatas": videos.iter().map(entry).collect::<Vec<_>>()})).unwrap();
        assert!(described.contains_key(song), "{song}");
        pairs.extend(super::recording::other_of(song, &described).map(|clip| (song, clip.video_id)));
    }
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(song, clip)| (*song, clip.as_str())).collect();
    // Corsetry, Envolver, Flowers, Midnight Sky.
    assert_eq!(pairs, [("6VQxCgQU8Do", "vJcFbedIJkk"), ("qu1_lRJ-hPA", "hFCjGiawJi4"), ("BkSSOGNeWTM", "G7KNmW9a75Y"), ("ytiqx4Qrias", "CI75k86plrc")]);
}

/// Two clips that could both be it: nobody says which, and they may not start together ("greedy", 1.4 s apart).
#[test]
fn with_two_that_could_be_it_there_is_none() {
    let (song, one, other) = (("ATV", "greedy", "Tate McRae", "2:12"), ("OMV", "greedy", "Tate McRae", "2:12"), ("OMV", "greedy", "Tate McRae", "2:13"));
    assert_eq!(other_of_the_first(&[song, one]), Some(1));
    assert_eq!(other_of_the_first(&[song, one, other]), None);
    assert_eq!([other_of_the_first(&[one, song, other]), other_of_the_first(&[other, song, one])], [None; 2], "whichever asks");
    assert_eq!(other_of_the_first(&[song, one, ("OMV", "greedy", "Tate McRae", "2:27")]), Some(1), "that one could not");
}

/// The one that asks is itself of a type that says nothing, or nobody describes it.
#[test]
fn an_upload_has_no_other_recording() {
    let video = ("OMV", "Song", "Mara Vale", "3:00");
    assert_eq!(other_of_the_first(&[("UGC", "Song", "Mara Vale", "3:00"), video]), None);
    assert_eq!(super::recording::other_of("gone", &details_in(&serde_json::from_str(QUEUE_CORSETRY).unwrap()).unwrap()), None);
}
