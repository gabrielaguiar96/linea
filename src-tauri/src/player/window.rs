//! The `main` window as the player sees it: it is created here (for its `on_new_window`), shown
//! and hidden through one path each, and watched at 4 Hz for what the OS does to it.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::{AppHandle, Manager, Webview, WebviewWindow, WebviewWindowBuilder, Window};
#[cfg(not(feature = "control"))]
use tauri_plugin_opener::OpenerExt;

use crate::app_state::AppContext;

/// What a link that asks for a new window gets: the system browser, or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outside {
    OpenInBrowser,
    Deny,
}

/// `http` and `https` links (YouTube's logo, "watch on YouTube", an ad) open in the browser;
/// any other scheme (`file:`, `javascript:`, the app's own) is denied.
pub fn outside_action(url: &str) -> Outside {
    match tauri::Url::parse(url) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Outside::OpenInBrowser,
        _ => Outside::Deny,
    }
}

/// Without a gesture, at most one new window reaches the system browser per this many ms. A
/// `window.open` with no gesture reaches `on_new_window` on WebView2 and WKWebView (and WebKitGTK in the
/// control build), as measured (`docs/spikes/sync-gate/results/embed.md`, "Janelas novas sem gesto"):
/// an ad's script could otherwise open tab after tab.
pub const POPUP_GAP_MS: u64 = 5_000;

/// How long after the person's last click or key press in the app a new window is still theirs
/// (macOS and Linux, [`Gestures`]): the click reaches the app, then the page, then the hook, within
/// a few tens of ms. One press is one gesture: the first window after it takes it.
pub const GESTURE_MS: u64 = 1_000;

/// WebView2 requests kept for the hook to match (Windows, [`Gestures`]): a request the hook never
/// takes (a `window.open` to `about:blank`) is dropped by a later match or past this many.
pub const REQUESTS_KEPT: usize = 16;

/// The one rule for when the browser opens, on the monotonic clock: a window from a gesture always
/// opens; one with no gesture opens only when nothing opened in the last [`POPUP_GAP_MS`] (then it
/// counts). Every window that opens starts the gap; a denied one never moves it.
#[derive(Default)]
pub struct PopupGate(Mutex<Option<Instant>>);

impl PopupGate {
    pub fn allow(&self, now: Instant, gesture: bool) -> bool {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !gesture && last.is_some_and(|at| now < at + Duration::from_millis(POPUP_GAP_MS)) {
            return false;
        }
        *last = Some(now);
        true
    }
}

/// Whether a new window comes from the person, by one rule per OS (wry's hook gives no gesture flag):
/// - Windows: WebView2's own `IsUserInitiated` for that very request, read by a second
///   `NewWindowRequested` handler, which runs before wry's hook (wry posts the hook to the message
///   loop). The hook takes the entry for its URL; older entries (requests the hook never took) go
///   with it, and at most [`REQUESTS_KEPT`] are kept;
/// - macOS and Linux: a mouse button or a key pressed in the app within [`GESTURE_MS`] before the
///   request (an AppKit local event monitor; GTK's press events on the webview), taken by the first
///   window after it: one press, one window. A script can open a window, never press a key or a
///   button.
#[derive(Default)]
pub struct Gestures {
    input: Mutex<Option<Instant>>,
    requests: Mutex<VecDeque<(String, bool)>>,
}

impl Gestures {
    /// A mouse button or a key was pressed in the app at `at` (macOS and Linux; Windows only tests it).
    #[cfg_attr(windows, allow(dead_code))]
    pub fn pressed(&self, at: Instant) {
        *self.input.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
    }

    /// A press within [`GESTURE_MS`] before `now`, not taken yet: this window takes it.
    pub fn take_press(&self, now: Instant) -> bool {
        let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = input.is_some_and(|at| now.saturating_duration_since(at) <= Duration::from_millis(GESTURE_MS));
        *input = None;
        fresh
    }

