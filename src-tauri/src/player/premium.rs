//! YouTube Premium in Linea's player (docs/plans/2026-12-17-youtube-premium-login.md). YouTube's
//! embed knows a signed-in account (Premium: no ads) by YouTube's own cookies, and the player's frame
//! is a third party in the `main` window (`tauri://localhost` → `http://localhost:<port>` → YouTube).
//! This module owns:
//! - the lever, one per system, chosen at compile time ([`allow_youtube_cookies`]): the webview
//!   lets YouTube's frame read and write its cookies, always (signed in or not), applied before the
//!   player's frame can exist and read back;
//! - the sign-in window (the tray's "Sign in to YouTube…", [`open_sign_in`]), on the `main` window's
//!   data store, which the app only watches by what the window reports of its own loads;
//! - signing out ([`sign_out`]): the player's frame down, then the data of Google's and YouTube's
//!   sites removed from that store, then the frame back.
//!
//! The app never reads a field, a page, a password or a cookie's value of the sign-in, never copies
//! or injects a cookie, and never changes the user agent: the session lives only in the webview's store.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::account::{self, SignInEnds, SignInWatch};
use crate::app_state::AppContext;

/// The sign-in window's label. No capability names it: every `invoke` from it is denied.
pub const SIGN_IN_LABEL: &str = "youtube-signin";

/// How long signing out waits for the page to take the player's frame down before removing the data
/// anyway (a page that never answers: the old frame may then write a cookie back, and the `warn` says
/// so). The page answers within a state tick (250 ms).
const UNFRAME_LIMIT: Duration = Duration::from_secs(5);
/// How long signing out waits for the webview to remove the data.
const REMOVE_LIMIT: Duration = Duration::from_secs(30);
/// How long the sign-in window has, once told to go to the sign-in, to start going there: its
/// `on_navigation` sees the sign-in's origin before any network, on every system. Tauri's `navigate`
/// answers `Ok` even when the webview refuses the URL (the runtime only logs the error), so a window
/// that never starts would stay blank: past this it closes, with a `warn`, and nothing tries again.
const START_LIMIT: Duration = Duration::from_secs(10);

#[cfg(target_os = "macos")]
const LEVER_NAME: &str = "itp-off";
#[cfg(target_os = "linux")]
const LEVER_NAME: &str = "accept-always";
#[cfg(windows)]
const LEVER_NAME: &str = "tracking-basic";

/// The lever's reading: a `warn` when it does not hold (every build), and in a control build the
/// reading `premium state` answers ([`control::lever`]).
fn record(applied: bool, detail: Option<String>) {
    if !applied {
        tracing::warn!(lever = LEVER_NAME, detail = detail.as_deref().unwrap_or(""), "YouTube's frame cannot keep its cookies: a Premium account sees ads in the player");
    }
    #[cfg(feature = "control")]
    control::record_lever(LEVER_NAME, applied, detail);
}

/// Builds `main` (`build`) with the lever on its store: on macOS before it exists (the store is the
/// process's default one, which wry gives every webview without `incognito` nor
/// `data_store_identifier`), on Linux and Windows on its webview right after. Never fails the app: a
/// lever that does not hold is a `warn` (and, in a control build, a reading of `applied: false`).
///
/// On Linux and Windows the lever comes after `main` exists, so it rests on a premise: nothing loads
/// YouTube before it. `main` loads only the app's page; YouTube's frame exists only once the YouTube
/// mode opens, and nothing opens it at startup (`app_state`'s test
/// `the_startup_never_opens_the_youtube_mode`). Where the lever is applied (on the webview's thread,
/// before any later event), the mode is checked closed: open, the lever reads as not applied.
pub fn allow_youtube_cookies(app: &AppHandle, build: impl FnOnce() -> tauri::Result<WebviewWindow>) -> tauri::Result<WebviewWindow> {
    #[cfg(target_os = "macos")]
    mac::turn_off_itp();
    let main = build()?;
    #[cfg(target_os = "linux")]
    linux::accept_always(app, &main);
    #[cfg(windows)]
    windows::basic_tracking(app, &main);
    #[cfg(target_os = "macos")]
    let _ = app;
    Ok(main)
}

/// The premise of a lever applied after `main` exists: the YouTube mode is still closed, so no
/// YouTube frame loaded before it. `None` when it holds.
#[cfg(any(target_os = "linux", windows))]
fn youtube_loaded_before(app: &AppHandle) -> Option<String> {
    let shown = app.try_state::<AppContext>().is_some_and(|context| context.player.state().shown);
    debug_assert!(!shown, "the YouTube mode opened before the lever");
    shown.then(|| "the YouTube mode opened before the lever: its frame may have loaded without it".to_string())
}

/// The ends the tray's sign-in uses: YouTube's (a control build's test points them at its fakes).
fn sign_in_ends() -> SignInEnds {
    #[cfg(feature = "control")]
    if let Some(ends) = control::fake_ends() {
        return ends;
    }
    SignInEnds::youtube()
}

/// Sites whose data signing out removes besides Google's and YouTube's: none.
#[cfg(not(feature = "control"))]
fn extra_sites() -> Vec<Url> {
    Vec::new()
}

/// A control build's test adds its fakes.
#[cfg(feature = "control")]
fn extra_sites() -> Vec<Url> {
    control::fake_sites()
}

/// A sign-in window is being built, from before `build()` until its construction hands it over on the
/// main thread ([`hand_over`]): meanwhile a second call does nothing (it comes up by itself), and a
/// sign-out leaves it to its construction ([`sign_out_closes`]).
static OPENING: AtomicBool = AtomicBool::new(false);
/// A sign-out is running: a second one meanwhile does nothing, and no sign-in window opens.
static SIGNING_OUT: AtomicBool = AtomicBool::new(false);
/// Which sign-in window is the current one ([`Generation`]).
static SIGN_IN: Generation = Generation::new();

/// Which sign-in window is the current one: each window that opens takes the next generation, and so
/// does each sign-out. A window acts only while its generation is the current one: one built while a
/// sign-out ran destroys itself before it opens the sign-in, and a window that ends its sign-in after a
/// sign-out (or after the person closed it and opened another) ends nothing.
struct Generation(AtomicU64);

impl Generation {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// A new window, or a sign-out: every generation before it is no longer current.
    fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn is_current(&self, generation: u64) -> bool {
        self.0.load(Ordering::SeqCst) == generation
    }
}

