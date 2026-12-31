//! The YouTube Music page as the player's engine (docs/plans/2026-12-23-youtube-music.md, Task 3): a webview of the
//! `main` window that only takes orders. `page.js` runs in it, and nothing in it reaches Linea: this side reads what it
//! says (`reading`), decides what to do with it (`driver`) and when it may be seen (`place`).
pub mod account;
mod audio;
mod driver;
mod forget;
pub mod home;
#[cfg(target_os = "linux")]
pub mod native;
#[cfg(target_os = "linux")]
mod output;
pub mod order;
mod pairs;
mod place;
pub mod process;
mod radio;
pub mod rating;
mod reading;
pub mod storage;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use linea_core::player::{PlayerCommand, ReportedState};
use linea_sync::page::{PagePart, PARTS};
use serde_json::Value;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, Position, Size, Webview, WebviewBuilder, WebviewUrl};
use tokio::sync::{mpsc, oneshot, watch};

use crate::app_state::AppContext;
use crate::player::window::Links;
use audio::{Audio, Heard, Say};
use driver::{Driver, Effect, Event, Now, Top, LOOK_MS, READ_MS};
use place::Bounds;
use reading::Key;
pub use place::{Kept, Rect};
pub use storage::Storage;

/// What runs at the start of every document of the page, after `window.__LINEA_ORIGIN` is set: the song's rules, the
/// page's script and its audio's, in one function, so that nothing but `window.__linea` is left in the page.
const SCRIPT: &str = concat!("(() => {\n\"use strict\";\n", include_str!("song.js"), include_str!("picture.js"), include_str!("page.js"), include_str!("audio.js"), "})();\n");

/// The page's own webview, which no capability names: this and its number (`Worker::pages`). One that goes may still have
/// something to say as the next one comes, and is told apart.
const LABEL: &str = "youtube-music-";
/// Whether the page is over Linea's screen, showing the video: a `bool`, only to `main`, at every change.
pub const SEEN_EVENT: &str = "linea://video-seen";
/// Whether Linea's page is over the clip, and has its background open there ([`Through`]).
const THROUGH_EVENT: &str = "linea://video-through";
/// Linea's page paints its background in two of its frames, and says so. A window that nobody sees draws none, and the music never waits
/// for one.
const PAINTS: Duration = Duration::from_millis(250);
/// One of Linea's own keys was pressed with the focus in the page: which (`KEY_EVENT` of src/lib/shortcuts.ts), only to `main`.
const KEY_EVENT: &str = "linea://page-key";
/// The video's corners: `VIDEO_RADIUS` of `src/player/layout.ts`.
const RADIUS: u32 = 10;
/// The first size of the window with the clip (`PLAYER_DEFAULT_SIZE` in src/player/layout.ts), in its page's pixels.
const CLIP_WINDOW: [u32; 2] = [960, 530];
/// Out of the window, where the page plays on.
const AWAY_X: f64 = -4000.0;
/// The page gives up on an ask of its own after 10 s, and says so; one that says nothing at all is given up here.
const ANSWER: Duration = Duration::from_secs(15);
/// The most that is taken of one snapshot: it is under 1 KB.
const SNAPSHOT_BYTES: usize = 64 * 1024;
/// The same of any other answer: the longest one measured, a Home, had 55 KB.
const ANSWER_BYTES: usize = 2 * 1024 * 1024;

/// When the page was last put anywhere, by the clock of every process: an event tells the window of it once its thread is
/// free, which on a busy machine is after what comes next.
#[cfg(feature = "control")]
pub static MOVED_AT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(feature = "control")]
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// `call` of the page's script, as a string of JSON, whatever the webview makes of an object. `null`: the page has no
/// script of ours, as a document that is only starting.
fn of_the_page(call: &str) -> String {
    format!("(window.__linea ? window.__linea.{call} : null)")
}

/// Where the page is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub origin: String,
    pub storage: Storage,
}

/// What [`THROUGH_EVENT`] says. The page answers with its number (`player_covered`) once the background is painted so.
#[derive(Debug, Clone, Copy, serde::Serialize)]
struct Through {
    open: bool,
    turn: u64,
}