    /// WebView2 asked for a window to `url`, `user_initiated` or not (Windows; the other systems only
    /// test it).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn requested(&self, url: String, user_initiated: bool) {
        let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        requests.push_back((same_url(&url), user_initiated));
        while requests.len() > REQUESTS_KEPT {
            requests.pop_front();
        }
    }

    /// The flag of the oldest request for `url`, which goes with every request before it (Windows).
    /// No request for `url`: no gesture.
    pub fn take_request(&self, url: &str) -> bool {
        let url = same_url(url);
        let mut requests = self.requests.lock().unwrap_or_else(|e| e.into_inner());
        match requests.iter().position(|(asked, _)| *asked == url) {
            Some(index) => requests.drain(..=index).next_back().is_some_and(|(_, user)| user),
            None => false,
        }
    }

    /// The rule of this OS for the window to `url` asked for at `now`.
    pub fn of(&self, url: &str, now: Instant) -> bool {
        if cfg!(windows) {
            self.take_request(url)
        } else {
            self.take_press(now)
        }
    }
}

/// A URL as WebView2 and the hook both name it: parsed (the hook gets a parsed `Url`), else as is.
fn same_url(url: &str) -> String {
    tauri::Url::parse(url).map(String::from).unwrap_or_else(|_| url.to_string())
}

/// A reading of the window, `(visible, minimized)`, as the player is told it. A minimized window
/// reads as visible and minimized whatever `is_visible` says: the Mac reports a minimized window
/// as not visible, and minimized the music goes on where hiding stops it.
fn normalized((visible, minimized): (bool, bool)) -> (bool, bool) {
    (visible || minimized, minimized)
}

/// The reading the player must be told, only when it differs from the last one.
pub fn window_transition(prev: (bool, bool), now: (bool, bool)) -> Option<(bool, bool)> {
    let (prev, now) = (normalized(prev), normalized(now));
    (prev != now).then_some(now)
}

/// The ticker's last reading of the window, which the paths that hide or show the window also
/// write at the moment they do it. Each write bumps a generation, and a reading taken before a
/// write is dropped: a reading of "hidden" from just before a reopen never stops the player. A
/// reading taken after the write always counts, a real minimize right after a reopen included.
pub struct WindowWatch(Mutex<Watched>);

struct Watched {
    generation: u64,
    last: (bool, bool),
}

impl Watched {
    fn write(&mut self, reading: (bool, bool)) {
        self.generation += 1;
        self.last = normalized(reading);
    }
}

impl Default for WindowWatch {
    /// The window opens visible ([`open_main`]); before that nobody watches it.
    fn default() -> Self {
        WindowWatch(Mutex::new(Watched { generation: 0, last: (true, false) }))
    }
}

impl WindowWatch {
    fn lock(&self) -> std::sync::MutexGuard<'_, Watched> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The person has the window on the screen: neither hidden nor minimized.
    pub fn on_screen(&self) -> bool {
        self.lock().last == (true, false)
    }

    /// Taken by the ticker before it reads the window.
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// A path that hides or shows the window writes what it made it.
    pub fn set(&self, reading: (bool, bool)) {
        self.lock().write(reading);
    }

    /// The same, from a path that took a while: not when another one wrote after `generation`, whose word is newer.
    pub fn set_since(&self, generation: u64, reading: (bool, bool)) {
        let mut watched = self.lock();
        if watched.generation == generation {
            watched.write(reading);
        }
    }

    /// The ticker's `reading`, taken after `generation`: the transition to tell the player, if any.
    /// `None` when a path wrote the window since (the reading is older than that write).
    pub fn observe(&self, generation: u64, reading: (bool, bool)) -> Option<(bool, bool)> {
        let mut watched = self.lock();
        if watched.generation != generation {
            return None;
        }
        let transition = window_transition(watched.last, reading)?;
        watched.last = transition;
        Some(transition)
    }
}

/// The window is back on screen: the ticker's reading and the player learn it together.
pub fn note_reopened(context: &AppContext) {
    context.window_watch.set((true, false));
    context.player.set_window(true, false);
    in_view(context);
}