/// Lowers its flag when dropped: when the work ends, panics, or never runs (a thread that does not
/// start, a closure `run_on_main_thread` or `with_webview` could not send: both drop what they were
/// given).
struct Lower(&'static AtomicBool);

impl Drop for Lower {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The construction hands the sign-in window of `generation` over, on the main thread, once `build()`
/// returned: `OPENING` goes down (`opening`), so from here a sign-out closes the window itself. Whether
/// the window goes on to the sign-in; `false`: a sign-out ran while it was built, and it destroys
/// itself.
fn hand_over(generations: &Generation, generation: u64, opening: Lower) -> bool {
    drop(opening);
    generations.is_current(generation)
}

/// On the main thread, a sign-out: whether it closes the sign-in window that is there. Never one still
/// being built (`opening`): Tauri's `build()` still uses it (one destroyed meanwhile makes `build()`
/// panic: it reads the window's webview back from the registry the `Destroyed` event empties), and its
/// construction destroys it once `build()` returned, as it sees the sign-out's generation
/// ([`hand_over`]). Both run on the main thread, so one always sees the other.
fn sign_out_closes(opening: &AtomicBool) -> bool {
    !opening.load(Ordering::SeqCst)
}

/// Whether the sign-in window started going to the sign-in within `limit`, counted from when its
/// webview was asked to go (`asked`), or is gone: `false` only when the limit passed with the window
/// silent. The limit starts at the asking, not before: `with_webview` only queues the asking on the
/// main thread, and a main thread busy past the limit would run the asking and the closing in the same
/// turn, closing a window the webview was about to take. A window whose asking never ran (it closed, or
/// its closure returned early) dropped `asked`: gone. Its `on_navigation` tells `started`, and its
/// handler went with it when it closed: gone too.
fn went_or_gone(asked: &mpsc::Receiver<()>, started: &mpsc::Receiver<()>, limit: Duration) -> bool {
    if asked.recv().is_err() {
        return true;
    }
    !matches!(started.recv_timeout(limit), Err(mpsc::RecvTimeoutError::Timeout))
}

/// On the main thread, past [`START_LIMIT`]: whether the sign-in window closes. Only the current one
/// (a later window, or a sign-out, made it old: not its to close), and only if it never went to the
/// sign-in.
fn stalled(current: bool, started: bool) -> bool {
    current && !started
}

/// The tray's "Sign in to YouTube…": a window on `main`'s store, at YouTube's sign-in. A second call
/// while it is being built does nothing (nothing shows or focuses it before it listens to its loads:
/// it comes up by itself then); while it is open, it brings it to the front; during a sign-out, nothing
/// opens. When it ends ([`SignInWatch`]), the window goes, the mark is written, the tray offers signing
/// out and an open player frames again with the new cookies.
///
/// Called on the main thread (the tray's menu event, and the control build's `tray` route dispatches
/// it there the same way). The window is built on a thread of its own: building a webview from an
/// event handler deadlocks WebView2 (`tauri::WebviewWindowBuilder`: "On Windows, this function
/// deadlocks when used in a synchronous command and event handlers"). One path on every system.
pub fn open_sign_in(app: &AppHandle) {
    // Lowered on this thread too ([`hand_over`]): a window there and not being built was handed over.
    if OPENING.load(Ordering::SeqCst) {
        return;
    }
    if let Some(window) = app.get_webview_window(SIGN_IN_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    if SIGNING_OUT.load(Ordering::SeqCst) {
        tracing::warn!("signing out of YouTube: the sign-in window does not open meanwhile");
        return;
    }
    if OPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    let opening = Lower(&OPENING);
    let generation = SIGN_IN.next();
    let (app, ends) = (app.clone(), sign_in_ends());
    let spawned = std::thread::Builder::new().name("youtube-sign-in".into()).spawn(move || {
        if let Err(error) = build_sign_in(&app, ends, generation, opening) {
            tracing::warn!(%error, "the YouTube sign-in window did not open");
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "the YouTube sign-in window did not open");
    }
}

/// Whether the sign-in window may go to `url`, in any of its frames: a web page over `https`, or an
/// empty frame (`about:blank`, `about:srcdoc`: pages make them, and they load nothing); in a control
/// build also `http` on the loopback (`127.0.0.1`, `localhost`), where its test's fakes are. Never the
/// app's own pages (`tauri:`, `http://tauri.localhost`, `ipc:`, `asset:`, and with Tauri's
/// `useHttpsScheme` `https://tauri.localhost`, `https://ipc.localhost`: no `https` page on `localhost`
/// or under it), `file:`, `data:`, `blob:` or anything else.
pub fn sign_in_may_open(url: &Url) -> bool {
    match url.scheme() {
        "https" => url.host_str().is_some_and(|host| {
            let host = host.trim_end_matches('.').to_ascii_lowercase();
            host != "localhost" && !host.ends_with(".localhost")
        }),
        "http" => cfg!(feature = "control") && matches!(url.host_str(), Some("127.0.0.1" | "localhost")),
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        _ => false,
    }
}

/// The sign-in window, off the main thread. It is built hidden, on `about:blank`; then, in one turn of
/// the main thread (`with_webview`), its construction hands it over ([`hand_over`]), it listens to the
/// end of its loads, only then goes to the sign-in, and only then shows. So no load of the sign-in ends
/// before the window listens, however fast it is (a session Google answers with redirects only, a
/// cached page), and nothing can show, focus or close it while `build()` runs (a second sign-in does
/// nothing, a sign-out leaves it to its construction: [`sign_out_closes`]). In that same turn, a window
/// whose generation is no longer current (a sign-out ran while it was built) destroys itself instead.
/// Then the construction waits up to [`START_LIMIT`], from the moment the webview was asked to go, for
/// the window to start going to the sign-in, and closes it if it never does ([`went_or_gone`]).
///
/// It feeds its [`SignInWatch`] from its navigations (`on_navigation`, which also refuses every URL
/// [`sign_in_may_open`] refuses) and from the end of each top-level load with whether it loaded, per
/// webview:
/// - macOS: wry's `on_page_load` `Finished` is `didFinishNavigation`, a load that loaded (a failed
///   one is `didFailNavigation`, which wry does not report);
/// - Linux: `Finished` follows `load-failed` for a failed load: the window watches each load's start
///   and `load-failed` ([`account::LoadOutcome`]);
/// - Windows: `Finished` is `NavigationCompleted` whatever the outcome: the window reads that event's
///   `IsSuccess` itself instead.
fn build_sign_in(app: &AppHandle, ends: SignInEnds, generation: u64, opening: Lower) -> tauri::Result<()> {
    let labels = crate::window::tray_labels(sys_locale::get_locale().as_deref());
    let watch = Arc::new(Mutex::new(SignInWatch::new(ends.clone())));
    // Set once the window listens to its loads, right before it goes to the sign-in: what
    // `premium state` reports at its first navigation to the sign-in's origin.
    #[cfg(feature = "control")]
    let listening = Arc::new(AtomicBool::new(false));
    #[cfg(feature = "control")]
    control::sign_in_opened();
    // Told by the window's navigations to the sign-in's origin ([`START_LIMIT`]).
    let (started, start_seen) = mpsc::channel::<()>();
    let (navigations, start_origin) = (watch.clone(), ends.start.origin());
    #[cfg(feature = "control")]
    let listened = listening.clone();
    let blank = Url::parse("about:blank").expect("a valid URL");
    let builder = WebviewWindowBuilder::new(app, SIGN_IN_LABEL, WebviewUrl::External(blank))
        .title(labels.sign_in.trim_end_matches('…'))
        .inner_size(480.0, 680.0)
        .center()
        .resizable(true)
        // Shown once it listens to its loads and goes to the sign-in, never while `build()` runs: a
        // person cannot close it, nor see it blank, before then.
        .visible(false)
        // `main` floats over every window: the sign-in would open behind it.
        .always_on_top(true)
        // Google's sign-in needs no other window; a link that asks for one opens nothing.
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_navigation(move |url| {
            if !sign_in_may_open(url) {
                tracing::warn!(scheme = url.scheme(), "the YouTube sign-in window went to a URL it may not open: refused");
                return false;
            }
            if url.origin() == start_origin {
                #[cfg(feature = "control")]
                control::sign_in_reached_start(listened.load(Ordering::SeqCst));
                let _ = started.send(());
            }
            navigations.lock().unwrap_or_else(|e| e.into_inner()).navigation(url);
            true
        });
    #[cfg(target_os = "linux")]
    let loads = Arc::new(Mutex::new(account::LoadOutcome::default()));
    #[cfg(not(windows))]
    let builder = {
        let watch = watch.clone();
        #[cfg(target_os = "linux")]
        let loads = loads.clone();
        builder.on_page_load(move |window, payload| {
            if payload.event() != tauri::webview::PageLoadEvent::Finished {
                return;
            }
            #[cfg(target_os = "linux")]
            let ok = loads.lock().unwrap_or_else(|e| e.into_inner()).finished();
            #[cfg(target_os = "macos")]
            let ok = true;
            #[cfg(feature = "control")]
            control::sign_in_load(format!("finished {} ok={ok}", control::page(payload.url())));
            loaded(window.app_handle(), &watch, generation, payload.url(), ok);
        })
    };
    // A failed `build()` drops `opening`: `OPENING` goes down with no window left.
    let window = builder.build()?;
    // The control build's test may hold the construction here, the window built and not handed over,
    // to run a sign-out meanwhile.
    #[cfg(feature = "control")]
    control::hold_built();
    let (this, start) = (window.clone(), ends.start);
    // Told once the webview was asked to go (or, in the control build's test, would have been): where
    // [`START_LIMIT`] starts. Dropped unsent when the closure returns early or never runs.
    let (asked, asked_seen) = mpsc::channel::<()>();
    #[cfg(windows)]
    let (handle, completions) = (app.clone(), watch.clone());
    let sent = window.with_webview(move |webview| {
        if !hand_over(&SIGN_IN, generation, opening) {
            // Signed out while it was built: it never goes to the sign-in, and nobody saw it.
            #[cfg(feature = "control")]
            control::sign_in_closed("signed-out-while-built");
            let _ = this.destroy();
            return;
        }
        #[cfg(target_os = "linux")]
        let watching: Result<(), String> = {
            linux::watch_loads(&webview, loads);
            Ok(())
        };
        #[cfg(windows)]
        let watching = windows::watch_loads(&webview, handle, completions, generation);
        // macOS reports only the loads that loaded: nothing to watch beside `on_page_load`.
        #[cfg(target_os = "macos")]
        let watching: Result<(), String> = {
            let _ = webview;
            Ok(())
        };
        if let Err(error) = watching {
            tracing::warn!(%error, "the sign-in window cannot see its loads end: closed");
            #[cfg(feature = "control")]
            control::sign_in_closed("no-listeners");
            let _ = this.destroy();
            return;
        }
        #[cfg(feature = "control")]
        listening.store(true, Ordering::SeqCst);
        // The control build's test may leave the window where it is, as a webview that refuses the
        // sign-in's URL does.
        #[cfg(feature = "control")]
        let go = !control::skip_navigate();
        #[cfg(not(feature = "control"))]
        let go = true;
        // On the main thread: Tauri asks the webview at once, after the listeners. It answers `Ok` even
        // when the webview refuses (only a message that cannot be sent fails here): whether the window
        // went is what its `on_navigation` tells, below.
        if go {
            if let Err(error) = this.navigate(start) {
                tracing::warn!(%error, "the sign-in window did not go to the sign-in: closed");
                let _ = this.destroy();
                return;
            }
        }
        let _ = asked.send(());
        let _ = this.show();
        let _ = this.set_focus();
    });
    if let Err(error) = sent {
        // The event loop is gone: nothing runs on the main thread any more, and `opening` went down with
        // the closure.
        let _ = window.destroy();
        return Err(error);
    }
    if went_or_gone(&asked_seen, &start_seen, START_LIMIT) {
        return Ok(());
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !stalled(SIGN_IN.is_current(generation), watch.lock().unwrap_or_else(|e| e.into_inner()).started()) {
            return;
        }
        let Some(window) = handle.get_webview_window(SIGN_IN_LABEL) else { return };
        tracing::warn!(limit_s = START_LIMIT.as_secs(), "the sign-in window never started going to the sign-in (the webview did not take the URL): closed");
        #[cfg(feature = "control")]
        control::sign_in_closed("no-start");
        let _ = window.destroy();
    });
    Ok(())
}

/// A top-level load of the sign-in window of `generation` ended: when it ends the sign-in (once), the
/// window goes and the app takes the sign-in, only if that window is still the current one and still
/// there (signed out, closed, or closed and opened again meanwhile: nothing).
fn loaded(app: &AppHandle, watch: &Mutex<SignInWatch>, generation: u64, url: &Url, ok: bool) {
    if !watch.lock().unwrap_or_else(|e| e.into_inner()).loaded(url, ok) {
        return;
    }
    // The webview's callbacks run on the main thread, where `run_on_main_thread` runs this at once,
    // still inside the callback; `destroy()` is what Tauri always queues, so the window goes on a later
    // turn of the loop, after the callback returned.
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !SIGN_IN.is_current(generation) {
            return;
        }
        let Some(window) = handle.get_webview_window(SIGN_IN_LABEL) else { return };
        #[cfg(feature = "control")]
        control::sign_in_closed("signed-in");
        let _ = window.destroy();
        signed_in(&handle);
    });
}

/// The sign-in is over: the mark, the tray, and the player framed again.
fn signed_in(app: &AppHandle) {
    tracing::info!("signed in to YouTube");
    if let Err(error) = account::mark(&account::mark_path()) {
        tracing::warn!(%error, "the YouTube sign-in mark not written");
    }
    crate::window::refresh_tray(app);
    if let Some(context) = app.try_state::<AppContext>() {
        context.player.reframe();
    }
}

/// The tray's "Sign out of YouTube", on a thread of its own (it waits on the page and on the
/// webview): no sign-in window survives it (one open closes; one being built is left to its
/// construction, which destroys it once `build()` returned: [`sign_out_closes`]); the
/// player's frame goes down ([`linea_core::player::YouTubePlayer::unframe`]) and the page says it is
/// gone, so the old embed cannot write a cookie back; Google's and YouTube's data leave `main`'s
/// store; then the mark goes, the tray offers signing in, and the player frames again. A removal that
/// fails keeps the mark.
pub fn sign_out(app: &AppHandle) {
    if SIGNING_OUT.swap(true, Ordering::SeqCst) {
        return;
    }
    let signing_out = Lower(&SIGNING_OUT);
    // Before looking for the window: one still being built sees it when its construction hands it over
    // on the main thread ([`hand_over`]), and destroys itself; one already handed over is closed below.
    SIGN_IN.next();
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("youtube-sign-out".into()).spawn(move || {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !sign_out_closes(&OPENING) {
                return;
            }
            if let Some(window) = handle.get_webview_window(SIGN_IN_LABEL) {
                #[cfg(feature = "control")]
                control::sign_in_closed("sign-out");
                let _ = window.destroy();
            }
        });
        let frame = take_frame_down(&app);
        let removing = Instant::now();
        let (tx, rx) = mpsc::channel();
        remove_site_data(&app, extra_sites(), move |removed| {
            let _ = tx.send(removed);
        });
        let removed = rx.recv_timeout(REMOVE_LIMIT).unwrap_or_else(|_| Err("the webview did not answer".into()));
        #[cfg(feature = "control")]
        let removed_at = std::time::SystemTime::now();
        let handle = app.clone();
        // The guard goes with the closure: run or dropped unsent, the sign-out is over.
        let ran = app.run_on_main_thread(move || {
            let _signing_out = signing_out;
            match &removed {
                Ok(sites) => {
                    tracing::info!(sites, ?frame, removing_ms = removing.elapsed().as_millis() as u64, "signed out of YouTube");
                    if let Err(error) = account::unmark(&account::mark_path()) {
                        tracing::warn!(%error, "the YouTube sign-in mark not removed");
                    }
                    crate::window::refresh_tray(&handle);
                }
                Err(error) => tracing::warn!(%error, "YouTube's data not removed: still signed in"),
            }
            if let Some(context) = handle.try_state::<AppContext>() {
                context.player.reframe();
            }
            #[cfg(feature = "control")]
            control::record_sign_out(removed, frame, removed_at);
        });
        if let Err(error) = ran {
            tracing::warn!(%error, "the sign-out did not finish on the main thread: the mark and the player stay as they were");
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "the sign-out did not start");
    }
}