/// The page's one owner. It is dropped by nobody: it lives as long as the app.
#[derive(Clone)]
pub struct Engine {
    orders: mpsc::UnboundedSender<Order>,
    video_seen: Arc<AtomicBool>,
    /// The last [`Through`] that Linea's page said it has painted.
    covered: Arc<watch::Sender<u64>>,
    /// The document that is there gave its Home: another ask for it is for a newer one, and what comes after it can be asked for.
    gave_home: Arc<AtomicBool>,
    /// Held while the page asks what a song is to the account, its other recording or its rating: one ask at a time. The first
    /// ones of a page may never be answered, and nothing calls them off. (Over HTTP/1.1, as the fake page is, each keeps one of
    /// the six connections WebView2 has for a site.)
    describes: Arc<tokio::sync::Mutex<()>>,
    /// Held while the page makes a change of a rating: one at a time, in the order they were asked for (`rating::change`).
    rates: Arc<tokio::sync::Mutex<()>>,
}

enum Order {
    /// Something happened to the sheet of this number (`None`: to the one there is), and where its place is now.
    Sheet(Option<u64>, account::Happens),
    SheetPlace(Rect),
    /// The account's things go, with the page closed and nothing else done meanwhile (`account::music_sign_out`).
    SignOut,
    Event(Event),
    /// Who sent it is told once all that was sent before it is done ([`Engine::settled`]).
    Settled(oneshot::Sender<()>),
    /// Somebody waits for the page itself (`Engine::up`).
    Wait(Waits),
    /// Of the page's webview `n`: of one that is gone it says nothing.
    Of(u64, Event),
    Ask(String, oneshot::Sender<String>),
    /// The sync wants the audio of this video (`Engine::listen`).
    Listen(String, mpsc::Sender<PagePart>),
    /// What came of a question of [`Audio`]'s; `None` when that was nothing we know.
    Heard(u64, Option<Heard>),
}

/// Who waits for the page itself, told whether somebody is signed in to it, or `"consent"`: YouTube asks for that first.
/// Dropped, the page closed.
struct Waits {
    /// The person pressed something that waits for it.
    pressed: bool,
    tells: oneshot::Sender<Result<bool, &'static str>>,
}