/// The person comes back to `main`, which was perhaps all this time on screen, under others or in another space; or it is
/// on another monitor.
pub fn note_focus(window: &Window, event: &tauri::WindowEvent) {
    let ("main", Some(context)) = (window.label(), window.try_state::<AppContext>()) else { return };
    match event {
        tauri::WindowEvent::Focused(true) => in_view(&context),
        tauri::WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(engine) = &context.engine {
                engine.rescaled();
            }
        }
        _ => {}
    }
}

/// The window is on screen again: the YouTube Music page is there for what it shows.
fn in_view(context: &AppContext) {
    if let Some(engine) = &context.engine {
        engine.seen();
    }
}

/// Hides the window through `hide_window`: the player stops first (and gives the clock back), and
/// the ticker's reading becomes "hidden" only after the window is hidden. A tick in between reads
/// the window still on screen, with the generation it had before: the write drops it. A reopen that came while
/// the window was hiding has the last word (`set_shown`), here too.
pub fn note_hidden(context: &AppContext, hide_window: impl FnOnce()) {
    let generation = context.window_watch.generation();
    context.player.hide();
    hide_window();
    context.window_watch.set_since(generation, (false, false));
}

/// The links of both webviews of `main` (Linea's page and YouTube Music's): one gate and
/// one record of the person's presses for the two.
#[derive(Default)]
pub struct Links {
    gate: PopupGate,
    gestures: Arc<Gestures>,
}

impl Links {
    /// Who the webview asks for a new window: it never gets one ([`Links::open`]).
    pub fn hook(app: &AppHandle) -> impl Fn(tauri::Url, NewWindowFeatures) -> NewWindowResponse<tauri::Wry> + Send + 'static {
        let app = app.clone();
        move |url, _| {
            app.state::<Links>().open(&app, &url);
            NewWindowResponse::Deny
        }
    }

    /// An `http(s)` link opens in the system browser by [`PopupGate`].
    pub fn open(&self, app: &AppHandle, url: &tauri::Url) {
        if outside_action(url.as_str()) != Outside::OpenInBrowser {
            return;
        }
        let now = Instant::now();
        if self.gate.allow(now, self.gestures.of(url.as_str(), now)) {
            open_in_browser(app, url.as_str());
        } else {
            tracing::warn!("a new window with no gesture within {POPUP_GAP_MS} ms of the last one: not opened");
        }
    }

    /// The person's presses on `webview` count. (On macOS one webview's are the whole app's.)
    pub fn watch(&self, webview: &Webview) {
        watch_gestures(webview, self.gestures.clone());
    }
}

/// Creates `main` from its own `tauri.conf.json` entry (`"create": false`), so it keeps all the
/// configuration gave it, plus the `on_new_window` hook: a new window is always denied in the app,
/// and an `http(s)` link opens in the system browser by [`PopupGate`] (a gesture always; without one,
/// at most one per [`POPUP_GAP_MS`]). No `on_navigation`: the page is
/// local and never leaves itself.
pub fn build_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app.config().app.windows.iter().find(|window| window.label == "main").cloned().ok_or(tauri::Error::WindowNotFound)?;
    app.manage(Links::default());
    let builder = WebviewWindowBuilder::from_config(app, &config)?.on_new_window(Links::hook(app));
    #[cfg(all(feature = "control", target_os = "macos"))]
    let builder = crate::control::background::unseen(builder);
    let main = builder.build()?;
    #[cfg(all(feature = "control", target_os = "macos"))]
    crate::control::background::clear_main(&main)?;
    // Before the gestures: a press on the border is the border's, and goes no further.
    crate::pointer::watch(&main);
    #[cfg(target_os = "linux")]
    {
        // Its first size is no change: until another comes, or a webview over it, it is drawn as WebKit draws it.
        crate::ytmusic::native::draw_apart(main.as_ref(), Default::default())?;
        crate::ytmusic::native::draws_in_order(main.as_ref())?;
        crate::outline::watch(&main);
    }
    app.state::<Links>().watch(main.as_ref());
    Ok(main)
}

