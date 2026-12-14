//! Local HTTP endpoint driven by `tools/linea-ctl.ts`. Every route lives under
//! `/__linea_control/`, a marker the release guard greps for in release binaries.
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};
use tauri::{AppHandle, Manager};

use crate::app_state::{now_ms, AppContext};
use crate::control::local_audio::GivenAudio;

pub const PREFIX: &str = "/__linea_control/";
pub const DEFAULT_PORT: u16 = 47900;
/// How long `dom`, `click` and `eval` wait for the page to answer: only a guard against a page that
/// never will. A page starved of CPU on a loaded machine can take seconds to run the script, and
/// it still runs it (a click lands then): giving up earlier reported a failure for a click that
/// happened.
const DOM_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FakeTrack {
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub playing: bool,
    /// The audio the sync uses for this track with `LINEA_SYNC_OFFLINE=1` (`fake --audio`).
    #[serde(default)]
    pub audio: Option<PathBuf>,
}

/// What the sync's audio slot holds while `track` is the fake track: its file, for no video (the
/// session finds it as `local-<hash>`).
pub fn sync_audio_of(track: Option<&FakeTrack>) -> Option<GivenAudio> {
    track.and_then(|t| t.audio.clone()).map(|file| GivenAudio { file, video_id: None })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlRequest {
    State,
    Dom,
    SetFake(Option<FakeTrack>),
    Action(PlaybackAction),
    /// The window's logical size.
    WindowGet,
    WindowSet { width: u32, height: u32 },
    /// Click the first element matching a CSS selector (spec 7.4: drive the UI without a mouse).
    Click(String),
    /// Evaluate a JavaScript expression in the window and return it as a string (debugging).
    Eval(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    NotFound,
    BadRequest(String),
}

#[derive(Deserialize)]
struct WindowBody {
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct ClickBody {
    selector: String,
}

#[derive(Deserialize)]
struct EvalBody {
    expression: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActionBody {
    action: String,
    position_ms: Option<u64>,
}

/// Pure routing: method + path + body to a request, so it is testable without a server.
pub fn route(method: &str, path: &str, body: &str) -> Result<ControlRequest, RouteError> {
    let bad = |e: serde_json::Error| RouteError::BadRequest(e.to_string());
    match (method, path.strip_prefix(PREFIX)) {
        ("GET", Some("state")) => Ok(ControlRequest::State),
        ("GET", Some("dom")) => Ok(ControlRequest::Dom),
        ("POST", Some("fake-source")) => serde_json::from_str::<Option<FakeTrack>>(body).map(ControlRequest::SetFake).map_err(bad),
        ("POST", Some("action")) => {
            let body: ActionBody = serde_json::from_str(body).map_err(bad)?;
            match (crate::media_commands::parse_action(&body.action, body.position_ms), body.action.as_str()) {
                (Some(action), _) => Ok(ControlRequest::Action(action)),
                (None, "seek") => Err(RouteError::BadRequest("seek needs positionMs".into())),
                (None, other) => Err(RouteError::BadRequest(format!("unknown action {other}"))),
            }
        }
        ("GET", Some("window")) => Ok(ControlRequest::WindowGet),
        ("POST", Some("window")) => {
            let body: WindowBody = serde_json::from_str(body).map_err(bad)?;
            Ok(ControlRequest::WindowSet { width: body.width, height: body.height })
        }
        ("POST", Some("eval")) => serde_json::from_str::<EvalBody>(body).map(|b| ControlRequest::Eval(b.expression)).map_err(bad),
        ("POST", Some("click")) => serde_json::from_str::<ClickBody>(body).map(|b| ControlRequest::Click(b.selector)).map_err(bad),
        _ => Err(RouteError::NotFound),
    }
}

/// Start the endpoint on `127.0.0.1:$LINEA_CONTROL_PORT` (default 47900) in its own thread.
pub fn start(app: AppHandle) {
    let port = std::env::var("LINEA_CONTROL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    std::thread::spawn(move || {
        let server = match tiny_http::Server::http(("127.0.0.1", port)) {
            Ok(server) => server,
            Err(error) => {
                eprintln!("linea control: cannot listen on {port}: {error}");
                return;
            }
        };
        for mut request in server.incoming_requests() {
            let mut body = String::new();
            let _ = request.as_reader().read_to_string(&mut body);
            let (status, payload) = handle(&app, route(request.method().as_str(), request.url(), &body));
            let mut response = tiny_http::Response::from_string(payload).with_status_code(status);
            if let Ok(header) = tiny_http::Header::from_bytes("Content-Type", "application/json") {
                response.add_header(header);
            }
            let _ = request.respond(response);
        }
    });
}

fn handle(app: &AppHandle, request: Result<ControlRequest, RouteError>) -> (u16, String) {
    let context = app.state::<AppContext>();
    let now = now_ms();
    match request {
        Ok(ControlRequest::State) => (200, serde_json::to_string(&context.hub.state(now)).unwrap_or_default()),
        Ok(ControlRequest::SetFake(track)) => {
            // The audio first: the track's sync session may start as soon as the track is set.
            *context.sync_audio.lock().unwrap_or_else(|e| e.into_inner()) = sync_audio_of(track.as_ref());
            context.fake.set(track.map(|t| NowPlaying {
                source: "fake".into(),
                title: t.title,
                artist: t.artist,
                album: t.album,
                duration_ms: Some(t.duration_ms),
                position_ms: t.position_ms,
                position_at_ms: now,
                playing: t.playing,
                video_id: None,
            }));
            (204, String::new())
        }
        Ok(ControlRequest::Action(action)) => action_response(context.router.act(action, now)),
        Ok(ControlRequest::Dom) => match ask_webview(app, DOM_EXPRESSION) {
            Some(html) => (200, serde_json::json!({ "html": html }).to_string()),
            None => (504, r#"{"error":"webview did not answer"}"#.into()),
        },
        Ok(ControlRequest::Click(selector)) => match ask_webview(app, &click_expression(&selector)).as_deref() {
            Some("clicked") => (200, r#"{"clicked":true}"#.into()),
            Some(_) => (404, serde_json::json!({ "error": format!("no element matches {selector}") }).to_string()),
            None => (504, r#"{"error":"webview did not answer"}"#.into()),
        },
        Ok(ControlRequest::Eval(expression)) => match ask_webview(app, &format!("({expression})")) {
            Some(value) => (200, serde_json::json!({ "value": value }).to_string()),
            None => (504, r#"{"error":"webview did not answer"}"#.into()),
        },
        Ok(ControlRequest::WindowGet) => match app.get_webview_window("main").and_then(|w| Some((w.inner_size().ok()?, w.scale_factor().ok()?))) {
            Some((size, scale)) => {
                let logical = size.to_logical::<f64>(scale);
                (200, serde_json::json!({ "width": logical.width.round(), "height": logical.height.round() }).to_string())
            }
            None => (500, r#"{"error":"no window"}"#.into()),
        },
        Ok(ControlRequest::WindowSet { width, height }) => {
            let resized = app.get_webview_window("main").is_some_and(|w| w.set_size(tauri::LogicalSize::new(width, height)).is_ok());
            if resized {
                (204, String::new())
            } else {
                (500, r#"{"error":"window not resized"}"#.into())
            }
        }
        Err(RouteError::NotFound) => (404, r#"{"error":"not found"}"#.into()),
        Err(RouteError::BadRequest(message)) => (400, serde_json::json!({ "error": message }).to_string()),
    }
}

/// 204 when the player took the action; 409 when nothing is playing or the player can't.
pub fn action_response(applied: bool) -> (u16, String) {
    if applied {
        (204, String::new())
    } else {
        (409, r#"{"error":"not applied"}"#.into())
    }
}

fn pending() -> &'static Mutex<HashMap<u64, mpsc::Sender<String>>> {
    static PENDING: OnceLock<Mutex<HashMap<u64, mpsc::Sender<String>>>> = OnceLock::new();
    PENDING.get_or_init(Default::default)
}

/// The app's element tree.
const DOM_EXPRESSION: &str = "(() => { const el = document.getElementById('linea'); return el ? el.outerHTML : ''; })()";

/// Click the first element matching `selector`: `clicked`, or `missing`.
pub fn click_expression(selector: &str) -> String {
    let quoted = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".into());
    format!("(() => {{ const el = document.querySelector({quoted}); if (!el) return 'missing'; el.click(); return 'clicked'; }})()")
}

/// Evaluate `expression` in the main webview; the string it yields comes back through `control_dom_reply`.
fn ask_webview(app: &AppHandle, expression: &str) -> Option<String> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    pending().lock().ok()?.insert(id, tx);
    let script = format!(
        "(() => {{ let out; try {{ out = String({expression}); }} catch (error) {{ out = 'error: ' + error; }} \
         window.__TAURI_INTERNALS__.invoke('control_dom_reply', {{ id: {id}, html: out }}); }})()"
    );
    let answer = app
        .get_webview_window("main")
        .and_then(|window| window.eval(&script).ok())
        .and_then(|_| rx.recv_timeout(DOM_TIMEOUT).ok());
    pending().lock().ok()?.remove(&id);
    answer
}

#[tauri::command]
pub fn control_dom_reply(id: u64, html: String) {
    if let Some(tx) = pending().lock().ok().and_then(|mut map| map.remove(&id)) {
        let _ = tx.send(html);
    }
}
