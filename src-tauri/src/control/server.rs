//! Local HTTP endpoint driven by `tools/linea-ctl.ts`. Every route lives under
//! `/__linea_control/`, a marker the release guard greps for in release binaries.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use linea_core::browser::BrowserReport;
use linea_core::playback::{FakeVolume, NowPlaying, NowPlayingSource, PlaybackAction};
use linea_core::player::{QueueOp, RatingButton};
use linea_core::youtube::SearchResult;
use tauri::{AppHandle, Manager};

use crate::app_state::{now_ms, AppContext};
use crate::aux_settings::{set_aux, AuxChange};
use crate::control::local_audio::{GivenAudio, GivenCaptions};
use crate::player::commands::{add_result, choose, queue, search, set_mode};
use crate::port::{self, Serving};
use crate::update::{self, ExitReason};
use crate::window_size::Size;

pub const PREFIX: &str = "/__linea_control/";
/// Under the ports a system hands out to outgoing connections (Linux from 32768, macOS and Windows from 49152): one
/// of those, alive or in TIME_WAIT, holds its port and the app could not listen on it (`scripts/ports.test.ts`).
pub const DEFAULT_PORT: u16 = 17900;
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
    /// How loud its player is, 0 to 100 (`fake --volume`); without it, one that takes no volume.
    #[serde(default)]
    pub volume: Option<u8>,
    /// The system would ask the person first whether Linea may touch that volume, and this is what they will answer
    /// (`fake --asks allow|deny`).
    #[serde(default)]
    pub asks: Option<bool>,
}