/// Linux: GTK's button and key presses on the webview are the person's.
#[cfg(target_os = "linux")]
fn watch_gestures(main: &Webview, gestures: Arc<Gestures>) {
    let watched = main.with_webview(move |webview| {
        use gtk::prelude::WidgetExt;
        let view = webview.inner();
        let on_key = gestures.clone();
        view.connect_button_press_event(move |_, _| {
            gestures.pressed(Instant::now());
            gtk::glib::Propagation::Proceed
        });
        view.connect_key_press_event(move |_, _| {
            on_key.pressed(Instant::now());
            gtk::glib::Propagation::Proceed
        });
    });
    if let Err(error) = watched {
        tracing::warn!(%error, "presses not watched: every new window counts as one with no gesture");
    }
}

/// macOS: an AppKit local monitor sees every mouse-down and key-down the app gets, before its views.
#[cfg(target_os = "macos")]
fn watch_gestures(_main: &Webview, gestures: Arc<Gestures>) {
    use objc2_app_kit::{NSEvent, NSEventMask};
    use std::ptr::NonNull;
    let block = block2::RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        gestures.pressed(Instant::now());
        event.as_ptr()
    });
    let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown | NSEventMask::KeyDown;
    // SAFETY: the handler returns the event it was given, a valid pointer. AppKit keeps the monitor
    // for the app's life (it is never removed).
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };
    if monitor.is_none() {
        tracing::warn!("presses not watched: every new window counts as one with no gesture");
    }
}

/// Windows: a second `NewWindowRequested` handler on the webview reads `IsUserInitiated`. It is added
/// after wry's, and wry's posts the hook to the message loop, so this one runs first for each request.
#[cfg(windows)]
fn watch_gestures(main: &Webview, gestures: Arc<Gestures>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2NewWindowRequestedEventArgs;
    let watched = main.with_webview(move |webview| {
        // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
        let added = unsafe {
            webview.controller().CoreWebView2().and_then(|core| {
                let handler = webview2_com::NewWindowRequestedEventHandler::create(Box::new(
                    move |_, args: Option<ICoreWebView2NewWindowRequestedEventArgs>| {
                        let Some(args) = args else { return Ok(()) };
                        let mut user = windows_core::BOOL::default();
                        args.IsUserInitiated(&mut user)?;
                        let mut uri = windows_core::PWSTR::null();
                        args.Uri(&mut uri)?;
                        gestures.requested(webview2_com::take_pwstr(uri), user.as_bool());
                        Ok(())
                    },
                ));
                let mut token = 0i64;
                core.add_NewWindowRequested(&handler, &mut token)
            })
        };
        if let Err(error) = added {
            tracing::warn!(%error, "IsUserInitiated not read: every new window counts as one with no gesture");
        }
    });
    if let Err(error) = watched {
        tracing::warn!(%error, "IsUserInitiated not read: every new window counts as one with no gesture");
    }
}

/// The system browser opens `url`.
#[cfg(not(feature = "control"))]
pub(crate) fn open_in_browser(app: &AppHandle, url: &str) {
    if let Err(error) = app.opener().open_url(url, None::<&str>) {
        tracing::warn!(%error, "link not opened in the browser");
    }
}

/// The control build records the link instead (`GET state`'s `control.openedUrls`): a test never
/// opens the browser.
#[cfg(feature = "control")]
pub(crate) fn open_in_browser(_app: &AppHandle, url: &str) {
    crate::control::server::record_opened(url);
}

/// The control build's test opens a window from the YouTube Music page with no gesture: WebKitGTK blocks that by default,
/// before `on_new_window`, and wry leaves the setting alone. The release keeps WebKitGTK's default (a real click has its
/// gesture); WKWebView and WebView2 already let it reach the hook.
#[cfg(all(feature = "control", target_os = "linux"))]
pub fn allow_popups_without_gesture(page: &Webview) {
    let set = page.with_webview(|webview| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(settings) = WebViewExt::settings(&webview.inner()) {
            settings.set_javascript_can_open_windows_automatically(true);
        }
    });
    if let Err(error) = set {
        tracing::warn!(%error, "popups without a gesture not allowed");
    }
}