impl Engine {
    /// Nothing opens yet: the page comes when the player waits for it (`Wants::awaits`).
    pub fn start(app: &AppHandle, site: Site) -> Engine {
        let (orders, inbox) = mpsc::unbounded_channel();
        let engine = Engine { orders, video_seen: Arc::default(), covered: Arc::default(), gave_home: Arc::default(), describes: Arc::default(), rates: Arc::default() };
        let worker = Worker { app: app.clone(), engine: engine.clone(), page: None, pages: 0, through: 0, times: Times::default(), size: PhysicalSize::default(), scale: 1.0, #[cfg(target_os = "linux")] corners: Arc::new([const { std::sync::atomic::AtomicU32::new(RADIUS) }; 4]), #[cfg(target_os = "linux")] output: output::Output::start({ let engine = engine.clone(); move |event| engine.event(event) }), audio: Audio::default(), sheet: account::Sheet::default(), waiting: Vec::new(), driver: Driver::new(&site.origin, cfg!(not(target_os = "linux")), first_place(crate::settings::get_settings().last_player_size)), site };
        tauri::async_runtime::spawn(worker.run(inbox));
        engine
    }

    /// Whether the page is over Linea's screen now ([`SEEN_EVENT`] says when it changes).
    pub fn video_seen(&self) -> bool {
        self.video_seen.load(Ordering::SeqCst)
    }

    /// The player's orders, but `Show`. Never waits: the player may be asked from any thread.
    pub fn command(&self, command: PlayerCommand) {
        self.event(Event::Command(command));
    }

    /// Where Linea's screen keeps the page now; `None` puts it out of sight, playing.
    pub fn place(&self, kept: Option<Kept>) {
        self.event(Event::Place(kept));
    }

    /// Once the page is where it was last told to be, or half a second later: a form never waits longer for it.
    pub async fn settled(&self) {
        let (tx, done) = oneshot::channel();
        if self.orders.send(Order::Settled(tx)).is_ok() {
            let _ = tokio::time::timeout(2 * PAINTS, done).await;
        }
    }

    /// Linea's page has painted its background over the clip's place, for the [`Through`] of this number.
    pub fn covered(&self, turn: u64) {
        self.covered.send_replace(turn);
    }

    /// A song is about to be asked for: the page opens now, if it is not there.
    pub fn prepare(&self) {
        self.event(Event::Prepare);
    }

    /// Linea's window is in view again: a page that slept, or went, with its song paused is woken up for it.
    pub fn seen(&self) {
        self.event(Event::Seen);
    }

    /// The scale of its window's monitor changed.
    pub fn rescaled(&self) {
        self.event(Event::Rescaled);
    }

    /// The player waits for the page from now on (`Wants::awaits`).
    pub fn awaited(&self) {
        self.event(Event::Awaited);
    }

    /// The process of a webview of the app is gone (macOS).
    #[cfg(target_os = "macos")]
    pub fn ended(&self, webview: &Webview) {
        if let Some(number) = number_of(webview.label()) {
            let _ = self.orders.send(Order::Of(number, Event::Ended));
        }
    }

    /// The audio of `video_id`, the song the page has or is about to be asked for (`linea_sync::page`).
    pub fn listen(&self, video_id: &str) -> mpsc::Receiver<PagePart> {
        let (tx, rx) = mpsc::channel(PARTS);
        let _ = self.orders.send(Order::Listen(video_id.into(), tx));
        rx
    }

    /// What came of one of the page's own asks, `call` (`page.js`, "what only the page can ask for"); `None` when it
    /// failed, or the page is gone.
    async fn answer(&self, call: &str) -> Option<Value> {
        self.answered(call, ANSWER).await.map(|mut one| one["answer"].take())
    }

    /// The same, with what the page says of it (`signedIn`, `more`), given up after `limit`.
    async fn answered(&self, call: &str, limit: Duration) -> Option<Value> {
        let all = async {
            let n = self.ask(&of_the_page(call)).await?.as_u64()?;
            loop {
                let one = self.ask(&of_the_page(&format!("answers({n})"))).await?;
                match one["state"].as_str()? {
                    "waiting" => tokio::time::sleep(Duration::from_millis(READ_MS)).await,
                    "done" => return Some(one),
                    _ => return None,
                }
            }
        };
        tokio::time::timeout(limit, all).await.ok()?
    }

    /// The value of a JavaScript expression in the page; `None` with no page, or a page that goes before it answers. A
    /// page that hangs never answers: whoever asks counts the time.
    pub async fn ask(&self, expression: &str) -> Option<Value> {
        let (tx, answer) = oneshot::channel();
        self.orders.send(Order::Ask(format!("JSON.stringify({expression})"), tx)).ok()?;
        value_of(&answer.await.ok()?, ANSWER_BYTES)
    }

    fn event(&self, event: Event) {
        let _ = self.orders.send(Order::Event(event));
    }
}

/// The JSON of the string that `JSON.stringify` made in the page, which came as JSON itself. `None` for one longer than
/// `most` bytes: it is not read at all.
fn value_of(answer: &str, most: usize) -> Option<Value> {
    if answer.len() > most {
        tracing::warn!(bytes = answer.len(), most, "the YouTube Music page said too much: not read");
        return None;
    }
    serde_json::from_str(&serde_json::from_str::<String>(answer).ok()?).ok()
}

/// The number of the page whose webview has this `label`; `None` for a webview that is no page.
fn number_of(label: &str) -> Option<u64> {
    label.strip_prefix(LABEL)?.parse().ok()
}

/// The page's webview now. One that closes may be there for a moment more.
pub fn page(app: &AppHandle) -> Option<Webview> {
    app.webviews().into_iter().filter_map(|(label, page)| Some((number_of(&label)?, page))).max_by_key(|(number, _)| *number).map(|(_, page)| page)
}

/// Everything that touches the page, one thing at a time.
struct Worker {
    app: AppHandle,
    engine: Engine,
    site: Site,
    driver: Driver,
    page: Option<Webview>,
    /// How many there have been: the number of the one there now.
    pages: u64,
    /// How many times Linea's background was opened over the clip, or closed.
    through: u64,
    times: Times,
    /// The page's, out of sight ([`Effect::Stays`]).
    size: PhysicalSize<u32>,
    /// The radii it is drawn with ([`Effect::Corners`]).
    #[cfg(target_os = "linux")]
    corners: native::Corners,
    scale: f64,
    audio: Audio,
    sheet: account::Sheet,
    /// Who waits for the page itself ([`Order::Wait`]).
    waiting: Vec<Waits>,
    #[cfg(target_os = "linux")]
    output: output::Output,
}

/// Where the time goes until a song plays, for the log.
#[derive(Default)]
struct Times {
    opened: Option<Instant>,
    /// The song's `load(…)`, as the page was told it, and when.
    loaded: Option<(String, Instant)>,
}

impl Times {
    fn event(&mut self, event: &Event) {
        if let (Event::Document(_), Some(opened)) = (event, self.opened) {
            tracing::info!(ms = opened.elapsed().as_millis() as u64, "the YouTube Music page has a document");
        }
    }

