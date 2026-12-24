//! The YouTube Music page as the player's engine (docs/plans/2026-12-23-youtube-music.md, Task 3): a webview of the
//! `main` window that only takes orders. `page.js` runs in it, and nothing in it reaches Linea: this side reads what it
//! says (`reading`), decides what to do with it (`driver`) and when it may be seen (`place`).
mod driver;
#[cfg(target_os = "linux")]
pub mod native;
mod place;
mod reading;

use std::time::{Duration, Instant};

use linea_core::player::PlayerCommand;
use serde_json::Value;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, Position, Size, Webview, WebviewBuilder, WebviewUrl};
use tokio::sync::{mpsc, oneshot};

use crate::app_state::AppContext;
use crate::player::window::Links;
use driver::{Driver, Effect, Event, Now, READ_MS};
use place::Bounds;
pub use place::Rect;

/// What runs at the start of every document of the page, after `window.__LINEA_ORIGIN` is set: the song's rules and
/// the page's script, in one function, so that nothing but `window.__linea` is left in the page.
const SCRIPT: &str = concat!("(() => {\n\"use strict\";\n", include_str!("song.js"), include_str!("page.js"), "})();\n");

/// The page's own webview, which no capability names.
pub const LABEL: &str = "youtube-music";
/// Whether the page is over Linea's screen, showing the video: a `bool`, only to `main`, at every change.
pub const SEEN_EVENT: &str = "linea://video-seen";
/// The video's corners: `VIDEO_RADIUS` of `src/player/layout.ts`.
const RADIUS: u32 = 10;
/// The page's size before Linea's screen has a place for it: the smallest that YouTube takes.
const FIRST_SIZE: PhysicalSize<u32> = PhysicalSize::new(480, 270);
/// Out of the window, where the page plays on.
const AWAY_X: f64 = -4000.0;
/// Each answer comes as a string of JSON, whatever the webview makes of an object. `null`: the page has no script of ours.
const READ: &str = "JSON.stringify(window.__linea ? window.__linea.snapshot() : null)";

/// Where the page is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub origin: String,
    /// The page keeps nothing: neither what it had before nor what it is given.
    pub forgets: bool,
}

/// The page's one owner. It is dropped by nobody: it lives as long as the app.
#[derive(Clone)]
pub struct Engine(mpsc::UnboundedSender<Order>);

enum Order {
    Event(Event),
    Ask(String, oneshot::Sender<Option<Value>>),
}

impl Engine {
    /// Nothing opens yet: the page comes when the player waits for it (`YouTubePlayer::awaits`).
    pub fn start(app: &AppHandle, site: Site) -> Engine {
        let (orders, inbox) = mpsc::unbounded_channel();
        let engine = Engine(orders);
        let worker = Worker { app: app.clone(), engine: engine.clone(), page: None, size: FIRST_SIZE, scale: 1.0, driver: Driver::new(&site.origin, if cfg!(target_os = "linux") { 0 } else { RADIUS }), site };
        tauri::async_runtime::spawn(worker.run(inbox));
        engine
    }

    /// The player's orders, but `Show`. Never waits: the player may be asked from any thread.
    pub fn command(&self, command: PlayerCommand) {
        self.event(Event::Command(command));
    }

    /// Where Linea's screen keeps the video now; `None` puts the page out of sight, playing.
    pub fn place(&self, rect: Option<Rect>) {
        self.event(Event::Place(rect));
    }

    /// The value of a JavaScript expression in the page; `None` with no page, or no answer.
    #[cfg_attr(not(feature = "control"), allow(dead_code, reason = "the Home asks the page with it: Task 4 of the plan"))]
    pub async fn ask(&self, expression: &str) -> Option<Value> {
        let (tx, answer) = oneshot::channel();
        self.0.send(Order::Ask(format!("JSON.stringify({expression})"), tx)).ok()?;
        answer.await.ok()?
    }

