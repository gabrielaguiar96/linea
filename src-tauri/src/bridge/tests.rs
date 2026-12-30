//! Against the real server, on a port the system picks, with requests written by hand: a browser's client would not send
//! most of these.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use linea_core::browser::{extension_id_from_key, BridgeStatus, BrowserCell};
use serde_json::{json, Value};

use super::invite::{offer, Offer};
use super::preference::PreferenceStore;
use super::security::{EXTENSION_ORIGINS, MAX_BODY_BYTES};
use super::server::{start, Served, AGAIN};
use crate::port::Serving;

struct Bridge {
    server: Serving,
    cell: BrowserCell,
    dir: tempfile::TempDir,
    served: Arc<Served>,
}

fn served(cell: &BrowserCell, dir: &tempfile::TempDir) -> Arc<Served> {
    Arc::new(Served::new(cell.clone(), PreferenceStore::open(dir.path())))
}

fn bridge() -> Bridge {
    let (cell, dir) = (BrowserCell::default(), tempfile::tempdir().unwrap());
    let served = served(&cell, &dir);
    let (opened, open) = mpsc::channel();
    start(0, AGAIN, served.clone(), move |serving| opened.send(serving).unwrap());
    Bridge { server: open.try_recv().unwrap(), cell, dir, served }
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().filter_map(|line| line.split_once(": ")).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, value)| value)
    }
}

const EXTENSION: &str = EXTENSION_ORIGINS[0];
const JSON: &str = "application/json";

impl Bridge {
    fn raw(&self, request: &str) -> Answer {
        let mut stream = TcpStream::connect(self.server.host()).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        Answer { status: head[9..12].parse().unwrap(), head: head.into(), body: body.into() }
    }

    fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let headers: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        self.raw(&format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len()))
    }

    /// As the extension asks.
    fn post(&self, path: &str, body: &str) -> Answer {
        self.ask("POST", path, &[("Host", &self.server.host()), ("Origin", EXTENSION), ("Content-Type", JSON)], body)
    }
}

fn report() -> Value {
    json!({
        "v": 1, "tabId": 7, "provider": "youtube", "videoId": "lineaext001", "sessionTitle": "the cure", "sessionArtist": "Olivia Rodrigo",
        "positionMs": 60_000, "positionAtMs": linea_core::playback::now_ms(), "playing": true, "ad": false, "pageVisible": true,
        "windowFocused": true, "hideCaptionsPref": true,
    })
}

#[test]
fn the_bridge_listens_only_on_loopback() {
    let host = bridge().server.host();
    assert!(host.starts_with("127.0.0.1:"), "{host}");
}

#[test]
fn the_extension_report_is_accepted() {
    let bridge = bridge();
    let answer = bridge.post("/v1/report", &report().to_string());
    assert_eq!((answer.status, answer.header("Access-Control-Allow-Origin")), (200, Some(EXTENSION)));
    let state = bridge.cell.state(linea_core::playback::now_ms());
    assert_eq!((state.bridge, state.tabs), (BridgeStatus::On, 1));
}

