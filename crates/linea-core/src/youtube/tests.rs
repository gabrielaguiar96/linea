use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::music::*;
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
            artists: Vec::new(),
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

/// A byline of several artists is one run per artist with a separator run between two, the separator
/// in the request's language (" e " in pt): the artists are the even runs, whatever the separator.
#[tokio::test]
async fn a_byline_of_several_artists_names_each_one() {
    let fake = fake(exhibitionism).await;
    let results = music(&fake.url).search("exhibitionism").await.unwrap();
    let duet = results.iter().find(|r| r.channel == "Vedat Mutlu e Cafe De Anatolia").expect("the fixture's two-artist byline");
    assert_eq!(duet.artists, ["Vedat Mutlu", "Cafe De Anatolia"]);
    assert_eq!(duet.clone().into_item().artists, ["Vedat Mutlu", "Cafe De Anatolia"], "and the queue item keeps them");
    assert!(results.iter().filter(|r| r.channel != duet.channel).all(|r| r.artists.is_empty()), "one name: the byline itself");
    let runs = |texts: &[&str]| serde_json::json!({"runs": texts.iter().map(|t| serde_json::json!({"text": t})).collect::<Vec<_>>()});
    assert_eq!(byline_names(&runs(&["A", ", ", "B", " & ", "C"])), ["A", "B", "C"]);
    assert_eq!(byline_names(&runs(&["Simon & Garfunkel"])), Vec::<String>::new(), "a name with an & in it is one run");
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
    assert_eq!(panel(&live["content"]["playlistPanelVideoRenderer"]), None);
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
    let wrapped = serde_json::json!({"queueDatas": [{"content": {"playlistPanelVideoWrapperRenderer": {
        "primaryRenderer": {"playlistPanelVideoRenderer": song},
        "counterpart": [{"counterpartRenderer": {"playlistPanelVideoRenderer": {"videoId": "other", "lengthText": {"runs": [{"text": "3:38"}]}}}}]}}}]});
    let details = details_in(&wrapped).unwrap();
    assert_eq!(details.keys().collect::<Vec<_>>(), ["FbuYgl5iMrA"], "the primary only, matched by id");
    assert_eq!(details_in(&serde_json::json!({"nothing": []})), Err(SearchError::Changed));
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
        artists: Vec::new(),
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
            from: ItemSource::Innertube,
            artists: Vec::new(),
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
            artists: Vec::new(),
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