    fn event(&self, event: Event) {
        let _ = self.0.send(Order::Event(event));
    }
}

/// The JSON of the string that `JSON.stringify` made in the page, which came as JSON itself.
fn value_of(answer: &str) -> Option<Value> {
    serde_json::from_str(&serde_json::from_str::<String>(answer).ok()?).ok()
}

/// Everything that touches the page, one thing at a time.
struct Worker {
    app: AppHandle,
    engine: Engine,
    site: Site,
    driver: Driver,
    page: Option<Webview>,
    /// The size the page has: it keeps it out of sight.
    size: PhysicalSize<u32>,
    scale: f64,
}

impl Worker {
    async fn run(mut self, mut inbox: mpsc::UnboundedReceiver<Order>) {
        let born = Instant::now();
        let mut ticks = tokio::time::interval(Duration::from_millis(READ_MS));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let event = tokio::select! {
                order = inbox.recv() => match order {
                    Some(Order::Event(event)) => event,
                    Some(Order::Ask(script, tx)) => {
                        self.eval(script, tx);
                        continue;
                    }
                    None => return,
                },
                _ = ticks.tick() => Event::Tick,
            };
            let app = self.app.clone();
            let Some(context) = app.try_state::<AppContext>() else { continue }; // the app is starting
            if matches!(event, Event::Tick | Event::Place(_)) {
                self.scale = app.get_window("main").and_then(|window| window.scale_factor().ok()).unwrap_or(self.scale);
            }
            let now = Now { ms: u64::try_from(born.elapsed().as_millis()).unwrap_or(u64::MAX), awaits: context.player.awaits(), scale: self.scale };
            for effect in self.driver.on(event, now) {
                self.act(effect, &context);
            }
        }
    }

    fn act(&mut self, effect: Effect, context: &AppContext) {
        match effect {
            Effect::Open => {
                if let Err(error) = self.open() {
                    tracing::warn!(%error, "the YouTube Music page did not open");
                }
            }
            Effect::Read(turn) => {
                let (tx, answer) = oneshot::channel();
                self.eval(READ.into(), tx);
                let engine = self.engine.clone();
                tauri::async_runtime::spawn(async move {
                    // No answer at all is not one: the driver counts for how long.
                    let Ok(answer) = answer.await else { return };
                    engine.event(Event::Answer { turn, page: answer.and_then(|page| serde_json::from_value(page).ok()) });
                });
            }
            Effect::Tell(words) => {
                if let Some(Err(error)) = self.page.as_ref().map(|page| page.eval(format!("window.__linea?.{words}"))) {
                    tracing::warn!(%error, "the YouTube Music page was not told");
                }
            }
            Effect::Move(bounds) => {
                let _ = self.app.emit_to("main", SEEN_EVENT, bounds.is_some());
                if let Some(Err(error)) = self.page.as_ref().map(|page| page.set_bounds(self.rect_at(bounds))) {
                    tracing::warn!(%error, "the YouTube Music page did not move");
                }
                self.size = bounds.map_or(self.size, |at| PhysicalSize::new(at.width, at.height));
            }
            Effect::Browse(url) => self.app.state::<Links>().open(&self.app, &url),
            Effect::Ready(session) => context.player.frame_ready(session),
            Effect::Session(artist) => context.player.session_is(&artist),
            Effect::Report(report) => context.player.report(report),
            Effect::Reload(load_id) => {
                tracing::info!("the YouTube Music page lost its song: asked for again");
                context.player.reload(load_id);
            }
            Effect::Fail(load_id, reason) => {
                tracing::warn!(reason, "the YouTube Music page failed");
                context.player.fail(load_id, reason);
            }
        }
    }

    fn rect_at(&self, bounds: Option<Bounds>) -> tauri::Rect {
        let (position, size) = match bounds {
            Some(at) => (Position::from(PhysicalPosition::new(at.x, at.y)), PhysicalSize::new(at.width, at.height)),
            None => (LogicalPosition::new(AWAY_X, 0.0).into(), self.size),
        };
        tauri::Rect { position, size: Size::from(size) }
    }

    /// A script whose value is a string of JSON.
    fn eval(&self, script: String, answer: oneshot::Sender<Option<Value>>) {
        let Some(page) = &self.page else { return };
        let answer = std::sync::Mutex::new(Some(answer));
        let _ = page.eval_with_callback(script, move |value| {
            if let Some(answer) = answer.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = answer.send(value_of(&value));
            }
        });
    }

    fn open(&mut self) -> tauri::Result<()> {
        let home = tauri::Url::parse(&self.site.origin).map_err(tauri::Error::InvalidUrl)?;
        if let Some(page) = &self.page {
            return page.navigate(home);
        }
        let window = self.app.get_window("main").ok_or(tauri::Error::WindowNotFound)?;
        let engine = self.engine.clone();
        let builder = WebviewBuilder::new(LABEL, WebviewUrl::External(home));
        // SPIKE (docs/spikes/ytmusic/audio-da-pagina.md), never to be merged: a script of the spike's own, before Linea's.
        #[cfg(feature = "control")]
        let builder = match std::env::var("LINEA_SPIKE_PAGE_SCRIPT").ok().and_then(|path| std::fs::read_to_string(path).ok()) {
            Some(script) => builder.initialization_script(script),
            None => builder,
        };
        let builder = builder
            .initialization_script(format!("window.__LINEA_ORIGIN = {};\n{SCRIPT}", Value::from(self.site.origin.as_str())))
            .transparent(true)
            // The person may be typing in Linea's search.
            .focused(false)
            .incognito(self.site.forgets)
            .on_new_window(Links::hook(&self.app))
            // Only of the page itself, never of a frame in it (`on_navigation` does not tell them apart).
            .on_page_load(move |_, load| {
                if load.event() == PageLoadEvent::Started {
                    engine.event(Event::Document(load.url().clone()));
                }
            });
        #[cfg(target_os = "macos")]
        let builder = match safari_agent() {
            Some(agent) => builder.user_agent(&agent),
            None => builder,
        };
        let away = self.rect_at(None);
        let page = window.add_child(builder, away.position, away.size)?;
        #[cfg(not(target_os = "macos"))]
        self.app.state::<Links>().watch(&page);
        #[cfg(target_os = "linux")]
        {
            page.with_webview(|page| crate::pointer::border::lets_drag(&page.inner()))?;
            native::soft(&page)?;
            native::draw_apart(&page, f64::from(RADIUS))?;
            if let Some(main) = self.app.get_webview("main") {
                native::draw_apart(&main, 0.0)?;
            }
        }
        self.page = Some(page);
        Ok(())
    }
}

/// Safari's own user agent, with this Mac's version of it: YouTube Music refuses WKWebView's ("not optimized for your
/// browser"). The other webviews' own do.
#[cfg(target_os = "macos")]
fn safari_agent() -> Option<String> {
    let read = std::process::Command::new("defaults").args(["read", "/Applications/Safari.app/Contents/Info", "CFBundleShortVersionString"]).output().ok()?;
    let version = String::from_utf8(read.stdout).ok()?;
    let version = version.trim();
    (!version.is_empty()).then(|| format!("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{version} Safari/605.1.15"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_the_json_of_a_string_of_json() {
        assert_eq!(value_of(r#""{\"ready\":true}""#), Some(serde_json::json!({ "ready": true })));
        assert_eq!(value_of(r#""null""#), Some(Value::Null));
        for odd in ["", "null", "{}", r#""{""#] {
            assert_eq!(value_of(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_corners_are_the_ones_of_the_place_linea_keeps_for_the_video() {
        assert!(include_str!("../../../src/player/layout.ts").contains(&format!("export const VIDEO_RADIUS = {RADIUS};")));
    }
}