/// The app is ending: the player stops and saves where the video was (the owner's decision 5: the
/// queue comes back at that point), on disk before this returns, with all that the person chose and the disk did not
/// have yet. The one exit path: the tray's Quit,
/// `RunEvent::ExitRequested` (`app.exit`), `RunEvent::Exit` (Cmd+Q and the session's end on the Mac,
/// the session's end on Windows) and SIGTERM on Unix (the session's end on Linux). Idempotent.
pub fn save_on_exit(context: &AppContext) {
    context.player.quit();
    context.queue_file.settle();
    context.aux.settle();
    context.bridge.preferences.settle();
    crate::settings::settle();
}

/// [`save_on_exit`], for whatever the app holds.
pub fn before_exit(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        save_on_exit(&context);
    }
}

/// The exit status of a SIGTERM: 128 + 15, as a process ended by the signal reports it.
#[cfg(unix)]
pub const SIGTERM_EXIT: i32 = 128 + 15;

/// SIGTERM (Linux sends it when the session ends; `kill` too) ends the app through its normal exit,
/// `app.exit`: `RunEvent::ExitRequested` and `RunEvent::Exit` run on the main thread, where
/// [`before_exit`] saves, then Tauri cleans up and the process exits with [`SIGTERM_EXIT`] (the code
/// `app.exit` gives the event loop). This task only asks; nothing exits from its thread. Without the
/// handler the periodic save (`PLAYING_SAVE_MS`) is the bound.
#[cfg(unix)]
pub fn save_on_sigterm(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut term = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(term) => term,
            Err(error) => return tracing::warn!(%error, "no SIGTERM handler: a kill saves only what the periodic save saved"),
        };
        if term.recv().await.is_some() {
            tracing::info!("SIGTERM: the app exits through app.exit({SIGTERM_EXIT})");
            app.exit(SIGTERM_EXIT);
        }
    });
}

/// What `main` was last asked to be: shown (as it opens) or hidden.
static SHOWN: AtomicBool = AtomicBool::new(true);

/// `main` before it opens, while it does, and from then on.
const UNOPENED: u8 = 0;
const OPENING: u8 = 1;
const OPEN: u8 = 2;
static STAGE: AtomicU8 = AtomicU8::new(UNOPENED);

/// How long a thread that is not the main one waits for the window to be shown or hidden.
const TAKES_WITHIN: Duration = Duration::from_millis(400);

/// The one way `main` is shown or hidden. Asked from another thread, it only waits its turn on the main one, and a
/// `show` already there passed in front of a `hide`: the window ended hidden with the player told it was open. So
/// each turn applies the last thing asked ([`SHOWN`]), whatever the order they run in, and all of it: a `hide`
/// comes before or after a `show`, its unminimizing and its focus, never among them. On Linux GTK is asked
/// directly, as tao queues it once more; and a caller on another thread waits (within a limit, and only for this)
/// for the X server's word that the window is gone, or a `show` right after would read that word as a minimize.
/// What the Mac does later by itself, [`watch_main`] sees.
///
/// Before `main` opens it only says what it opens as: [`open_main`] applies it, once its first screen is decided.
fn set_shown(window: &Window, shown: bool) {
    SHOWN.store(shown, Ordering::SeqCst);
    if STAGE.load(Ordering::SeqCst) != UNOPENED {
        apply_last_asked(window);
    }
}

fn apply_last_asked(window: &Window) {
    let (done, taken) = std::sync::mpsc::channel();
    let main = window.clone();
    let caller = std::thread::current().id();
    let inline = Arc::new(AtomicBool::new(false));
    let ran_inline = inline.clone();
    let asked = window.run_on_main_thread(move || {
        ran_inline.store(std::thread::current().id() == caller, Ordering::SeqCst);
        apply_shown(&main, SHOWN.load(Ordering::SeqCst), done);
        #[cfg(feature = "control")]
        crate::control::seen::note(&main);
    });
    if asked.is_ok() && !inline.load(Ordering::SeqCst) {
        let _ = taken.recv_timeout(TAKES_WITHIN);
    }
}