/// What became of the player's frame before the data went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDown {
    /// No player: nothing frames YouTube.
    NoFrame,
    /// The page said its DOM has no frame, for the request `unframe` gave or a later one, at this
    /// instant (the mode open or closed).
    Gone(std::time::SystemTime),
    /// The page did not answer within [`UNFRAME_LIMIT`].
    NoAnswer,
}

/// The page's answers to [`take_frame_down`]: the requests whose state it rendered without a frame.
static UNFRAMED: Mutex<Option<mpsc::Sender<u64>>> = Mutex::new(None);

/// The page rendered a state of `request` (`PlayerState::unframes`) that holds the frame down, and its
/// DOM has no YouTube frame (`player_unframed`).
pub fn unframed(request: u64) {
    if let Some(tx) = UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(request);
    }
}

/// The player's frame down before the data goes: the player holds it (`unframe`, which gives a request
/// of its own in the same step, even when nothing else in the state changes), and the page answers once
/// its DOM has no frame, for that request or a later one, whether the mode is open or closed.
fn take_frame_down(app: &AppHandle) -> FrameDown {
    let Some(context) = app.try_state::<AppContext>() else { return FrameDown::NoFrame };
    let (tx, rx) = mpsc::channel();
    // Listening before the player changes: the page's answer cannot come first.
    *UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    // With the mode closed too: the page may still hold the frame of the mode it just left (a hide, a
    // leave) until it renders the closed mode.
    let down = match page_answered(&rx, context.player.unframe(), UNFRAME_LIMIT) {
        Some(at) => FrameDown::Gone(at),
        None => {
            tracing::warn!("the page did not take the player's frame down: YouTube's data goes with the old frame still there");
            FrameDown::NoAnswer
        }
    };
    *UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    down
}

