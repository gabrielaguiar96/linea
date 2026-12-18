//! Local HTTP endpoint driven by `tools/linea-ctl.ts`. Every route lives under
//! `/__linea_control/`, a marker the release guard greps for in release binaries.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};
use linea_core::player::QueueOp;
use linea_core::youtube::SearchResult;
use tauri::{AppHandle, Manager};

use crate::app_state::{now_ms, AppContext};
use crate::control::local_audio::GivenAudio;
use crate::player::commands::{add_result, choose, search, set_mode};

pub const PREFIX: &str = "/__linea_control/";
pub const DEFAULT_PORT: u16 = 47900;
/// How long `dom`, `click` and `eval` wait for the page to answer: only a guard against a page that
/// never will. A page starved of CPU on a loaded machine can take seconds to run the script, and
/// it still runs it (a click lands then): giving up earlier reported a failure for a click that
/// happened.
const DOM_TIMEOUT: Duration = Duration::from_secs(60);
/// The main thread runs a tray item's handler within this, or it is blocked (a deadlock).
const TRAY_TIMEOUT: Duration = Duration::from_secs(10);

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
    track.and_then(|t| t.audio.clone()).map(GivenAudio::local)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlRequest {
    State,
    Dom,
    SetFake(Option<FakeTrack>),
    Action(PlaybackAction),
    /// The window's logical size, and whether it is visible and minimized.
    WindowGet,
    WindowSet { width: u32, height: u32 },
    /// Hides the window through `hide_main`, the close button's path.
    WindowHide,
    /// Minimizes the window as the person's minimize does: nothing tells the player, which learns it
    /// from the ticker's watch of the window, as for any change the OS makes.
    WindowMinimize,
    /// The YouTube Music search (`player_search`).
    PlayerSearch(String),
    /// A change to the queue (`player_queue`).
    PlayerQueue(QueueOp),
    /// A search result into the queue, through `player_add`'s own path (only it makes queue items).
    PlayerAdd { result: SearchResult, next: bool, play: bool },
    /// A search result chosen in the regular window, through `player_choose`'s own path: the system
    /// player paused if it plays, the YouTube mode opened, the result played.
    PlayerChoose(SearchResult),
    /// Opens (`true`) or leaves the YouTube mode (`player_mode`).
    PlayerMode(bool),
    /// The sync's audio for the player's video `video_id` (with `LINEA_SYNC_OFFLINE=1`).
    PlayerAudio { video_id: String, file: PathBuf },
    /// Click the first element matching a CSS selector (spec 7.4: drive the UI without a mouse).
    Click(String),
    /// Evaluate a JavaScript expression in the window and return it as a string (debugging).
    Eval(String),
    /// The Premium state: the mark, the lever read back, whether the sign-in window is open, and the
    /// last sign-out.
    PremiumState,
    /// The tray's sign-in goes to the test's fakes: `start` (its account page) and `home` (the page
    /// that ends it); its sign-out also removes the data of `sites`.
    PremiumFakes { start: tauri::Url, home: tauri::Url, sites: Vec<tauri::Url> },
    /// Runs the tray's item `id` as the menu does: `window::on_tray_item`, on the main thread. Answers
    /// once that returned (a handler that blocks the main thread never answers: 504).
    Tray(String),
    /// The player's frame page frames this URL too, from the next page on (`FrameServer::set_echo`).
    PremiumEcho(tauri::Url),
    /// The test's faults for the next sign-in windows (`premium::control::set_sign_in_test`): hold the
    /// construction right after `build()` returned; leave the window on `about:blank`.
    PremiumSignInTest { hold_built: bool, skip_navigate: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    NotFound,
    BadRequest(String),
}

/// `{width, height}` resizes; `{hide: true}` hides; `{minimize: true}` minimizes. Anything else,
/// `{"width":420}`, `{"hide":false}` and `{"minimize":false}` included, is a bad request.
#[derive(Deserialize)]
#[serde(untagged)]
enum WindowBody {
    Resize { width: u32, height: u32 },
    Hide { hide: bool },
    Minimize { minimize: bool },
}

#[derive(Deserialize)]
struct SearchBody {
    query: String,
}

#[derive(Deserialize)]
struct AddBody {
    result: SearchResult,
    next: bool,
    play: bool,
}

#[derive(Deserialize)]
struct ChooseBody {
    result: SearchResult,
}

#[derive(Deserialize)]
struct ModeBody {
    open: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioBody {
    video_id: String,
    file: PathBuf,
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
struct SignInBody {
    start: tauri::Url,
    home: tauri::Url,
}

#[derive(Deserialize)]
struct FakesBody {
    #[serde(default)]
    sites: Vec<tauri::Url>,
}

#[derive(Deserialize)]
struct TrayBody {
    item: String,
}

/// The tray's items (`window::tray_items`).
const TRAY_ITEMS: [&str; 5] = ["toggle", "youtube", "sign-in", "sign-out", "quit"];

#[derive(Deserialize)]
struct EchoBody {
    url: tauri::Url,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SignInTestBody {
    #[serde(default)]
    hold_built: bool,
    #[serde(default)]
    skip_navigate: bool,
}

/// Only an `http(s)` URL with a host is a page the sign-in window or the echo may open.
fn web_url(url: tauri::Url) -> Result<tauri::Url, RouteError> {
    if matches!(url.scheme(), "http" | "https") && url.host_str().is_some() {
        Ok(url)
    } else {
        Err(RouteError::BadRequest(format!("{url} is not an http(s) URL")))
    }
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
        ("POST", Some("window")) => match serde_json::from_str(body).map_err(bad)? {
            WindowBody::Resize { width, height } => Ok(ControlRequest::WindowSet { width, height }),
            WindowBody::Hide { hide: true } => Ok(ControlRequest::WindowHide),
            WindowBody::Hide { hide: false } => Err(RouteError::BadRequest("only {\"hide\": true} hides the window".into())),
            WindowBody::Minimize { minimize: true } => Ok(ControlRequest::WindowMinimize),
            WindowBody::Minimize { minimize: false } => Err(RouteError::BadRequest("only {\"minimize\": true} minimizes the window".into())),
        },
        ("POST", Some("player/search")) => serde_json::from_str::<SearchBody>(body).map(|b| ControlRequest::PlayerSearch(b.query)).map_err(bad),
        ("POST", Some("player/queue")) => serde_json::from_str::<QueueOp>(body).map(ControlRequest::PlayerQueue).map_err(bad),
        ("POST", Some("player/add")) => {
            serde_json::from_str::<AddBody>(body).map(|b| ControlRequest::PlayerAdd { result: b.result, next: b.next, play: b.play }).map_err(bad)
        }
        ("POST", Some("player/choose")) => serde_json::from_str::<ChooseBody>(body).map(|b| ControlRequest::PlayerChoose(b.result)).map_err(bad),
        ("POST", Some("player/mode")) => serde_json::from_str::<ModeBody>(body).map(|b| ControlRequest::PlayerMode(b.open)).map_err(bad),
        ("POST", Some("player/audio")) => {
            serde_json::from_str::<AudioBody>(body).map(|b| ControlRequest::PlayerAudio { video_id: b.video_id, file: b.file }).map_err(bad)
        }
        ("POST", Some("eval")) => serde_json::from_str::<EvalBody>(body).map(|b| ControlRequest::Eval(b.expression)).map_err(bad),
        ("GET", Some("premium/state")) => Ok(ControlRequest::PremiumState),
        ("POST", Some("premium/fakes")) => {
            let ends: SignInBody = serde_json::from_str(body).map_err(bad)?;
            let sites = serde_json::from_str::<FakesBody>(body).map_err(bad)?.sites.into_iter().map(web_url).collect::<Result<Vec<_>, _>>()?;
            Ok(ControlRequest::PremiumFakes { start: web_url(ends.start)?, home: web_url(ends.home)?, sites })
        }
        ("POST", Some("tray")) => {
            let item = serde_json::from_str::<TrayBody>(body).map_err(bad)?.item;
            if TRAY_ITEMS.contains(&item.as_str()) {
                Ok(ControlRequest::Tray(item))
            } else {
                Err(RouteError::BadRequest(format!("{item} is not a tray item")))
            }
        }
        ("POST", Some("premium/echo")) => Ok(ControlRequest::PremiumEcho(web_url(serde_json::from_str::<EchoBody>(body).map_err(bad)?.url)?)),
        ("POST", Some("premium/sign-in-test")) => serde_json::from_str::<SignInTestBody>(body)
            .map(|b| ControlRequest::PremiumSignInTest { hold_built: b.hold_built, skip_navigate: b.skip_navigate })
            .map_err(bad),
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
        Ok(ControlRequest::State) => {
            let view = ControlView::of_process(opened_urls(), app.webview_windows().len());
            (200, control_state(context.hub.state(now), view).to_string())
        }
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
                rate_permille: None,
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
        Ok(ControlRequest::WindowGet) => {
            match app.get_webview_window("main").and_then(|w| Some((w.inner_size().ok()?, w.scale_factor().ok()?, w.is_visible().ok()?, w.is_minimized().ok()?))) {
                Some((size, scale, visible, minimized)) => {
                    let logical = size.to_logical::<f64>(scale);
                    let body = serde_json::json!({ "width": logical.width.round(), "height": logical.height.round(), "visible": visible, "minimized": minimized });
                    (200, body.to_string())
                }
                None => (500, r#"{"error":"no window"}"#.into()),
            }
        }
        Ok(ControlRequest::WindowHide) => {
            crate::player::window::hide_main(app);
            (204, String::new())
        }
        Ok(ControlRequest::WindowMinimize) => match app.get_webview_window("main").map(|w| w.minimize()) {
            Some(Ok(())) => (204, String::new()),
            _ => (500, r#"{"error":"window not minimized"}"#.into()),
        },
        Ok(ControlRequest::PlayerSearch(query)) => match tauri::async_runtime::block_on(search(&context, &query)) {
            Ok(results) => (200, serde_json::json!({ "results": results }).to_string()),
            Err(code) => (502, serde_json::json!({ "error": code }).to_string()),
        },
        Ok(ControlRequest::PlayerQueue(op)) => (200, serde_json::to_string(&context.player.queue(op)).unwrap_or_default()),
        Ok(ControlRequest::PlayerAdd { result, next, play }) => (200, serde_json::to_string(&add_result(&context, result, next, play)).unwrap_or_default()),
        Ok(ControlRequest::PlayerChoose(result)) => (200, serde_json::to_string(&choose(&context, result)).unwrap_or_default()),
        Ok(ControlRequest::PlayerMode(open)) => {
            set_mode(&context, open);
            (204, String::new())
        }
        Ok(ControlRequest::PlayerAudio { video_id, file }) => match player_audio(&video_id, file) {
            Some(audio) => {
                *context.sync_audio.lock().unwrap_or_else(|e| e.into_inner()) = Some(audio);
                (204, String::new())
            }
            None => (400, serde_json::json!({ "error": format!("{video_id} is not a YouTube video id") }).to_string()),
        },
        Ok(ControlRequest::WindowSet { width, height }) => {
            let resized = app.get_webview_window("main").is_some_and(|w| w.set_size(tauri::LogicalSize::new(width, height)).is_ok());
            if resized {
                (204, String::new())
            } else {
                (500, r#"{"error":"window not resized"}"#.into())
            }
        }
        Ok(ControlRequest::PremiumState) => {
            let state = PremiumState {
                signed_in: crate::player::account::is_marked(&crate::player::account::mark_path()),
                lever: crate::player::premium::control::lever(),
                sign_in_open: app.get_webview_window(crate::player::premium::SIGN_IN_LABEL).is_some(),
                sign_in_visible: app.get_webview_window(crate::player::premium::SIGN_IN_LABEL).map(|window| window.is_visible().unwrap_or(false)),
                sign_in_opening: crate::player::premium::control::sign_in_opening(),
                sign_in: crate::player::premium::control::sign_in(),
                sign_out: crate::player::premium::control::sign_out(),
            };
            (200, serde_json::to_string(&state).unwrap_or_default())
        }
        Ok(ControlRequest::PremiumFakes { start, home, sites }) => {
            crate::player::premium::control::set_fakes(crate::player::account::SignInEnds { start, home }, sites);
            (204, String::new())
        }
        Ok(ControlRequest::Tray(item)) => {
            let (tx, rx) = mpsc::channel();
            let handle = app.clone();
            let ran = app.run_on_main_thread(move || {
                crate::window::on_tray_item(&handle, &item);
                let _ = tx.send(());
            });
            match ran.map_err(|error| error.to_string()).and_then(|()| rx.recv_timeout(TRAY_TIMEOUT).map_err(|_| "the tray's handler did not return".to_string())) {
                Ok(()) => (204, String::new()),
                Err(error) => (504, serde_json::json!({ "error": error }).to_string()),
            }
        }
        Ok(ControlRequest::PremiumEcho(url)) => {
            context.frame.set_echo(Some(url));
            (204, String::new())
        }
        Ok(ControlRequest::PremiumSignInTest { hold_built, skip_navigate }) => {
            crate::player::premium::control::set_sign_in_test(hold_built, skip_navigate);
            (204, String::new())
        }
        Err(RouteError::NotFound) => (404, r#"{"error":"not found"}"#.into()),
        Err(RouteError::BadRequest(message)) => (400, serde_json::json!({ "error": message }).to_string()),
    }
}

/// The audio the sync gets for the player's video `video_id`; `None` when that is not a video id.
pub fn player_audio(video_id: &str, file: PathBuf) -> Option<GivenAudio> {
    GivenAudio::for_video(file, video_id)
}

/// `GET premium/state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PremiumState {
    /// The mark: signed in to YouTube through Linea.
    pub signed_in: bool,
    /// This system's lever, as read back.
    pub lever: crate::player::premium::control::LeverReading,
    pub sign_in_open: bool,
    /// Whether the sign-in window shows, when there is one: never before its construction handed it
    /// over.
    pub sign_in_visible: Option<bool>,
    /// A sign-in window is being built.
    pub sign_in_opening: bool,
    /// The last sign-in window, once one was built.
    pub sign_in: Option<crate::player::premium::control::SignInReading>,
    /// The last sign-out, once one ran.
    pub sign_out: Option<crate::player::premium::control::SignOutReading>,
}

/// What only the control build sees, next to the app's state in `GET state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlView {
    /// The links a webview asked to open in a new window, recorded and never opened (`on_new_window`).
    pub opened_urls: Vec<String>,
    /// How many webview windows the app has.
    pub windows: usize,
    /// This process's id: a runner that started the app checks the one answering is its own child,
    /// not an older instance still on the port (scripts/run-app.ts).
    pub pid: u32,
}

impl ControlView {
    pub fn of_process(opened_urls: Vec<String>, windows: usize) -> Self {
        Self { opened_urls, windows, pid: std::process::id() }
    }
}

#[derive(Serialize)]
struct ControlState<T: Serialize> {
    #[serde(flatten)]
    app: T,
    control: ControlView,
}

/// `GET state`: the app's state with `control` beside its fields.
pub fn control_state(app: impl Serialize, view: ControlView) -> serde_json::Value {
    serde_json::to_value(ControlState { app, control: view }).unwrap_or_default()
}

fn opened() -> &'static Mutex<Vec<String>> {
    static OPENED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    OPENED.get_or_init(Default::default)
}

/// In the control build, a link the app would open in the system browser is recorded instead, so a
/// test never opens the browser.
pub fn record_opened(url: &str) {
    opened().lock().unwrap_or_else(|e| e.into_inner()).push(url.to_string());
}

fn opened_urls() -> Vec<String> {
    opened().lock().unwrap_or_else(|e| e.into_inner()).clone()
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