#[test]
fn a_web_page_is_refused() {
    let (bridge, body) = (bridge(), report().to_string());
    let host = bridge.server.host();
    for origin in [Some("https://www.youtube.com"), Some("null"), Some("chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), None] {
        let mut headers = vec![("Host", host.as_str()), ("Content-Type", JSON)];
        headers.extend(origin.map(|origin| ("Origin", origin)));
        for path in ["/v1/report", "/v1/preferences"] {
            let answer = bridge.ask("POST", path, &headers, &body);
            assert_eq!((answer.status, answer.header("Access-Control-Allow-Origin")), (403, None), "{origin:?} {path}");
        }
    }
    let two = [("Host", host.as_str()), ("Content-Type", JSON), ("Origin", EXTENSION), ("Origin", "https://evil.example")];
    assert_eq!(bridge.ask("POST", "/v1/report", &two, &body).status, 403);
    assert_eq!(bridge.cell.state(linea_core::playback::now_ms()).tabs, 0);
}

#[test]
fn a_rebinding_host_is_refused() {
    let bridge = bridge();
    let host = bridge.server.host();
    let port = host.split_once(':').unwrap().1;
    for host in [format!("evil.example:{port}"), format!("localhost:{port}"), "127.0.0.1".into()] {
        assert_eq!(bridge.ask("POST", "/v1/report", &[("Host", &host), ("Origin", EXTENSION), ("Content-Type", JSON)], &report().to_string()).status, 403, "{host}");
    }
}

#[test]
fn only_json_is_taken() {
    let (bridge, body) = (bridge(), report().to_string());
    let host = bridge.server.host();
    let typed = |kind: &str| bridge.ask("POST", "/v1/report", &[("Host", &host), ("Origin", EXTENSION), ("Content-Type", kind)], &body).status;
    assert_eq!((typed("text/plain"), typed("application/jsonp")), (415, 415));
    assert_eq!(typed("Application/JSON; charset=utf-8"), 200);
    assert_eq!(bridge.ask("POST", "/v1/report", &[("Host", &host), ("Origin", EXTENSION)], &body).status, 415);
}

#[test]
fn the_preflight_only_answers_the_extension() {
    let bridge = bridge();
    let host = bridge.server.host();
    let ask = |origin: &str, path: &str| {
        let asked = [
            ("Host", host.as_str()),
            ("Origin", origin),
            ("Access-Control-Request-Method", "POST"),
            ("Access-Control-Request-Headers", "content-type"),
            ("Access-Control-Request-Private-Network", "true"),
        ];
        bridge.ask("OPTIONS", path, &asked, "")
    };
    for path in ["/v1/report", "/v1/preferences"] {
        let answer = ask(EXTENSION, path);
        assert_eq!((answer.status, answer.header("Access-Control-Allow-Origin")), (204, Some(EXTENSION)));
        assert_eq!((answer.header("Access-Control-Allow-Methods"), answer.header("Access-Control-Allow-Headers")), (Some("POST"), Some("content-type")));
        assert_eq!(answer.header("Access-Control-Allow-Private-Network"), Some("true"));
        let refused = ask("https://evil.example", path);
        assert_eq!(refused.status, 403);
        assert!(!refused.head.to_lowercase().contains("access-control"), "{}", refused.head);
    }
}

#[test]
fn a_big_body_is_refused() {
    let bridge = bridge();
    let padded = |bytes: usize| format!("{}{}", report(), " ".repeat(bytes - report().to_string().len()));
    assert_eq!(bridge.post("/v1/report", &padded(MAX_BODY_BYTES)).status, 200);
    assert_eq!(bridge.post("/v1/report", &padded(MAX_BODY_BYTES + 1)).status, 413);
    // One that does not say its length is counted as it comes.
    let (host, body) = (bridge.server.host(), padded(MAX_BODY_BYTES + 1));
    let chunked = format!("POST /v1/report HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nOrigin: {EXTENSION}\r\nContent-Type: {JSON}\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
    assert_eq!(bridge.raw(&chunked).status, 413);
}

/// The stores and the app update each at its own pace.
#[test]
fn a_newer_extension_is_heard_and_its_news_ignored() {
    let bridge = bridge();
    let mut newer = report();
    (newer["mood"], newer["geometry"]) = ("blue".into(), json!({ "shape": "of another day" }));
    assert_eq!(bridge.post("/v1/report", &newer.to_string()).status, 200);
    assert_eq!(bridge.cell.state(linea_core::playback::now_ms()).tabs, 1);
    assert_eq!(bridge.post("/v1/preferences", r#"{"attachToVideo":false,"size":2}"#).json(), json!({ "attachToVideo": false }));
}

#[test]
fn a_bad_report_is_422() {
    let bridge = bridge();
    let with = |name: &str, value: Value| {
        let mut report = report();
        report[name] = value;
        bridge.post("/v1/report", &report.to_string()).status
    };
    assert_eq!((with("videoId", "../x".into()), with("v", 2.into()), with("playing", Value::Null)), (422, 422, 422));
    assert_eq!(bridge.post("/v1/report", "{not json").status, 422);
    assert_eq!(bridge.cell.state(linea_core::playback::now_ms()).tabs, 0);
}

#[test]
fn the_preference_is_the_apps() {
    let bridge = bridge();
    let ask = |body: &str| bridge.post("/v1/preferences", body);
    assert_eq!(ask("{}").json(), json!({ "attachToVideo": true }), "nobody chose yet");
    assert_eq!(ask(r#"{"attachToVideo":false}"#).json(), json!({ "attachToVideo": false }));
    assert_eq!(ask("{}").json(), json!({ "attachToVideo": false }));
    bridge.served.preferences.settle();
    assert!(!PreferenceStore::open(bridge.dir.path()).get().attach_to_video, "the next run has it");
    assert_eq!(ask(r#"{"attachToVideo":"yes"}"#).status, 422);
    assert_eq!(ask("{}").json(), json!({ "attachToVideo": false }));
}

/// Who has the extension is never told to get it, nor is anybody while the store does not have it.
#[test]
fn only_who_never_had_the_extension_is_invited_to_its_page() {
    let bridge = bridge();
    let met = || {
        bridge.served.preferences.settle();
        PreferenceStore::open(bridge.dir.path()).met()
    };
    assert!(!met());
    assert_eq!(bridge.post("/v1/report", "{}").status, 422);
    assert!(!met(), "that was not the extension's word");
    bridge.post("/v1/report", &report().to_string());
    assert!(met(), "and the next run knows it");
    assert!(PreferenceStore::open(bridge.dir.path()).get().attach_to_video, "nobody chose anything");
    let store = Some("https://store");
    assert_eq!([(store, false), (store, true), (None, false), (None, true)].map(|(page, met)| offer(page, met)), [Offer::New, Offer::Met, Offer::None, Offer::Met]);
    assert_eq!(json!([Offer::New, Offer::Met, Offer::None]), json!(["new", "met", "none"]));
}

#[test]
fn the_reply_carries_no_state() {
    assert_eq!(bridge().post("/v1/report", &report().to_string()).json(), json!({ "ok": true, "attached": false, "hideCaptions": false }));
}

#[test]
fn unknown_routes_are_404() {
    let bridge = bridge();
    for path in ["/", "/video-bounds", "/media-control", "/v1/report/", "/v1/report?x=1"] {
        assert_eq!(bridge.post(path, "{}").status, 404, "{path}");
    }
    let host = bridge.server.host();
    assert_eq!(bridge.ask("GET", "/v1/report", &[("Host", &host), ("Origin", EXTENSION)], "").status, 404);
}

#[test]
fn a_busy_port_leaves_the_app_running_and_is_its_own_once_free() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let (cell, dir) = (BrowserCell::default(), tempfile::tempdir().unwrap());
    let served = served(&cell, &dir);
    let (opened, open) = mpsc::channel();
    start(port, Duration::from_millis(20), served.clone(), move |serving| opened.send(serving).unwrap());
    assert_eq!(cell.state(0).bridge, BridgeStatus::PortBusy);
    assert!(open.recv_timeout(Duration::from_millis(200)).is_err(), "it is still another's");
    drop(taken);
    let server = open.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!((server.host(), cell.state(0).bridge), (format!("127.0.0.1:{port}"), BridgeStatus::On));
    assert_eq!(Bridge { server, cell, dir, served }.post("/v1/preferences", "{}").status, 200);
}

#[test]
fn the_allowlist_has_the_manifest_key_id() {
    let manifest: Value = serde_json::from_str(include_str!("../../../extension/manifest.json")).unwrap();
    let id = extension_id_from_key(manifest["key"].as_str().unwrap()).unwrap();
    assert!(EXTENSION_ORIGINS.contains(&format!("chrome-extension://{id}").as_str()), "{id}");
}