    fn effect(&mut self, effect: &Effect) {
        let since = |at: Instant| at.elapsed().as_millis() as u64;
        match effect {
            Effect::Open => {
                tracing::info!("the YouTube Music page opens");
                self.opened = Some(Instant::now());
            }
            // Its first words, once it has a player.
            Effect::Tell(words) if words.starts_with("only(") => {
                if let Some(opened) = self.opened.take() {
                    tracing::info!(ms = since(opened), "the YouTube Music page is ready");
                }
            }
            Effect::Tell(words) if words.starts_with("load(") => self.loaded = Some((words.clone(), Instant::now())),
            Effect::Report(report) if report.state == ReportedState::Playing && !report.ad => {
                // What the page still says of the song before is not of this one.
                if let Some((_, loaded)) = self.loaded.take_if(|(load, _)| load.ends_with(&format!(", {})", report.load_id))) {
                    tracing::info!(ms = since(loaded), "the song plays");
                }
            }
            _ => {}
        }
    }
}

impl Worker {
    async fn run(mut self, mut inbox: mpsc::UnboundedReceiver<Order>) {
        let born = Instant::now();
        let mut ticks = tokio::time::interval(Duration::from_millis(READ_MS));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut looks = tokio::time::interval(Duration::from_millis(LOOK_MS));
        looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let ms = || u64::try_from(born.elapsed().as_millis()).unwrap_or(u64::MAX);
        loop {
            let event = tokio::select! {
                order = inbox.recv() => match order {
                    Some(Order::Event(event)) => event,
                    Some(Order::SignOut) => Event::Leaves,
                    Some(Order::Settled(who)) => {
                        let _ = who.send(()); // who no longer waits is not told
                        continue;
                    }
                    Some(Order::Wait(who)) => {
                        self.waiting.push(who);
                        Event::Prepare
                    }
                    Some(Order::Of(page, event)) if page == self.pages => event,
                    Some(Order::Of(..)) => continue,
                    Some(Order::Sheet(of, happens)) => {
                        self.sheet_happens(of, happens);
                        continue;
                    }
                    Some(Order::SheetPlace(rect)) => {
                        self.sheet_place(rect);
                        continue;
                    }
                    Some(Order::Ask(script, tx)) => {
                        self.eval(script, tx);
                        continue;
                    }
                    Some(Order::Listen(video_id, ear)) => {
                        self.audio.listen(video_id, ear);
                        continue;
                    }
                    Some(Order::Heard(ask, heard)) => {
                        let words = self.audio.heard(ask, heard, self.driver.sounds());
                        self.say(words);
                        continue;
                    }
                    None => return,
                },
                _ = ticks.tick(), if self.driver.listens() => Event::Tick,
                _ = looks.tick(), if self.driver.listens() && self.driver.ends(ms()) => Event::Look,
            };
            let app = self.app.clone();
            let Some(context) = app.try_state::<AppContext>() else { continue }; // the app is starting
            // One about to open has its size by it.
            if self.page.is_none() || matches!(event, Event::Tick | Event::Place(_) | Event::Rescaled) {
                self.scale = app.get_window("main").and_then(|window| window.scale_factor().ok()).unwrap_or(self.scale);
            }
            let now = Now { ms: ms(), wall_ms: linea_core::playback::now_ms(), wants: context.player.wants(), waited: !self.waiting.is_empty(), pressed: self.waiting.iter().any(|who| who.pressed), scale: self.scale };
            self.times.event(&event);
            if event == Event::Tick {
                // One asked of a page on its way would fail, and wait for the next time it may be asked.
                if self.driver.hears() {
                    radio::keep(&app, &self.engine);
                }
                #[cfg(target_os = "macos")]
                self.asks_whether_anything_comes();
                if self.driver.has_account() {
                    context.player.signed_in();
                    pairs::keep(&app, &self.engine);
                    pairs::search(&app);
                    rating::keep(&app, &self.engine);
                }
            }
            match &event {
                Event::Command(PlayerCommand::Load { video_id, load_id, .. }) => self.audio.plays(Some((*load_id, video_id))),
                Event::Command(PlayerCommand::Stop) => self.audio.plays(None),
                Event::Document(_) => {
                    self.audio.another_page();
                    context.player.asks_anew();
                    self.engine.gave_home.store(false, Ordering::SeqCst);
                }
                _ => {}
            }
            if event == Event::Rescaled {
                self.sheet_moves();
            }
            let (ticked, leaves) = (event == Event::Tick, event == Event::Leaves);
            for effect in self.driver.on(event, now) {
                self.times.effect(&effect);
                match effect {
                    Effect::Cover => self.paints(false).await,
                    Effect::Through => self.paints(true).await,
                    effect => self.act(effect, &context),
                }
            }
            #[cfg(target_os = "linux")]
            self.output.sounds(self.driver.to_sound(now));
            if leaves {
                self.signs_out().await;
            }
            if ticked && self.driver.hears() {
                let words = self.audio.tick();
                self.say(words);
                if let Some(effect) = self.driver.prepares(context.player.next_id(), now.ms) {
                    self.act(effect, &context);
                }
            }
        }
    }