/// On the main thread, in one go. Focusing the window also makes the app the active one.
#[cfg(not(target_os = "linux"))]
fn apply_shown(main: &Window, shown: bool, done: std::sync::mpsc::Sender<()>) {
    // WebView2 only knows what it is told: its page went on as seen, and drawing, with its window hidden (measured).
    // Linea's own alone: the YouTube Music page is never told it is out of sight, or it would stop (`ytmusic/mod.rs`).
    #[cfg(windows)]
    let page = main.app_handle().get_webview("main");
    if shown {
        #[cfg(windows)]
        let _ = page.map(|page| page.show());
        let _ = main.show();
        let _ = main.unminimize();
        if !crate::window::out_of_sight() {
            let _ = main.set_focus();
        }
    } else {
        let _ = main.hide();
        #[cfg(windows)]
        let _ = page.map(|page| page.hide());
    }
    let _ = done.send(());
}

#[cfg(target_os = "linux")]
fn apply_shown(main: &Window, shown: bool, done: std::sync::mpsc::Sender<()>) {
    use gtk::prelude::{GtkWindowExt, ObjectExt, ToValue, WidgetExt};
    let Ok(window) = main.gtk_window() else { return };
    if shown {
        window.show_all();
        window.deiconify();
        window.present();
        let _ = done.send(());
    } else if window.is_visible() {
        let gone = std::rc::Rc::new(std::cell::Cell::new(None));
        let (once, watched) = (gone.clone(), window.clone());
        gone.set(Some(window.connect_local("unmap-event", false, move |_| {
            let _ = done.send(());
            if let Some(id) = once.take() {
                watched.disconnect(id);
            }
            // Not handled here: GTK goes on with it.
            Some(false.to_value())
        })));
        window.hide();
    } else {
        let _ = done.send(());
    }
}

/// `main` opens, once in the app's life: with its first screen decided (`opening.rs`), or at that wait's limit. It is
/// shown unless it was asked to hide meanwhile. `false` when it had opened already: a late word never brings back a
/// window the person hid.
pub fn open_main(app: &AppHandle) -> bool {
    let Some(window) = app.get_window("main") else { return false };
    if STAGE.compare_exchange(UNOPENED, OPENING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return false;
    }
    apply_last_asked(&window);
    STAGE.store(OPEN, Ordering::SeqCst);
    true
}

/// `main` has opened, with its first screen.
pub fn is_open() -> bool {
    STAGE.load(Ordering::SeqCst) == OPEN
}

/// Shows, unminimizes and focuses `main`, and tells the ticker and the player the window is back
/// before returning (a reopen from the tray never leaves the player thinking it is hidden).
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        set_shown(&window, true);
    }
    if let Some(context) = app.try_state::<AppContext>() {
        note_reopened(&context);
    }
}

/// Hides `main` through [`note_hidden`].
pub fn hide_main(app: &AppHandle) {
    let hide_window = || {
        if let Some(window) = app.get_window("main") {
            set_shown(&window, false);
        }
    };
    match app.try_state::<AppContext>() {
        Some(context) => note_hidden(&context, hide_window),
        None => hide_window(),
    }
}

/// The tray's "Show/Hide": a window on screen hides; a hidden or minimized one comes back.
pub fn toggle_main(app: &AppHandle) {
    let on_screen = app.get_window("main").is_some_and(|window| window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false));
    if on_screen {
        hide_main(app);
    } else {
        show_main(app);
    }
}