/// The page's answer for `request` or a later one (a later request also holds the frame down: its page
/// has no frame either), within `limit`; when it came. Only that answer ends the wait: a mode that
/// opens or closes meanwhile is answered too, once the page's DOM has no YouTube frame.
fn page_answered(rx: &mpsc::Receiver<u64>, request: u64, limit: Duration) -> Option<std::time::SystemTime> {
    let deadline = Instant::now() + limit;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(answered) if answered >= request => return Some(std::time::SystemTime::now()),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

/// Removes, from `main`'s store, the data of every site [`account::signed_in_data`] names, and of
/// `extra`. `done` gets how many sites were removed, on the main thread.
fn remove_site_data(app: &AppHandle, extra: Vec<Url>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
    let hosts: Vec<String> = extra.iter().filter_map(|url| url.host_str().map(str::to_string)).collect();
    #[cfg(target_os = "macos")]
    mac::remove_site_data(app, hosts, done);
    #[cfg(target_os = "linux")]
    linux::remove_site_data(app, hosts, done);
    #[cfg(windows)]
    windows::remove_site_data(app, hosts, done);
}

/// What only a control build has: the lever's reading for `premium state`, the test's fakes for the
/// tray's sign-in and sign-out, and the last sign-out's outcome.
#[cfg(feature = "control")]
pub mod control {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use serde::Serialize;
    use tauri::Url;

    use super::{FrameDown, SignInEnds};

    /// What the lever is on this system, and what reading it back said.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LeverReading {
        /// `itp-off` (macOS), `accept-always` (Linux) or `tracking-basic` (Windows).
        pub lever: &'static str,
        /// Read back as set; `None` until read (Linux reads asynchronously).
        pub applied: Option<bool>,
        /// Why it is not applied, when it is not.
        pub detail: Option<String>,
    }

    /// The last sign-out (`premium state`'s `signOut`), and how many ran.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SignOutReading {
        pub count: u64,
        pub removed_sites: Option<usize>,
        pub error: Option<String>,
        /// `no-frame`, `gone` or `no-answer` ([`FrameDown`]).
        pub frame: &'static str,
        /// When the page said the frame is gone (ms since the Unix epoch).
        pub frame_gone_at_ms: Option<u64>,
        /// When the webview answered that the data is gone.
        pub removed_at_ms: u64,
    }

    /// The last sign-in window (`premium state`'s `signIn`): in what order it listened and went to the
    /// sign-in, and its loads.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SignInReading {
        /// At its first navigation to the sign-in's origin, whether it already listened to the end of
        /// its loads; `None` before that navigation.
        pub listened_before_start: Option<bool>,
        /// The ends of its loads, and on Linux their starts and failures, as the webview reported them,
        /// in order (origin and path only).
        pub loads: Vec<String>,
        /// What closed it: `signed-in`, `sign-out` (an open window), `signed-out-while-built` (its
        /// construction, seeing a sign-out's generation), `no-listeners`, `no-start` (it never started
        /// going to the sign-in within `START_LIMIT`); `None` while it is there.
        pub closed: Option<&'static str>,
    }

    struct Fakes {
        ends: Option<SignInEnds>,
        sites: Vec<Url>,
    }

    static LEVER: Mutex<Option<LeverReading>> = Mutex::new(None);
    /// The test holds the sign-in window's construction right after `build()` returned.
    static HOLD_BUILT: AtomicBool = AtomicBool::new(false);
    /// The test leaves the sign-in window on `about:blank`, as a webview that refuses the URL does.
    static SKIP_NAVIGATE: AtomicBool = AtomicBool::new(false);
    static FAKES: Mutex<Fakes> = Mutex::new(Fakes { ends: None, sites: Vec::new() });
    static SIGN_OUT: Mutex<Option<SignOutReading>> = Mutex::new(None);
    static SIGN_IN_WINDOW: Mutex<Option<SignInReading>> = Mutex::new(None);

    /// A URL as the readings keep it: its origin and path, never its query.
    pub(super) fn page(url: &Url) -> String {
        format!("{}{}", url.origin().ascii_serialization(), url.path())
    }

    /// A sign-in window is being built: its reading starts over.
    pub(super) fn sign_in_opened() {
        *SIGN_IN_WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(SignInReading::default());
    }

    /// The window navigates to the sign-in's origin; `listening`: it listened to its loads already.
    pub(super) fn sign_in_reached_start(listening: bool) {
        if let Some(reading) = SIGN_IN_WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            reading.listened_before_start.get_or_insert(listening);
        }
    }

    pub(super) fn sign_in_load(event: String) {
        if let Some(reading) = SIGN_IN_WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            reading.loads.push(event);
        }
    }

    /// What closed the sign-in window.
    pub(super) fn sign_in_closed(by: &'static str) {
        if let Some(reading) = SIGN_IN_WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            reading.closed = Some(by);
        }
    }

    /// The test's faults for the next sign-in windows: `hold_built` holds the construction right after
    /// `build()` returned, until it is set `false` again; `skip_navigate` leaves the window on
    /// `about:blank`.
    pub fn set_sign_in_test(hold_built: bool, skip_navigate: bool) {
        HOLD_BUILT.store(hold_built, Ordering::SeqCst);
        SKIP_NAVIGATE.store(skip_navigate, Ordering::SeqCst);
    }

    /// On the construction's thread: waits while the test holds it.
    pub(super) fn hold_built() {
        while HOLD_BUILT.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(super) fn skip_navigate() -> bool {
        SKIP_NAVIGATE.load(Ordering::SeqCst)
    }

    /// A sign-in window is being built (`OPENING`).
    pub fn sign_in_opening() -> bool {
        super::OPENING.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The last sign-in window, if one was built.
    pub fn sign_in() -> Option<SignInReading> {
        SIGN_IN_WINDOW.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(super) fn record_lever(lever: &'static str, applied: bool, detail: Option<String>) {
        *LEVER.lock().unwrap_or_else(|e| e.into_inner()) = Some(LeverReading { lever, applied: Some(applied), detail });
    }

    /// The lever as last read back.
    pub fn lever() -> LeverReading {
        LEVER.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(LeverReading { lever: super::LEVER_NAME, applied: None, detail: None })
    }

    /// The tray's sign-in goes to `ends` and its sign-out also removes `sites` (the test's fakes).
    pub fn set_fakes(ends: SignInEnds, sites: Vec<Url>) {
        *FAKES.lock().unwrap_or_else(|e| e.into_inner()) = Fakes { ends: Some(ends), sites };
    }

    pub(super) fn fake_ends() -> Option<SignInEnds> {
        FAKES.lock().unwrap_or_else(|e| e.into_inner()).ends.clone()
    }

    pub(super) fn fake_sites() -> Vec<Url> {
        FAKES.lock().unwrap_or_else(|e| e.into_inner()).sites.clone()
    }

    fn epoch_ms(at: std::time::SystemTime) -> u64 {
        at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }

    pub(super) fn record_sign_out(removed: Result<usize, String>, frame: FrameDown, removed_at: std::time::SystemTime) {
        let mut last = SIGN_OUT.lock().unwrap_or_else(|e| e.into_inner());
        let count = last.as_ref().map_or(0, |reading| reading.count) + 1;
        let (frame, frame_gone_at_ms) = match frame {
            FrameDown::NoFrame => ("no-frame", None),
            FrameDown::Gone(at) => ("gone", Some(epoch_ms(at))),
            FrameDown::NoAnswer => ("no-answer", None),
        };
        let (removed_sites, error) = match removed {
            Ok(sites) => (Some(sites), None),
            Err(error) => (None, Some(error)),
        };
        *last = Some(SignOutReading { count, removed_sites, error, frame, frame_gone_at_ms, removed_at_ms: epoch_ms(removed_at) });
    }

    /// The last sign-out, if one ran.
    pub fn sign_out() -> Option<SignOutReading> {
        SIGN_OUT.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ptr::NonNull;
    use std::sync::Mutex;

    use objc2::rc::Retained;
    use objc2::runtime::NSObjectProtocol;
    use objc2::{msg_send, sel, MainThreadMarker};
    use objc2_foundation::NSArray;
    use objc2_web_kit::{WKWebsiteDataRecord, WKWebsiteDataStore};
    use tauri::AppHandle;

    use super::{account, record};

    /// `-[WKWebsiteDataStore _setResourceLoadStatisticsEnabled:NO]` on the default store (a private
    /// API, the owner's decision 3 of 2026-12-17): WebKit's tracking prevention (ITP) blocks every
    /// third-party cookie in a WKWebView, YouTube's frame's included. Read back with
    /// `_resourceLoadStatisticsEnabled`. A macOS without the selector: `warn`, and the player shows ads
    /// to a Premium account.
    pub fn turn_off_itp() {
        let Some(mtm) = MainThreadMarker::new() else {
            return record(false, Some("not on the main thread".into()));
        };
        // SAFETY: on the main thread (the marker).
        let store = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };
        let (set, get) = (sel!(_setResourceLoadStatisticsEnabled:), sel!(_resourceLoadStatisticsEnabled));
        if !store.respondsToSelector(set) || !store.respondsToSelector(get) {
            return record(false, Some("WKWebsiteDataStore has no _setResourceLoadStatisticsEnabled: in this macOS".into()));
        }
        // SAFETY: both selectors exist (checked above), take and return a BOOL.
        let enabled: bool = unsafe {
            let _: () = msg_send![&*store, _setResourceLoadStatisticsEnabled: false];
            msg_send![&*store, _resourceLoadStatisticsEnabled]
        };
        record(!enabled, enabled.then(|| "ITP still on after _setResourceLoadStatisticsEnabled:NO".into()));
    }

    /// The default store's records whose `displayName` (a registrable domain) is Google's or YouTube's,
    /// removed with every data type, on the main thread (WebKit's).
    pub fn remove_site_data(app: &AppHandle, extra: Vec<String>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
        let done = Mutex::new(Some(done));
        let finish = move |result: Result<usize, String>| {
            if let Some(done) = done.lock().unwrap_or_else(|e| e.into_inner()).take() {
                done(result);
            }
        };
        let finish = std::sync::Arc::new(finish);
        let on_error = finish.clone();
        let ran = app.run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else { return finish(Err("not on the main thread".into())) };
            // SAFETY: on the main thread (the marker).
            let (store, types) = unsafe { (WKWebsiteDataStore::defaultDataStore(mtm), WKWebsiteDataStore::allWebsiteDataTypes(mtm)) };
            let (removing, removing_types) = (store.clone(), types.clone());
            let fetched = block2::RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
                // SAFETY: WebKit hands the block a valid array for the call's duration.
                let records = unsafe { records.as_ref() };
                let chosen: Vec<Retained<WKWebsiteDataRecord>> =
                    records.iter().filter(|record| account::signed_in_data(&unsafe { record.displayName() }.to_string(), &extra)).collect();
                let count = chosen.len();
                let chosen = NSArray::from_retained_slice(&chosen);
                let finish = finish.clone();
                let removed = block2::RcBlock::new(move || finish(Ok(count)));
                // SAFETY: on the main thread, where WebKit calls the fetch's block.
                unsafe { removing.removeDataOfTypes_forDataRecords_completionHandler(&removing_types, &chosen, &removed) };
            });
            // SAFETY: on the main thread (the marker).
            unsafe { store.fetchDataRecordsOfTypes_completionHandler(&types, &fetched) };
        });
        if let Err(error) = ran {
            on_error(Err(error.to_string()));
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::{Arc, Mutex};

    use gtk::gio::Cancellable;
    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webkit2gtk::{CookieAcceptPolicy, CookieManagerExt, LoadEvent, WebContextExt, WebViewExt, WebsiteData, WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes};

    use super::account::{self, LoadOutcome};
    use super::{record, youtube_loaded_before};

    fn data_manager(webview: &webkit2gtk::WebView) -> Option<WebsiteDataManager> {
        webview.context().and_then(|context| context.website_data_manager())
    }

    /// `ACCEPT_ALWAYS` on the cookie manager of `main`'s context (every window of the app shares it):
    /// WebKitGTK's default, `NO_THIRD_PARTY`, lets YouTube's frame read the cookies it has but refuses
    /// the ones it sets, so the embed's session renewals fail. Read back with `get_accept_policy`.
    pub fn accept_always(app: &AppHandle, main: &WebviewWindow) {
        let app = app.clone();
        let ran = main.with_webview(move |webview| {
            let early = youtube_loaded_before(&app);
            let Some(cookies) = data_manager(&webview.inner()).and_then(|manager| manager.cookie_manager()) else {
                return record(false, Some("the webview has no cookie manager".into()));
            };
            cookies.set_accept_policy(CookieAcceptPolicy::Always);
            cookies.accept_policy(None::<&Cancellable>, move |policy| match policy {
                Ok(CookieAcceptPolicy::Always) => record(early.is_none(), early),
                Ok(other) => record(false, Some(format!("the cookie policy read back is {other:?}"))),
                Err(error) => record(false, Some(error.to_string())),
            });
        });
        if let Err(error) = ran {
            record(false, Some(error.to_string()));
        }
    }

    /// The sign-in window's loads, from WebKitGTK's own signals ([`account::LoadOutcome`]): each
    /// top-level load starts (`load-changed` `STARTED`; wry's `Started` is `COMMITTED`, which a load
    /// that fails before it commits never reaches) and, when it fails, says so (`load-failed`, always
    /// right before its `FINISHED`, which wry reports as `Finished`).
    pub fn watch_loads(webview: &PlatformWebview, loads: Arc<Mutex<LoadOutcome>>) {
        let view = webview.inner();
        let starts = loads.clone();
        view.connect_load_changed(move |_, event| {
            if event == LoadEvent::Started {
                starts.lock().unwrap_or_else(|e| e.into_inner()).started();
                #[cfg(feature = "control")]
                super::control::sign_in_load("started".into());
            }
        });
        view.connect_load_failed(move |_, _, _uri, _error| {
            loads.lock().unwrap_or_else(|e| e.into_inner()).failed();
            #[cfg(feature = "control")]
            super::control::sign_in_load(format!("failed {} {}", tauri::Url::parse(_uri).map(|url| super::control::page(&url)).unwrap_or_default(), _error));
            false // WebKit goes on and shows its error page.
        });
    }

    /// The items of `main`'s data manager whose name (a domain) is Google's or YouTube's, removed with
    /// every data type, on GTK's main loop; none, when there are none.
    pub fn remove_site_data(app: &AppHandle, extra: Vec<String>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
        let Some(main) = app.get_webview_window("main") else { return done(Err("no main window".into())) };
        let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
        let finish = {
            let done = done.clone();
            move |result: Result<usize, String>| {
                if let Some(done) = done.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    done(result);
                }
            }
        };
        let on_error = finish.clone();
        let ran = main.with_webview(move |webview| {
            let Some(manager) = data_manager(&webview.inner()) else { return finish(Err("the webview has no data manager".into())) };
            let removing = manager.clone();
            manager.fetch(WebsiteDataTypes::ALL, None::<&Cancellable>, move |fetched| {
                let items = match fetched {
                    Ok(items) => items,
                    Err(error) => return finish(Err(error.to_string())),
                };
                let chosen: Vec<WebsiteData> = items.into_iter().filter(|item| item.name().is_some_and(|name| account::signed_in_data(&name, &extra))).collect();
                if chosen.is_empty() {
                    // Nothing of theirs: WebKitGTK refuses an empty list (`webkit_website_data_manager_remove`
                    // asserts `websiteData`) and never calls back.
                    return finish(Ok(0));
                }
                let count = chosen.len();
                let refs: Vec<&WebsiteData> = chosen.iter().collect();
                removing.remove(WebsiteDataTypes::ALL, &refs, None::<&Cancellable>, move |removed| finish(removed.map(|()| count).map_err(|error| error.to_string())));
            });
        });
        if let Err(error) = ran {
            on_error(Err(error.to_string()));
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::collections::BTreeSet;
    use std::sync::{Arc, Mutex};

    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Manager, Url, WebviewWindow};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2NavigationCompletedEventArgs, ICoreWebView2Profile2, ICoreWebView2Profile3, ICoreWebView2_13,
        ICoreWebView2_2, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
    };
    use webview2_com::{ClearBrowsingDataCompletedHandler, GetCookiesCompletedHandler, NavigationCompletedEventHandler};
    use windows_core::{Interface, BOOL, PCWSTR, PWSTR};

    use super::{account, record, youtube_loaded_before, SignInWatch};

    /// Tracking prevention at `BASIC` on the profile of `main` (every window of the app shares it):
    /// at WebView2's default, `BALANCED`, YouTube's frame neither sees nor sets its cookies; at `BASIC`
    /// it does both (the measurement in docs/plans/2026-12-17-youtube-premium-login.md). Read back
    /// with `PreferredTrackingPreventionLevel`.
    pub fn basic_tracking(app: &AppHandle, main: &WebviewWindow) {
        let app = app.clone();
        let ran = main.with_webview(move |webview| {
            let early = youtube_loaded_before(&app);
            // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
            let read = unsafe {
                (|| -> windows_core::Result<COREWEBVIEW2_TRACKING_PREVENTION_LEVEL> {
                    let profile: ICoreWebView2Profile3 = webview.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
                    profile.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC)?;
                    let mut read = COREWEBVIEW2_TRACKING_PREVENTION_LEVEL(-1);
                    profile.PreferredTrackingPreventionLevel(&mut read)?;
                    Ok(read)
                })()
            };
            match read {
                Ok(level) if level == COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC => record(early.is_none(), early),
                Ok(level) => record(false, Some(format!("the tracking prevention read back is {}", level.0))),
                Err(error) => record(false, Some(error.to_string())),
            }
        });
        if let Err(error) = ran {
            record(false, Some(error.to_string()));
        }
    }

    /// WebView2 reports the end of every top-level load with `NavigationCompleted`, and wry's
    /// `Finished` does not say whether it loaded: the sign-in window of `generation` reads `IsSuccess`
    /// itself. On the webview's thread (`with_webview`), before the window goes to the sign-in.
    pub fn watch_loads(webview: &PlatformWebview, app: AppHandle, watch: Arc<Mutex<SignInWatch>>, generation: u64) -> Result<(), String> {
        // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this; the
        // handler runs there too.
        let added = unsafe {
            webview.controller().CoreWebView2().and_then(|core| {
                let handler = NavigationCompletedEventHandler::create(Box::new(move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2NavigationCompletedEventArgs>| {
                    let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                    let mut success = BOOL::default();
                    args.IsSuccess(&mut success)?;
                    let mut source = PWSTR::null();
                    sender.Source(&mut source)?;
                    if let Ok(url) = Url::parse(&webview2_com::take_pwstr(source)) {
                        #[cfg(feature = "control")]
                        super::control::sign_in_load(format!("completed {} ok={}", super::control::page(&url), success.as_bool()));
                        super::loaded(&app, &watch, generation, &url, success.as_bool());
                    }
                    Ok(())
                }));
                let mut token = 0i64;
                core.add_NavigationCompleted(&handler, &mut token)
            })
        };
        added.map_err(|error| error.to_string())
    }

    /// Google's and YouTube's data in `main`'s profile. WebView2 removes the other kinds of data by
    /// profile, not by site, so:
    /// - the cookies whose domain is theirs (or `extra`'s), deleted by the profile's cookie manager
    ///   (only each cookie's domain is read, never its value): the session;
    /// - then the profile's DOM storage, every site's (`ClearBrowsingData` with `ALL_DOM_STORAGE`: local
    ///   storage, IndexedDB, cache storage, service workers, file systems, Web SQL). By origin
    ///   (DevTools' `Storage.clearDataForOrigin`) it clears only an origin's first-party storage, and
    ///   YouTube's frame is a third party under the app's page, its storage partitioned under it
    ///   (measured in CI: the echo's local storage and IndexedDB stayed). The app keeps nothing in DOM
    ///   storage (neither its page nor the frame page), so what goes is the frames' own: YouTube's and
    ///   Google's. Other sites' cookies and the HTTP cache stay.
    ///
    /// How many cookie domains were removed.
    pub fn remove_site_data(app: &AppHandle, extra: Vec<String>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
        let Some(main) = app.get_webview_window("main") else { return done(Err("no main window".into())) };
        let done = Arc::new(Mutex::new(Some(done)));
        let finish = move |result: Result<usize, String>| {
            if let Some(done) = done.lock().unwrap_or_else(|e| e.into_inner()).take() {
                done(result);
            }
        };
        let on_error = finish.clone();
        let ran = main.with_webview(move |webview| {
            let answer = finish.clone();
            // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this; the
            // handlers run there too.
            let asked = unsafe {
                (|| -> windows_core::Result<()> {
                    let core = webview.controller().CoreWebView2()?;
                    let profile: ICoreWebView2Profile2 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
                    let manager = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let deleting = manager.clone();
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |result: windows_core::Result<()>, list: Option<ICoreWebView2CookieList>| {
                        match result.and_then(|()| delete_signed_in(&deleting, list, &extra)) {
                            Ok(domains) => clear_storage(&profile, domains.len(), answer),
                            Err(error) => answer(Err(error.to_string())),
                        }
                        Ok(())
                    }));
                    manager.GetCookies(PCWSTR::null(), &handler)
                })()
            };
            if let Err(error) = asked {
                finish(Err(error.to_string()));
            }
        });
        if let Err(error) = ran {
            on_error(Err(error.to_string()));
        }
    }

    /// The profile's DOM storage, every site's; `answer` gets `sites` once it is gone, or the error.
    fn clear_storage(profile: &ICoreWebView2Profile2, sites: usize, answer: impl Fn(Result<usize, String>) + Clone + 'static) {
        let failed = answer.clone();
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result: windows_core::Result<()>| {
            answer(result.map(|()| sites).map_err(|error| format!("DOM storage: {error}")));
            Ok(())
        }));
        // SAFETY: on the webview's thread (the cookie handler's, which runs there).
        let asked = unsafe { profile.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE, &handler) };
        if let Err(error) = asked {
            failed(Err(format!("DOM storage: {error}")));
        }
    }

    /// Deletes the listed cookies of Google's and YouTube's domains (and `extra`'s); the domains.
    fn delete_signed_in(manager: &ICoreWebView2CookieManager, list: Option<ICoreWebView2CookieList>, extra: &[String]) -> windows_core::Result<Vec<String>> {
        let Some(list) = list else { return Ok(Vec::new()) };
        let mut domains = BTreeSet::new();
        // SAFETY: on the webview's thread (the handler's); `Domain` hands over a CoTaskMem string,
        // freed by `take_pwstr`.
        unsafe {
            let mut count = 0u32;
            list.Count(&mut count)?;
            for index in 0..count {
                let cookie = list.GetValueAtIndex(index)?;
                let mut domain = PWSTR::null();
                cookie.Domain(&mut domain)?;
                let domain = webview2_com::take_pwstr(domain);
                if account::signed_in_data(&domain, extra) {
                    manager.DeleteCookie(&cookie)?;
                    domains.insert(domain.trim_start_matches('.').to_ascii_lowercase());
                }
            }
        }
        Ok(domains.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_acts_only_while_its_generation_is_current() {
        let generations = Generation::new();
        let first = generations.next();
        assert!(generations.is_current(first));
        let signed_out = generations.next();
        assert!(!generations.is_current(first), "a sign-out: the window built meanwhile destroys itself");
        let second = generations.next();
        assert!(second > signed_out && generations.is_current(second));
        assert!(!generations.is_current(signed_out));
        let third = generations.next();
        assert!(!generations.is_current(second), "closed and opened again: the old window's end ends nothing");
        assert!(generations.is_current(third));
    }

    /// A sign-out while the window is being built (`build()` not returned, or the construction held
    /// right after it): the sign-out does not close it; the construction, handing it over, sees the
    /// sign-out's generation and destroys it. The other order, and a second sign-in, too. The order is
    /// the main thread's: both decisions run there.
    #[test]
    fn a_window_being_built_is_its_constructions_to_destroy() {
        static OPENING: AtomicBool = AtomicBool::new(false);
        let generations = Generation::new();

        // Signed out while it was built.
        OPENING.store(true, Ordering::SeqCst);
        let built = generations.next();
        generations.next();
        assert!(!sign_out_closes(&OPENING), "being built: the sign-out leaves it");
        assert!(!hand_over(&generations, built, Lower(&OPENING)), "handed over after the sign-out: it destroys itself");
        assert!(!OPENING.load(Ordering::SeqCst));

        // Signed out once it was handed over.
        OPENING.store(true, Ordering::SeqCst);
        let built = generations.next();
        assert!(hand_over(&generations, built, Lower(&OPENING)), "no sign-out: it goes to the sign-in");
        generations.next();
        assert!(sign_out_closes(&OPENING), "handed over: the sign-out closes it");
        assert!(!generations.is_current(built), "and its sign-in ends nothing");
    }

    /// Told to go to the sign-in, the window either starts within the limit, is gone, or stays silent;
    /// only the current window that never went closes.
    #[test]
    fn a_window_that_never_starts_going_to_the_sign_in_closes() {
        let short = Duration::from_millis(50);
        let asked_now = || {
            let (asked, seen) = mpsc::channel();
            asked.send(()).unwrap();
            seen
        };
        let (started, seen) = mpsc::channel();
        started.send(()).unwrap();
        assert!(went_or_gone(&asked_now(), &seen, Duration::from_secs(5)), "it started");
        assert!(!went_or_gone(&asked_now(), &seen, short), "silent: the limit");
        drop(started);
        assert!(went_or_gone(&asked_now(), &seen, Duration::from_secs(5)), "gone with its handler");
        let (asked, never) = mpsc::channel::<()>();
        drop(asked);
        let (_started, silent) = mpsc::channel::<()>();
        assert!(went_or_gone(&never, &silent, short), "its asking never ran: gone, nothing to close");
        assert!(stalled(true, false), "the current window, never started: closed");
        assert!(!stalled(true, true), "it started late, past the wait: left alone");
        assert!(!stalled(false, false), "an old window's limit closes no newer one");
    }

    /// The main thread hands the asking over past the limit, and the webview starts right after: the
    /// limit counts from the asking, so the window is not closed.
    #[test]
    fn a_main_thread_busy_past_the_limit_does_not_eat_the_limit() {
        let limit = Duration::from_millis(50);
        let (asked, asked_seen) = mpsc::channel();
        let (started, start_seen) = mpsc::channel();
        let main = std::thread::spawn(move || {
            std::thread::sleep(limit * 4);
            asked.send(()).unwrap();
            std::thread::sleep(limit / 5);
            started.send(()).unwrap();
        });
        assert!(went_or_gone(&asked_seen, &start_seen, limit), "asked late, started within the limit after it");
        main.join().unwrap();
    }

    #[test]
    fn the_flags_go_down_however_the_work_ends() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        FLAG.store(true, Ordering::SeqCst);
        let guard = Lower(&FLAG);
        let never_run = move || drop(guard);
        drop(never_run);
        assert!(!FLAG.load(Ordering::SeqCst), "a closure dropped unsent (run_on_main_thread failed, no thread)");
        FLAG.store(true, Ordering::SeqCst);
        let guard = Lower(&FLAG);
        let panicked = std::panic::catch_unwind(move || {
            let _guard = guard;
            panic!("the work panics");
        });
        assert!(panicked.is_err());
        assert!(!FLAG.load(Ordering::SeqCst), "a panic");
    }

    #[test]
    fn signing_out_waits_for_the_page_of_its_request_or_a_later_one() {
        let short = Duration::from_millis(50);
        let (tx, rx) = mpsc::channel();
        tx.send(4).unwrap();
        tx.send(6).unwrap();
        assert!(page_answered(&rx, 5, Duration::from_secs(5)).is_some(), "a later request");
        tx.send(5).unwrap();
        assert!(page_answered(&rx, 5, Duration::from_secs(5)).is_some(), "its own request");
        tx.send(4).unwrap();
        assert!(page_answered(&rx, 5, short).is_none(), "the answer to an earlier sign-out is not this one's (the mode closed in both: the same stay)");
        assert!(page_answered(&rx, 5, short).is_none(), "no answer: the limit");
        drop(tx);
        assert!(page_answered(&rx, 5, Duration::from_secs(5)).is_none(), "nobody can answer");
    }

    #[test]
    fn the_sign_in_window_opens_only_web_pages() {
        let url = |s: &str| Url::parse(s).unwrap();
        for open in ["https://accounts.google.com/ServiceLogin", "https://www.youtube.com/", "about:blank", "about:srcdoc"] {
            assert!(sign_in_may_open(&url(open)), "{open}");
        }
        for refused in [
            "tauri://localhost/",
            "http://tauri.localhost/",
            "http://accounts.google.com/",
            "ipc://localhost/x",
            "asset://localhost/x",
            "file:///etc/passwd",
            "data:text/html,x",
            "blob:https://accounts.google.com/1",
            "javascript:alert(1)",
            "about:config",
            "linea://x",
            "https://tauri.localhost/",
            "https://ipc.localhost/x",
            "https://asset.localhost/x",
            "https://localhost/",
            "https://TAURI.LOCALHOST./",
        ] {
            assert!(!sign_in_may_open(&url(refused)), "{refused}");
        }
        for fake in ["http://127.0.0.1:47915/ServiceLogin", "http://localhost:47915/"] {
            assert_eq!(sign_in_may_open(&url(fake)), cfg!(feature = "control"), "plain http only for the control build's fakes: {fake}");
        }
    }
}