    fn say(&self, words: Option<Say>) {
        match words {
            None => {}
            Some(Say::Tell(words)) => self.tell(&words),
            Some(Say::Ask(ask, words)) => {
                let (tx, answer) = oneshot::channel();
                self.eval(format!("JSON.stringify({})", of_the_page(&words)), tx);
                let engine = self.engine.clone();
                tauri::async_runtime::spawn(async move {
                    let heard = answer.await.ok().and_then(|answer| value_of(&answer, ANSWER_BYTES)).and_then(|heard| serde_json::from_value(heard).ok());
                    let _ = engine.orders.send(Order::Heard(ask, heard));
                });
            }
        }
    }

    fn tell(&self, words: &str) {
        if let Some(Err(error)) = self.page.as_ref().map(|page| page.eval(format!("window.__linea?.{words}"))) {
            tracing::warn!(%error, "the YouTube Music page was not told");
        }
    }

    /// Linea's background is told to open over the clip, or to close: the number of that.
    fn says_through(&mut self, open: bool) -> u64 {
        self.through += 1;
        let _ = self.app.emit_to("main", THROUGH_EVENT, Through { open, turn: self.through });
        self.through
    }

    /// [`Effect::Cover`] and [`Effect::Through`].
    async fn paints(&mut self, open: bool) {
        let turn = self.says_through(open);
        let mut covered = self.engine.covered.subscribe();
        if tokio::time::timeout(PAINTS, covered.wait_for(|last| *last >= turn)).await.is_err() {
            tracing::info!("Linea's page did not say that its background is painted");
        }
        crate::foot::on_the_screen();
    }