/// What the sync's audio slot holds while `track` is the fake track: its file, for no video (the
/// session finds it as `local-<hash>`).
pub fn sync_audio_of(track: Option<&FakeTrack>) -> Option<GivenAudio> {
    track.and_then(|t| t.audio.clone()).map(GivenAudio::local)
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlRequest {
    State,
    Dom,
    SetFake(Option<FakeTrack>),
    Action(PlaybackAction),
    /// How loud what plays is from now on, as the page asks for it (`set_volume`).
    Volume(u8),
    /// The window's logical size, its place on the desktop, and whether it is visible and minimized.
    WindowGet,
    WindowSet { width: u32, height: u32 },
    /// Resizes as the person dragging the border does: the border counts as held (`pointer::held`) until
    /// the window has the new size, then as released.
    WindowDrag { width: u32, height: u32 },
    /// Puts the window's top left corner there, in logical pixels, as the person moving it does.
    WindowMove { x: i32, y: i32 },
    /// Whose a point of the window is, by the system itself, and the keyboard.
    WindowUnder { x: i32, y: i32 },
    /// Hides the window through `hide_main`, the tray's path, and the close button's where there is a tray.
    WindowHide,
    /// Shows it through `show_main`, the tray's path.
    WindowShow,
    /// Minimizes the window as the person's minimize does: nothing tells the player, which learns it
    /// from the ticker's watch of the window, as for any change the OS makes.
    WindowMinimize,
    /// Whether `resize_window` is held, or a refusal is still to be given, and the hold itself (`hold.rs`); `None` lets go.
    HoldGet,
    HoldSet(Option<super::hold::At>),
    /// The YouTube Music search (`player_search`).
    PlayerSearch(String),
    /// A change to the queue, through `player_queue`'s own path (a play pauses the system player first).
    PlayerQueue(QueueOp),
    /// A search result into the queue, through `player_add`'s own path (only it makes queue items).
    PlayerAdd { result: SearchResult, next: bool, play: bool },
    /// A search result chosen in the regular window, through `player_choose`'s own path: the system
    /// player paused if it plays, the YouTube mode opened, the result played.
    PlayerChoose(SearchResult),
    /// Opens (`true`) or leaves the YouTube mode (`player_mode`).
    PlayerMode(bool),
    /// The value of an expression in the YouTube Music page, which only this build asks.
    PlayerPage(String),
    /// The same in the sheet of Google's sign-in (`ytmusic::account`), which in a test is the fake's.
    PlayerSheet(String),
    /// What the Home is made of, in types and counts (`ytmusic::home`).
    Home,
    /// Ends the page's process, as the system does when memory runs out.
    PlayerCrash,
    /// Whether the queue goes on with similar songs.
    PlayerAutoplay(bool),
    /// Like or dislike is pressed for this video (`player_rate`).
    PlayerRate { video_id: String, button: RatingButton },
    /// The sync's audio for the player's video `video_id` (with `LINEA_SYNC_OFFLINE=1`).
    PlayerAudio { video_id: String, file: PathBuf },
    /// The captions of the video `video_id` in `lang`, a file in YouTube's `json3` (with `LINEA_SYNC_OFFLINE=1`).
    Captions { video_id: String, lang: String, file: PathBuf },
    /// What goes under the lyrics, as the tray's items choose it (`aux_settings::set_aux`).
    Aux(AuxChange),
    /// A report of a browser's tab, as the bridge takes it from the extension.
    ExtensionReport(Box<BrowserReport>),
    /// New versions (`update`): what the app says of them, a look now, their page, and the restart that installs one.
    Update,
    UpdateCheck,
    UpdateOpen,
    /// The app ends, once this is answered ([`leaves`]).
    Leave(Leaving),
    /// Click the first element matching a CSS selector (spec 7.4: drive the UI without a mouse).
    Click(String),
    /// Evaluate a JavaScript expression in the window and return it as a string (debugging).
    Eval(String),
}

/// The way out a request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    /// The tray's "Quit Linea" and "Restart now".
    Quit,
    Restart,
    /// Cmd-Q's.
    #[cfg(target_os = "macos")]
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteError {
    NotFound,
    BadRequest(String),
}

/// `{width, height}` resizes; `{drag: {width, height}}` resizes with the border held; `{at: {x, y}}` moves; `{hide: true}` hides and `{hide: false}` shows; `{minimize: true}` minimizes. Anything else,
/// `{"width":420}` and `{"minimize":false}` included, is a bad request.
#[derive(Deserialize)]
#[serde(untagged)]
enum WindowBody {
    Resize { width: u32, height: u32 },
    Drag { drag: DragBody },
    Move { at: MoveBody },
    Under { under: MoveBody },
    Hide { hide: bool },
    Minimize { minimize: bool },
}

#[derive(Deserialize)]
struct DragBody {
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct MoveBody {
    x: i32,
    y: i32,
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
struct AutoplayBody {
    on: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateBody {
    video_id: String,
    button: RatingButton,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioBody {
    video_id: String,
    file: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptionsBody {
    video_id: String,
    lang: String,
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
#[serde(rename_all = "camelCase")]
struct ActionBody {
    action: String,
    position_ms: Option<u64>,
}

#[derive(Deserialize)]
struct VolumeBody {
    percent: u8,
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
        ("POST", Some("volume")) => serde_json::from_str::<VolumeBody>(body).map(|b| ControlRequest::Volume(b.percent)).map_err(bad),
        ("GET", Some("window")) => Ok(ControlRequest::WindowGet),
        ("POST", Some("window")) => match serde_json::from_str(body).map_err(bad)? {
            WindowBody::Resize { width, height } => Ok(ControlRequest::WindowSet { width, height }),
            WindowBody::Drag { drag } => Ok(ControlRequest::WindowDrag { width: drag.width, height: drag.height }),
            WindowBody::Move { at } => Ok(ControlRequest::WindowMove { x: at.x, y: at.y }),
            WindowBody::Under { under } => Ok(ControlRequest::WindowUnder { x: under.x, y: under.y }),
            WindowBody::Hide { hide: true } => Ok(ControlRequest::WindowHide),
            WindowBody::Hide { hide: false } => Ok(ControlRequest::WindowShow),
            WindowBody::Minimize { minimize: true } => Ok(ControlRequest::WindowMinimize),
            WindowBody::Minimize { minimize: false } => Err(RouteError::BadRequest("only {\"minimize\": true} minimizes the window".into())),
        },
        ("GET", Some("hold")) => Ok(ControlRequest::HoldGet),
        ("POST", Some("hold")) => serde_json::from_str(body).map(ControlRequest::HoldSet).map_err(bad),
        ("POST", Some("player/search")) => serde_json::from_str::<SearchBody>(body).map(|b| ControlRequest::PlayerSearch(b.query)).map_err(bad),
        ("POST", Some("player/queue")) => serde_json::from_str::<QueueOp>(body).map(ControlRequest::PlayerQueue).map_err(bad),
        ("POST", Some("player/add")) => {
            serde_json::from_str::<AddBody>(body).map(|b| ControlRequest::PlayerAdd { result: b.result, next: b.next, play: b.play }).map_err(bad)
        }
        ("POST", Some("player/choose")) => serde_json::from_str::<ChooseBody>(body).map(|b| ControlRequest::PlayerChoose(b.result)).map_err(bad),
        ("POST", Some("player/mode")) => serde_json::from_str::<ModeBody>(body).map(|b| ControlRequest::PlayerMode(b.open)).map_err(bad),
        ("POST", Some("player/page")) => serde_json::from_str::<EvalBody>(body).map(|b| ControlRequest::PlayerPage(b.expression)).map_err(bad),
        ("POST", Some("player/sheet")) => serde_json::from_str::<EvalBody>(body).map(|b| ControlRequest::PlayerSheet(b.expression)).map_err(bad),
        ("GET", Some("home")) => Ok(ControlRequest::Home),
        ("POST", Some("player/crash")) => Ok(ControlRequest::PlayerCrash),
        ("POST", Some("player/autoplay")) => serde_json::from_str::<AutoplayBody>(body).map(|b| ControlRequest::PlayerAutoplay(b.on)).map_err(bad),
        ("POST", Some("player/rate")) => {
            serde_json::from_str::<RateBody>(body).map(|b| ControlRequest::PlayerRate { video_id: b.video_id, button: b.button }).map_err(bad)
        }
        ("POST", Some("player/audio")) => {
            serde_json::from_str::<AudioBody>(body).map(|b| ControlRequest::PlayerAudio { video_id: b.video_id, file: b.file }).map_err(bad)
        }
        ("POST", Some("captions")) => {
            serde_json::from_str::<CaptionsBody>(body).map(|b| ControlRequest::Captions { video_id: b.video_id, lang: b.lang, file: b.file }).map_err(bad)
        }
        ("POST", Some("aux")) => serde_json::from_str(body).map(ControlRequest::Aux).map_err(bad),
        ("POST", Some("extension/report")) => serde_json::from_str(body).map(|report| ControlRequest::ExtensionReport(Box::new(report))).map_err(bad),
        ("GET", Some("update")) => Ok(ControlRequest::Update),
        ("POST", Some("update/check")) => Ok(ControlRequest::UpdateCheck),
        ("POST", Some("update/open")) => Ok(ControlRequest::UpdateOpen),
        ("POST", Some("update/restart")) => Ok(ControlRequest::Leave(Leaving::Restart)),
        ("POST", Some("quit")) => Ok(ControlRequest::Leave(Leaving::Quit)),
        #[cfg(target_os = "macos")]
        ("POST", Some("quit?as=system")) => Ok(ControlRequest::Leave(Leaving::System)),
        ("POST", Some("eval")) => serde_json::from_str::<EvalBody>(body).map(|b| ControlRequest::Eval(b.expression)).map_err(bad),
        ("POST", Some("click")) => serde_json::from_str::<ClickBody>(body).map(|b| ControlRequest::Click(b.selector)).map_err(bad),
        _ => Err(RouteError::NotFound),
    }
}

/// Takes `127.0.0.1:$LINEA_CONTROL_PORT` (default 17900), before the app exists: a control build nobody can control
/// ends there (`run`), instead of living until its runner gives up on it.
pub fn listen() -> std::io::Result<tiny_http::Server> {
    listen_on(std::env::var("LINEA_CONTROL_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT))
}

pub(super) fn listen_on(port: u16) -> std::io::Result<tiny_http::Server> {
    tiny_http::Server::http(("127.0.0.1", port)).map_err(|error| std::io::Error::other(format!("the control server cannot listen on 127.0.0.1:{port}: {error}")))
}

/// Answers `server`'s requests in its own thread, until the app ends (`port::leave_all`).
pub fn start(app: AppHandle, server: tiny_http::Server) {
    let of = app.clone();
    let serving = Serving::new(server, move |mut request| {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        let asked = route(request.method().as_str(), request.url(), &body);
        let leaving = leaves(&asked);
        // YouTube Music may take seconds to answer, and the next requests see what the app does meanwhile.
        if let Ok(ControlRequest::PlayerRate { video_id, button }) = asked {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let answer = match crate::ytmusic::rating::change(&app.state::<AppContext>(), &video_id, button).await {
                    Ok(state) => (200, serde_json::to_string(&state).unwrap_or_default()),
                    Err(code) => (502, serde_json::json!({ "error": code }).to_string()),
                };
                respond(request, answer);
            });
            return;
        }
        respond(request, handle(&app, asked));
        if let Some(leaving) = leaving {
            leave(&app, leaving);
        }
    });
    of.state::<port::Open>().keep(serving);
}

fn respond(request: tiny_http::Request, (status, payload): (u16, String)) {
    let mut response = tiny_http::Response::from_string(payload).with_status_code(status);
    if let Ok(header) = tiny_http::Header::from_bytes("Content-Type", "application/json") {
        response.add_header(header);
    }
    let _ = request.respond(response);
}

/// What is done only after the answer went: the process that would send it is ending.
pub(super) fn leaves(request: &Result<ControlRequest, RouteError>) -> Option<Leaving> {
    match request {
        Ok(ControlRequest::Leave(leaving)) => Some(*leaving),
        _ => None,
    }
}

fn leave(app: &AppHandle, leaving: Leaving) {
    match leaving {
        Leaving::Quit => crate::app_exit::quit(app, ExitReason::Quit),
        Leaving::Restart => crate::app_exit::quit(app, ExitReason::RestartNow),
        #[cfg(target_os = "macos")]
        Leaving::System => crate::app_exit::terminate(),
    }
}

fn handle(app: &AppHandle, request: Result<ControlRequest, RouteError>) -> (u16, String) {
    let context = app.state::<AppContext>();
    let now = now_ms();
    match request {
        Ok(ControlRequest::State) => {
            let view = ControlView::of_process(opened_urls(), app.windows().len());
            (200, control_state(context.hub.state(now), view).to_string())
        }
        Ok(ControlRequest::SetFake(track)) => {
            set_fake(&context, track);
            (204, String::new())
        }
        Ok(ControlRequest::Action(action)) => action_response(context.router.act(action, now)),
        Ok(ControlRequest::Volume(percent)) => action_response(context.router.set_volume(percent.min(100))),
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
            // Whether it is visible first: a window shown between the two readings is never told at a size it had hidden.
            match app.get_window("main").and_then(|w| Some((w.is_visible().ok()?, w.is_minimized().ok()?, window_size(&w)?))) {
                Some((visible, minimized, size)) => {
                    let mut body = serde_json::json!({ "width": size.width.round(), "height": size.height.round(), "visible": visible, "minimized": minimized, "seenSizes": super::seen::list(), "seenFrames": super::seen::frames(), "seenFeet": super::seen::feet() });
                    if let Some(main) = app.get_window("main") {
                        place(&main, &mut body);
                    }
                    #[cfg(windows)]
                    {
                        body["border"] = app.get_window("main").is_some_and(|main| crate::pointer::border::meets(&main)).into();
                    }
                    (200, body.to_string())
                }
                None => (500, r#"{"error":"no window"}"#.into()),
            }
        }
        Ok(ControlRequest::WindowHide) => {
            crate::player::window::hide_main(app);
            (204, String::new())
        }
        Ok(ControlRequest::WindowShow) => {
            crate::player::window::show_main(app);
            (204, String::new())
        }
        // The window would go to the person's Dock, where its tile is not transparent.
        Ok(ControlRequest::WindowMinimize) if crate::window::out_of_sight() => (409, r#"{"error":"a background run never minimizes"}"#.into()),
        Ok(ControlRequest::WindowMinimize) => match app.get_window("main").map(|w| w.minimize()) {
            Some(Ok(())) => (204, String::new()),
            _ => (500, r#"{"error":"window not minimized"}"#.into()),
        },
        Ok(ControlRequest::HoldGet) => (200, serde_json::json!({ "resizeHeld": super::hold::held(), "refuses": super::hold::refuses() }).to_string()),
        Ok(ControlRequest::HoldSet(at)) => {
            super::hold::set(at);
            (204, String::new())
        }
        Ok(ControlRequest::PlayerSearch(query)) => match tauri::async_runtime::block_on(search(&context, &query)) {
            Ok(results) => (200, serde_json::json!({ "results": results }).to_string()),
            Err(code) => (502, serde_json::json!({ "error": code }).to_string()),
        },
        Ok(ControlRequest::PlayerQueue(op)) => (200, serde_json::to_string(&queue(&context, op)).unwrap_or_default()),
        Ok(ControlRequest::PlayerAdd { result, next, play }) => (200, serde_json::to_string(&add_result(&context, result, next, play)).unwrap_or_default()),
        Ok(ControlRequest::PlayerChoose(result)) => (200, serde_json::to_string(&choose(&context, result)).unwrap_or_default()),
        Ok(ControlRequest::PlayerMode(open)) => {
            set_mode(&context, open);
            (204, String::new())
        }
        Ok(ControlRequest::PlayerPage(expression)) => {
            let asked = async { tokio::time::timeout(DOM_TIMEOUT, context.engine.as_ref()?.ask(&expression)).await.ok()? };
            match tauri::async_runtime::block_on(asked) {
                Some(value) => (200, serde_json::json!({ "value": value, "at": crate::ytmusic::page(app).and_then(|page| bounds_of(app, &page)), "movedAtMs": crate::ytmusic::MOVED_AT_MS.load(std::sync::atomic::Ordering::SeqCst), "kept": crate::ytmusic::page(app).and_then(|page| crate::ytmusic::storage::kept(&page)), "audible": crate::ytmusic::page(app).and_then(|page| crate::ytmusic::process::audible(&page)) }).to_string()),
                None => (504, r#"{"error":"the page did not answer"}"#.into()),
            }
        }
        Ok(ControlRequest::PlayerSheet(expression)) => {
            let Some(sheet) = crate::ytmusic::account::sheet(app) else { return (409, r#"{"error":"no sheet is open"}"#.into()) };
            let (tx, answer) = std::sync::mpsc::channel();
            let asked = sheet.eval_with_callback(expression, move |value| drop(tx.send(value)));
            match asked.ok().and_then(|()| answer.recv_timeout(DOM_TIMEOUT).ok()) {
                Some(value) => (200, serde_json::json!({ "value": value, "at": bounds_of(app, &sheet) }).to_string()),
                None => (504, r#"{"error":"the sheet did not answer"}"#.into()),
            }
        }
        Ok(ControlRequest::Update) => (200, serde_json::to_string(&update::update_state(app.clone())).unwrap_or_default()),
        Ok(ControlRequest::UpdateCheck) => {
            update::look_now(app);
            (202, String::new())
        }
        Ok(ControlRequest::UpdateOpen) => {
            update::update_open_release(app.clone());
            (202, String::new())
        }
        Ok(ControlRequest::Leave(_) | ControlRequest::PlayerRate { .. }) => (202, String::new()), // done in `start`
        Ok(ControlRequest::Home) => (200, app.state::<AppContext>().home.made_of().to_string()),
        Ok(ControlRequest::Aux(change)) => {
            set_aux(app, change);
            (204, String::new())
        }
        Ok(ControlRequest::ExtensionReport(report)) => match crate::bridge::server::take_report(*report, &context.bridge) {
            Some(reply) => (200, serde_json::to_string(&reply).unwrap_or_default()),
            None => (422, r#"{"error":"not a report"}"#.into()),
        },
        Ok(ControlRequest::PlayerCrash) => match crate::ytmusic::page(app).map(|page| crate::ytmusic::process::crash(&page)) {
            Some(Ok(())) => (204, String::new()),
            _ => (409, r#"{"error":"no page to crash"}"#.into()),
        },
        Ok(ControlRequest::PlayerAutoplay(on)) => (200, serde_json::to_string(&context.player.set_autoplay(on)).unwrap_or_default()),
        Ok(ControlRequest::PlayerAudio { video_id, file }) => match player_audio(&video_id, file) {
            Some(audio) => {
                *context.sync_audio.lock().unwrap_or_else(|e| e.into_inner()) = Some(audio);
                (204, String::new())
            }
            None => (400, serde_json::json!({ "error": format!("{video_id} is not a YouTube video id") }).to_string()),
        },
        Ok(ControlRequest::Captions { video_id, lang, file }) => match GivenCaptions::for_video(file, &video_id, &lang) {
            Some(captions) => {
                *context.captions.lock().unwrap_or_else(|e| e.into_inner()) = Some(captions);
                (204, String::new())
            }
            None => (400, serde_json::json!({ "error": format!("{video_id} is not a YouTube video id") }).to_string()),
        },
        Ok(ControlRequest::WindowDrag { width, height }) => {
            if crate::pointer::held::during(|| set_window_size(app, width, height)) {
                (204, String::new())
            } else {
                (500, r#"{"error":"the window took no other size (is it at this one already?)"}"#.into())
            }
        }
        Ok(ControlRequest::WindowUnder { x, y }) => {
            let under = crate::ytmusic::order::asked::under(app, (x.into(), y.into()));
            (200, serde_json::json!({ "under": under, "keyboard": crate::ytmusic::order::asked::keyboard(app) }).to_string())
        }
        Ok(ControlRequest::WindowMove { x, y }) => {
            if app.get_window("main").is_some_and(|w| w.set_position(tauri::LogicalPosition::new(x, y)).is_ok()) {
                (204, String::new())
            } else {
                (500, r#"{"error":"window not moved"}"#.into())
            }
        }
        Ok(ControlRequest::WindowSet { width, height }) => {
            if app.get_window("main").is_some_and(|w| crate::window_size::give(&w, Size { width: width.into(), height: height.into() }).is_ok()) {
                (204, String::new())
            } else {
                (500, r#"{"error":"window not resized"}"#.into())
            }
        }
        Err(RouteError::NotFound) => (404, r#"{"error":"not found"}"#.into()),
        Err(RouteError::BadRequest(message)) => (400, serde_json::json!({ "error": message }).to_string()),
    }
}

fn set_fake(context: &AppContext, track: Option<FakeTrack>) {
    // The audio first: the track's sync session may start as soon as the track is set.
    *context.sync_audio.lock().unwrap_or_else(|e| e.into_inner()) = sync_audio_of(track.as_ref());
    context.fake.plays_at(track.as_ref().map_or(FakeVolume::None, |track| match (track.volume, track.asks) {
        (None, _) => FakeVolume::None,
        (Some(at), None) => FakeVolume::At(at),
        (Some(at), Some(allows)) => FakeVolume::Unasked { at, allows },
    }));
    context.fake.set(track.map(|t| NowPlaying {
        source: "fake".into(),
        title: t.title,
        artist: t.artist,
        album: t.album,
        duration_ms: Some(t.duration_ms),
        position_ms: t.position_ms,
        position_at_ms: now_ms(),
        playing: t.playing,
        video_id: None,
        rate_permille: None,
    }));
}

/// `LINEA_FAKE_TRACK`: the fake track already playing as the app opens, as `POST fake-source` takes it. A track this
/// cannot read ends the app: its test would go on with nothing playing.
pub fn start_playing(context: &AppContext) {
    let Ok(track) = std::env::var("LINEA_FAKE_TRACK") else { return };
    match serde_json::from_str(&track) {
        Ok(track) => set_fake(context, Some(track)),
        Err(error) => {
            eprintln!("LINEA_FAKE_TRACK is not a fake track: {error}");
            std::process::exit(2);
        }
    }
}

/// `main`'s size, read on the main thread (`window_size::inner`).
fn window_size(window: &tauri::Window) -> Option<Size> {
    let (tx, rx) = mpsc::channel();
    let main = window.clone();
    let read = move || {
        let _ = tx.send(crate::window_size::inner(&main).ok());
    };
    window.run_on_main_thread(read).ok()?;
    rx.recv().ok()?
}

/// Where the whole window is on the desktop, borders included, in physical pixels.
fn place(window: &tauri::Window, body: &mut serde_json::Value) {
    let (Ok(at), Ok(size), Ok(scale)) = (window.outer_position(), window.outer_size(), window.scale_factor()) else { return };
    body["x"] = at.x.into();
    body["y"] = at.y.into();
    body["outerWidth"] = size.width.into();
    body["outerHeight"] = size.height.into();
    body["scaleFactor"] = scale.into();
}

fn set_window_size(app: &AppHandle, width: u32, height: u32) -> bool {
    app.get_window("main").is_some_and(|w| w.set_size(tauri::LogicalSize::new(width, height)).is_ok())
}

/// Where a webview over Linea's page is in the window, in that page's pixels.
fn bounds_of(app: &AppHandle, webview: &tauri::Webview) -> Option<serde_json::Value> {
    let scale = app.get_window("main")?.scale_factor().ok()?;
    let at = webview.bounds().ok()?;
    let (position, size) = (at.position.to_logical::<f64>(scale), at.size.to_logical::<f64>(scale));
    Some(serde_json::json!({ "x": position.x, "y": position.y, "width": size.width, "height": size.height }))
}

/// The audio the sync gets for the player's video `video_id`; `None` when that is not a video id.
pub fn player_audio(video_id: &str, file: PathBuf) -> Option<GivenAudio> {
    GivenAudio::for_video(file, video_id)
}

/// What only the control build sees, next to the app's state in `GET state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlView {
    /// The links a webview asked to open in a new window, recorded and never opened (`on_new_window`).
    pub opened_urls: Vec<String>,
    /// How many windows the app has.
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
        .get_webview("main")
        .and_then(|page| page.eval(&script).ok())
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