/// One tick of the watch: reads `main` and tells the player when the reading changed, covering
/// what the OS does by itself (minimizing, a window manager hiding it). A window that has not opened yet is not one
/// the OS hid. On the Mac, a window hidden as it starts to come back from the Dock is on screen again once that movement
/// ends (measured on macOS 15): it is hidden again.
pub fn watch_main(app: &AppHandle) {
    let (Some(context), Some(window)) = (app.try_state::<AppContext>(), app.get_window("main")) else { return };
    if !is_open() {
        return;
    }
    let generation = context.window_watch.generation();
    let (Ok(visible), Ok(minimized)) = (window.is_visible(), window.is_minimized()) else { return };
    if cfg!(target_os = "macos") && visible && !SHOWN.load(Ordering::SeqCst) {
        return apply_last_asked(&window);
    }
    if let Some((visible, minimized)) = context.window_watch.observe(generation, (visible, minimized)) {
        context.player.set_window(visible, minimized);
        if visible && !minimized {
            in_view(&context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISIBLE: (bool, bool) = (true, false);
    const HIDDEN: (bool, bool) = (false, false);
    const MINIMIZED: (bool, bool) = (true, true);

    #[test]
    fn window_transition_reports_only_changes() {
        assert_eq!(window_transition(VISIBLE, VISIBLE), None);
        assert_eq!(window_transition(HIDDEN, HIDDEN), None);
        assert_eq!(window_transition(VISIBLE, HIDDEN), Some((false, false)));
        assert_eq!(window_transition(VISIBLE, MINIMIZED), Some((true, true)));
        assert_eq!(window_transition(MINIMIZED, VISIBLE), Some((true, false)));
        // The Mac reads a minimized window as not visible: still minimized, never hidden.
        assert_eq!(window_transition(VISIBLE, (false, true)), Some((true, true)));
        assert_eq!(window_transition(MINIMIZED, (false, true)), None);
    }

    #[test]
    fn a_reading_from_before_a_reopen_is_dropped() {
        let watch = WindowWatch::default();
        watch.set(HIDDEN); // hide_main
        let generation = watch.generation();
        // The ticker reads "hidden", then the window is reopened before it compares.
        watch.set(VISIBLE); // show_main
        assert_eq!(watch.observe(generation, HIDDEN), None, "the stale reading never reaches the player");
        // The next tick reads the window as it is now: no change.
        assert_eq!(watch.observe(watch.generation(), VISIBLE), None);
    }

    #[test]
    fn a_minimize_right_after_a_reopen_counts_at_once() {
        let watch = WindowWatch::default();
        assert_eq!(watch.observe(watch.generation(), MINIMIZED), Some(MINIMIZED));
        watch.set(VISIBLE); // show_main
        // A reading taken after the reopen, on the very next tick: it counts, with no grace.
        let generation = watch.generation();
        assert_eq!(watch.observe(generation, MINIMIZED), Some(MINIMIZED));
        assert_eq!(watch.observe(watch.generation(), MINIMIZED), None);
    }

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_browser_opens_at_most_once_per_gap() {
        let (gate, t) = (PopupGate::default(), Instant::now());
        assert!(gate.allow(t, false), "the first window opens");
        assert!(!gate.allow(t, false), "a second one at once does not");
        assert!(!gate.allow(t + ms(POPUP_GAP_MS - 1), false), "nor within the gap");
        assert!(gate.allow(t + ms(POPUP_GAP_MS), false), "after the gap, one more");
        // A burst (an ad's script opening in a loop) opens one window per gap, however long it lasts.
        let gate = PopupGate::default();
        let burst = (0..100u64).filter(|k| gate.allow(t + ms(100 * k), false)).count();
        assert_eq!(burst, 2, "10 s of a window every 100 ms: one at its start and one after {POPUP_GAP_MS} ms");
    }

    #[test]
    fn a_gesture_always_opens() {
        let (gate, t) = (PopupGate::default(), Instant::now());
        assert!(gate.allow(t, false), "a script's window opens");
        assert!(gate.allow(t + ms(100), true), "a person's click 100 ms later opens too");
        assert!(gate.allow(t + ms(150), true), "and the next one");
        // The gap counts from the last window that opened, the person's included.
        assert!(!gate.allow(t + ms(150 + POPUP_GAP_MS - 1), false));
        assert!(gate.allow(t + ms(150 + POPUP_GAP_MS), false));
    }

    #[test]
    fn a_press_is_a_gesture_for_a_second() {
        let (gestures, t) = (Gestures::default(), Instant::now());
        assert!(!gestures.take_press(t), "no press yet");
        gestures.pressed(t);
        assert!(gestures.take_press(t + ms(GESTURE_MS)));
        gestures.pressed(t);
        assert!(!gestures.take_press(t + ms(GESTURE_MS + 1)));
        // A press read just after the request was asked for (the monitor ran first) still counts.
        gestures.pressed(t + ms(5_000));
        assert!(gestures.take_press(t + ms(4_999)));
    }

    #[test]
    fn each_webview2_request_carries_its_own_flag() {
        let gestures = Gestures::default();
        gestures.requested("https://www.youtube.com/watch?v=a".into(), true);
        gestures.requested("https://ads.example/x".into(), false);
        assert!(gestures.take_request("https://www.youtube.com/watch?v=a"));
        assert!(!gestures.take_request("https://ads.example/x"));
        assert!(!gestures.take_request("https://ads.example/x"), "no request left: no gesture");
        // A request that is not the hook's (out of step) never counts as a gesture.
        gestures.requested("https://www.youtube.com/watch?v=b".into(), true);
        assert!(!gestures.take_request("https://www.youtube.com/watch?v=c"));
    }

    #[test]
    fn one_press_lets_one_window_through() {
        // A click, then the page's script opens windows in a loop: the click is one gesture, so one
        // window opens by it and the rest fall under the gap.
        let (gestures, gate, t) = (Gestures::default(), PopupGate::default(), Instant::now());
        gestures.pressed(t);
        assert!(gestures.take_press(t + ms(10)), "the window the click asked for");
        assert!(!gestures.take_press(t + ms(20)), "the press is spent");
        assert!(gate.allow(t + ms(10), true));
        assert!(!gate.allow(t + ms(20), false), "the next one is a script's, within the gap");
        // Keys typed one after another are one gesture each.
        gestures.pressed(t + ms(100));
        assert!(gestures.take_press(t + ms(110)));
        gestures.pressed(t + ms(200));
        assert!(gestures.take_press(t + ms(210)));
        assert!(!gestures.take_press(t + ms(220)));
    }

    #[test]
    fn a_request_the_hook_never_saw_never_shifts_the_next() {
        // `window.open('about:blank')` reaches WebView2's event, never the hook's open-in-browser path:
        // its entry must not take the place of the person's next click.
        let gestures = Gestures::default();
        gestures.requested("about:blank".into(), false);
        gestures.requested("https://www.youtube.com/watch?v=a".into(), true);
        assert!(gestures.take_request("https://www.youtube.com/watch?v=a"), "the click's own flag");
        assert!(!gestures.take_request("about:blank"), "older entries went with the match");
        // The same URL as WebView2 and as the hook's parsed `Url` (a bare host gains its "/").
        gestures.requested("https://www.youtube.com".into(), true);
        assert!(gestures.take_request("https://www.youtube.com/"));
        // Entries no hook takes are bounded.
        for k in 0..(4 * REQUESTS_KEPT) {
            gestures.requested(format!("about:blank#{k}"), false);
        }
        assert_eq!(gestures.requests.lock().unwrap().len(), REQUESTS_KEPT);
        gestures.requested("https://www.youtube.com/watch?v=b".into(), true);
        assert!(gestures.take_request("https://www.youtube.com/watch?v=b"));
        assert!(gestures.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn outside_links_open_in_the_browser() {
        assert_eq!(outside_action("https://www.youtube.com/watch?v=x"), Outside::OpenInBrowser);
        assert_eq!(outside_action("https://ads.example/x"), Outside::OpenInBrowser);
        assert_eq!(outside_action("http://example.com/"), Outside::OpenInBrowser);
        assert_eq!(outside_action("file:///etc/passwd"), Outside::Deny);
        assert_eq!(outside_action("javascript:x"), Outside::Deny);
        assert_eq!(outside_action("tauri://localhost/index.html"), Outside::Deny);
        assert_eq!(outside_action("about:blank"), Outside::Deny);
        assert_eq!(outside_action("not a url"), Outside::Deny);
    }
}