    fn act(&mut self, effect: Effect, context: &AppContext) {
        match effect {
            Effect::Top(top) => {
                let webview = match top {
                    Top::Linea => self.app.get_webview("main"),
                    Top::Page => self.page.clone(),
                };
                if let Some(Err(error)) = webview.map(|webview| order::raise(&webview)) {
                    tracing::warn!(%error, ?top, "the page and Linea's stay in the order they had");
                }
            }
            // The worker's own loop waits for them.
            Effect::Through | Effect::Cover => {}
            Effect::Open => {
                self.engine.gave_home.store(false, Ordering::SeqCst);
                context.player.asks_anew();
                if let Err(error) = self.open() {
                    tracing::warn!(%error, "the YouTube Music page did not open");
                }
            }
            Effect::Close => {
                tracing::info!("the YouTube Music page closes");
                self.waiting.clear();
                context.player.forget_ratings();
                self.close();
            }
            Effect::Read(turn) => {
                let (tx, answer) = oneshot::channel();
                self.eval(format!("JSON.stringify({})", of_the_page("snapshot()")), tx);
                let engine = self.engine.clone();
                tauri::async_runtime::spawn(async move {
                    // No answer at all is not one: the driver counts for how long.
                    let Ok(answer) = answer.await else { return };
                    engine.event(Event::Answer { turn, page: value_of(&answer, SNAPSHOT_BYTES).and_then(|page| serde_json::from_value(page).ok()) });
                });
            }
            Effect::Tell(words) => self.tell(&words),
            Effect::Move(bounds) => {
                self.engine.video_seen.store(bounds.is_some(), Ordering::SeqCst); // before it is told: who asks after is not behind
                let _ = self.app.emit_to("main", SEEN_EVENT, bounds.is_some());
                if let Some(Err(error)) = self.page.as_ref().map(|page| page.set_bounds(self.rect_at(bounds))) {
                    tracing::warn!(%error, "the YouTube Music page did not move");
                }
                #[cfg(feature = "control")]
                MOVED_AT_MS.store(now_ms(), Ordering::SeqCst);
            }
            #[cfg(target_os = "linux")]
            Effect::Corners(corners) => {
                for (now, corner) in self.corners.iter().zip(corners) {
                    now.store(corner, Ordering::Relaxed);
                }
                if let Some(page) = &self.page {
                    let _ = page.with_webview(|page| gtk::prelude::WidgetExt::queue_draw(&page.inner()));
                }
            }
            // It rounds itself.
            #[cfg(not(target_os = "linux"))]
            Effect::Corners(_) => {}
            Effect::Stays(size) => {
                self.size = size;
                if let Some(Err(error)) = self.page.as_ref().filter(|_| !self.engine.video_seen()).map(|page| page.set_bounds(self.rect_at(None))) {
                    tracing::warn!(%error, "the YouTube Music page has not the clip's size");
                }
            }
            Effect::Browse(url) => self.app.state::<Links>().open(&self.app, &url),
            Effect::Ready(session) => context.player.frame_ready(session),
            Effect::Up(signed_in) => {
                for who in self.waiting.drain(..) {
                    let _ = who.tells.send(Ok(signed_in)); // who no longer waits is not told
                }
            }
            Effect::Report(report) => context.player.report(report),
            Effect::Reload(load_id) => {
                tracing::info!("the YouTube Music page lost its song: asked for again");
                context.player.reload(load_id);
            }
            Effect::GoOn => context.player.go_on(),
            Effect::Consent { page, opens } => self.consent(page, opens),
            Effect::SoundsAt(percent) => context.player.sounds_at(percent),
            // Whoever listens goes on: the song may be tried again, and nobody would listen to it anew.
            Effect::Fail(load_id, reason) => {
                tracing::warn!(reason, "the YouTube Music page failed");
                context.player.fail(load_id, reason);
            }
            Effect::Key(key) => {
                // The search's field, or whoever opened what closes, is in Linea's page: the focus of the window goes there first.
                if key != Key::Play {
                    if let Some(Err(error)) = self.app.get_webview("main").map(|main| main.set_focus()) {
                        tracing::warn!(%error, "Linea's page did not take the focus");
                    }
                }
                let _ = self.app.emit_to("main", KEY_EVENT, key);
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

    /// A script whose value is a string of JSON. It comes on the main thread, and is read by whoever waits for it, on theirs.
    fn eval(&self, script: String, answer: oneshot::Sender<String>) {
        let Some(page) = &self.page else { return };
        let answer = Mutex::new(Some(answer));
        let _ = page.eval_with_callback(script, move |value| {
            if let Some(answer) = answer.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = answer.send(value);
            }
        });
    }

    #[cfg(target_os = "macos")]
    fn asks_whether_anything_comes(&self) {
        let Some(page) = self.page.as_ref().filter(|_| self.driver.is_opening()) else { return };
        let (engine, number) = (self.engine.clone(), self.pages);
        let _ = process::when_nothing_comes(page, move || drop(engine.orders.send(Order::Of(number, Event::NothingComes))));
    }

    fn close(&mut self) {
        self.pages += 1; // nothing more is heard of it
        self.audio.another_page();
        let Some(page) = self.page.take() else { return };
        #[cfg(not(windows))]
        let _ = process::end(&page);
        if let Err(error) = page.close() {
            tracing::warn!(%error, "the YouTube Music page did not close");
        }
    }

    /// Always a new webview: one whose process hangs goes nowhere it is told to.
    fn open(&mut self) -> tauri::Result<()> {
        let home = tauri::Url::parse(&self.site.origin).map_err(tauri::Error::InvalidUrl)?;
        self.close();
        let number = self.pages;
        let window = self.app.get_window("main").ok_or(tauri::Error::WindowNotFound)?;
        let engine = self.engine.clone();
        let builder = WebviewBuilder::new(format!("{LABEL}{number}"), WebviewUrl::External(home))
            .initialization_script(format!("window.__LINEA_ORIGIN = {};\nwindow.__LINEA_SOFT = {};\n{SCRIPT}", Value::from(self.site.origin.as_str()), cfg!(target_os = "linux")))
            .transparent(true)
            // The person may be typing in Linea's search.
            .focused(false)
            .on_new_window(Links::hook(&self.app))
            // Only of the page itself, never of a frame in it. `on_navigation` is asked for the frames' too on macOS and Linux,
            // with nothing but the address (measured), so nothing is refused there: an ad's frame would be, or a sign-in's.
            .on_page_load(move |_, load| {
                if load.event() == PageLoadEvent::Started {
                    let _ = engine.orders.send(Order::Of(number, Event::Document(load.url().clone())));
                }
            });
        #[cfg(target_os = "macos")]
        let builder = match safari_agent() {
            Some(agent) => builder.user_agent(&agent),
            None => builder,
        };
        let builder = self.site.storage.give(builder);
        let away = self.rect_at(None);
        #[cfg(target_os = "linux")]
        let page = native::add_soft(&window, builder, away.position, away.size)?;
        #[cfg(not(target_os = "linux"))]
        let page = window.add_child(builder, away.position, away.size)?;
        let engine = self.engine.clone();
        process::watch(&page, move || drop(engine.orders.send(Order::Of(number, Event::Ended))))?;
        #[cfg(not(target_os = "macos"))]
        self.app.state::<Links>().watch(&page);
        // It was born over the others, and over the window's border too.
        #[cfg(windows)]
        order::raise(&page)?;
        #[cfg(target_os = "linux")]
        {
            page.with_webview(|page| crate::pointer::border::lets_drag(&page.inner()))?;
            #[cfg(feature = "control")]
            crate::player::window::allow_popups_without_gesture(&page);
            native::draw_apart(&page, self.corners.clone())?;
        }
        self.page = Some(page);
        Ok(())
    }
}

/// `does` in one turn of the window's thread, and what came of it.
pub fn on_main<T: Send + 'static>(window: &tauri::Window, does: impl FnOnce() -> tauri::Result<T> + Send + 'static) -> tauri::Result<T> {
    let (tx, done) = std::sync::mpsc::channel();
    window.run_on_main_thread(move || drop(tx.send(does())))?;
    done.recv().map_err(|_| tauri::Error::FailedToReceiveMessage)?
}

/// The page that plays, if it is seen.
fn seen_page(app: &AppHandle) -> Option<Webview> {
    let seen = app.state::<AppContext>().engine.as_ref().is_some_and(Engine::video_seen);
    page(app).filter(|_| seen)
}

/// How far down the window the page that plays ends, in real pixels, if it is seen.
#[cfg(any(windows, target_os = "macos"))]
pub fn seen_until(window: &tauri::Window) -> Option<i32> {
    let page = seen_page(window.app_handle())?;
    Some(page.position().ok()?.y + page.size().ok()?.height as i32)
}

/// The window goes (`window_goes`: its corner, by as much the other way) and the page moves by this much in it, in Linea's own
/// pixels, if it is seen: the clip stays on the screen (`window_size::ad_room`). On the main thread. Linea's screen says the same
/// place a moment later ([`Engine::place`]), and from then on it is that one's.
pub fn stays_as(window: &tauri::Window, (right, down): (f64, f64), window_goes: impl FnOnce() -> tauri::Result<()>) -> tauri::Result<()> {
    let Some(page) = seen_page(window.app_handle()) else { return window_goes() };
    let scale = window.scale_factor()?;
    let from = page.position()?;
    let to = PhysicalPosition::new(from.x + (right * scale).round() as i32, from.y + (down * scale).round() as i32);
    // As it goes, the window waits for each webview to have its new size, with its own new place on the screen already: the page
    // goes right before it, in one call that waits for nothing.
    #[cfg(windows)]
    page.with_webview(move |webview| crate::pointer::border::puts(&webview, to))?;
    let gone = window_goes();
    page.set_position(if gone.is_ok() { to } else { from })?;
    gone
}

/// Where the clip goes before Linea's screen has had a place for it: the whole window it is seen in, at its last size or
/// at the first, since the screen alone knows how much of it is the clip's.
fn first_place(window: Option<[u32; 2]>) -> Rect {
    let [width, height] = window.unwrap_or(CLIP_WINDOW);
    Rect { x: 0.0, y: 0.0, width: width.max(CLIP_WINDOW[0]).into(), height: height.max(CLIP_WINDOW[1]).into() }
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
        assert_eq!(value_of(r#""{\"ready\":true}""#, 64), Some(serde_json::json!({ "ready": true })));
        assert_eq!(value_of(r#""null""#, 64), Some(Value::Null));
        for odd in ["", "null", "{}", r#""{""#] {
            assert_eq!(value_of(odd, 64), None, "{odd}");
        }
    }

    #[test]
    fn an_answer_too_long_is_none() {
        let long = format!("{:?}", format!("{:?}", "a".repeat(100)));
        assert_eq!(value_of(&long, long.len()), Some(Value::from("a".repeat(100))));
        assert_eq!(value_of(&long, long.len() - 1), None);
    }

    #[test]
    fn each_page_has_a_label_of_its_own_and_every_capability_is_of_lineas_page_alone() {
        assert_eq!(number_of(&format!("{LABEL}12")), Some(12));
        for other in ["main", "youtube-music", "youtube-music-", "youtube-music-x"] {
            assert_eq!(number_of(other), None, "{other}");
        }
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |file: std::path::PathBuf| std::fs::read_to_string(file).unwrap();
        let given: Vec<_> = std::fs::read_dir(here.join("capabilities")).unwrap().map(|file| file.unwrap().path()).collect();
        assert!(!given.is_empty());
        for file in given {
            let capability: Value = serde_json::from_str(&read(file.clone())).unwrap_or_else(|error| panic!("{file:?} is one capability, in JSON: {error}"));
            assert_eq!((&capability["webviews"], &capability["windows"], &capability["remote"]), (&serde_json::json!(["main"]), &Value::Null, &Value::Null), "{file:?}");
        }
        // Nor does the app's configuration, which may bring its own.
        for file in ["tauri.conf.json", "tauri.windows.conf.json"] {
            let config: Value = serde_json::from_str(&read(here.join(file))).unwrap();
            assert_eq!(config["app"]["security"]["capabilities"], Value::Null, "{file}");
        }
    }

    #[test]
    fn a_page_with_no_script_of_ours_says_null_at_once() {
        assert_eq!(of_the_page("answers(3)"), "(window.__linea ? window.__linea.answers(3) : null)");
    }

    #[test]
    fn the_mark_of_the_pages_session_is_the_one_the_readers_know() {
        let written: String = linea_media::own::OWN_MARK.chars().map(|c| format!("\\u{:04x}", u32::from(c))).collect();
        assert!(SCRIPT.contains(&format!("const OWN_MARK = \"{written}\";")), "{written}");
    }

    #[test]
    fn before_its_first_place_the_clip_has_the_whole_window_it_is_seen_in() {
        let size = |window| {
            let Rect { width, height, .. } = first_place(window);
            [width, height]
        };
        assert_eq!(size(None), [960.0, 530.0]);
        assert_eq!(size(Some([1700, 973])), [1700.0, 973.0]);
        assert_eq!(size(Some([480, 800])), [960.0, 800.0], "the window opens wider than that one");
        assert!(include_str!("../../../src/player/layout.ts").contains(&format!("export const PLAYER_DEFAULT_SIZE = {{ width: {}, height: {} }}", CLIP_WINDOW[0], CLIP_WINDOW[1])));
    }

    #[test]
    fn the_corners_are_the_ones_of_the_place_linea_keeps_for_the_video() {
        assert!(include_str!("../../../src/player/layout.ts").contains(&format!("export const VIDEO_RADIUS = {RADIUS};")));
    }
}
