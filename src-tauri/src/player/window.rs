//! The `main` window as the player sees it: it is created here (for its `on_new_window`), shown
//! and hidden through one path each, and watched at 4 Hz for what the OS does to it.
use std::sync::Mutex;

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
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

/// At most one new window reaches the system browser per this many ms. A frame's `window.open` with
/// no gesture reaches `on_new_window` on WebView2 and WKWebView (and WebKitGTK in the control build), as
/// measured (`docs/spikes/sync-gate/results/embed.md`, "Janelas novas sem gesto"), and wry gives the
/// hook no gesture flag, so a click cannot be told from a script there: an ad's script could otherwise
/// open tab after tab. A person's click on the logo or on "watch on YouTube" is one window.
pub const POPUP_GAP_MS: u64 = 5_000;

/// The one rule for how often the browser opens ([`POPUP_GAP_MS`]).
#[derive(Default)]
pub struct PopupGate(Mutex<Option<u64>>);

impl PopupGate {
    /// `true` when nothing opened in the last `POPUP_GAP_MS` before `now_ms` (then this one counts);
    /// a denied window never moves the gap.
    pub fn allow(&self, now_ms: u64) -> bool {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|at| now_ms < at.saturating_add(POPUP_GAP_MS)) {
            return false;
        }
        *last = Some(now_ms);
        true
    }
}

/// A reading of the window, `(visible, minimized)`, as the player is told it. A minimized window
/// reads as visible and minimized whatever `is_visible` says: the Mac reports a minimized window
/// as not visible, and minimizing pauses where hiding stops.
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
/// reading taken after the write always counts, so a real minimize right after a reopen pauses at
/// once (the player never plays out of sight; how slow the Mac is to deminiaturize gets measured
/// in plan 5, Task 8, before any grace is considered).
pub struct WindowWatch(Mutex<Watched>);

struct Watched {
    generation: u64,
    last: (bool, bool),
}

impl Default for WindowWatch {
    /// The window starts visible (`tauri.conf.json`).
    fn default() -> Self {
        WindowWatch(Mutex::new(Watched { generation: 0, last: (true, false) }))
    }
}

impl WindowWatch {
    fn lock(&self) -> std::sync::MutexGuard<'_, Watched> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Taken by the ticker before it reads the window.
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// A path that hides or shows the window writes what it made it.
    pub fn set(&self, reading: (bool, bool)) {
        let mut watched = self.lock();
        watched.generation += 1;
        watched.last = normalized(reading);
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
}

/// Hides the window through `hide_window`: the player stops first (and gives the clock back), and
/// the ticker's reading becomes "hidden" only after the window is hidden. A tick in between reads
/// the window still on screen, with the generation it had before: the write drops it.
pub fn note_hidden(context: &AppContext, hide_window: impl FnOnce()) {
    context.player.hide();
    hide_window();
    context.window_watch.set((false, false));
}

/// Creates `main` from its own `tauri.conf.json` entry (`"create": false`), so it keeps all the
/// configuration gave it, plus the `on_new_window` hook: a new window is always denied in the app,
/// and an `http(s)` link opens in the system browser, at most one per [`POPUP_GAP_MS`]. The hook also covers `window.open` from a
/// frame, on the three webviews. No `on_navigation`: the frame's sandbox keeps the top in place,
/// and wry calls that hook for frame navigations too.
pub fn build_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app.config().app.windows.iter().find(|window| window.label == "main").cloned().ok_or(tauri::Error::WindowNotFound)?;
    let opener = app.clone();
    let gate = PopupGate::default();
    let main = WebviewWindowBuilder::from_config(app, &config)?
        .on_new_window(move |url, _features| {
            if outside_action(url.as_str()) == Outside::OpenInBrowser {
                if gate.allow(crate::app_state::now_ms()) {
                    open_in_browser(&opener, url.as_str());
                } else {
                    tracing::warn!("a new window within {POPUP_GAP_MS} ms of the last one: not opened");
                }
            }
            NewWindowResponse::Deny
        })
        .build()?;
    #[cfg(all(feature = "control", target_os = "linux"))]
    allow_popups_without_gesture(&main);
    Ok(main)
}

/// The system browser opens `url`.
#[cfg(not(feature = "control"))]
fn open_in_browser(app: &AppHandle, url: &str) {
    if let Err(error) = app.opener().open_url(url, None::<&str>) {
        tracing::warn!(%error, "link not opened in the browser");
    }
}

/// The control build records the link instead (`GET state`'s `control.openedUrls`): a test never
/// opens the browser.
#[cfg(feature = "control")]
fn open_in_browser(_app: &AppHandle, url: &str) {
    crate::control::server::record_opened(url);
}

/// The control build's test opens a window from the frame with no gesture (`yt-fake.js`): WebKitGTK
/// blocks that by default, before `on_new_window`, and wry leaves the setting alone. The release
/// keeps WebKitGTK's default (a real click has its gesture); WKWebView and WebView2 already let it
/// reach the hook.
#[cfg(all(feature = "control", target_os = "linux"))]
fn allow_popups_without_gesture(main: &WebviewWindow) {
    let set = main.with_webview(|webview| {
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
/// queue comes back at that point), on disk before this returns. The one exit path: the tray's Quit,
/// `RunEvent::ExitRequested` (`app.exit`), `RunEvent::Exit` (Cmd+Q and the session's end on the Mac,
/// the session's end on Windows) and SIGTERM on Unix (the session's end on Linux). Idempotent.
pub fn save_on_exit(context: &AppContext) {
    context.player.quit();
}

/// [`save_on_exit`], for whatever the app holds.
pub fn before_exit(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        save_on_exit(&context);
    }
}

/// The tray's Quit.
pub fn quit(app: &AppHandle) {
    before_exit(app);
    app.exit(0);
}

/// SIGTERM (Linux sends it when the session ends; `kill` too) saves like any other exit, then ends the
/// process with the signal's usual status. Without it the periodic save (`PLAYING_SAVE_MS`) is the bound.
#[cfg(unix)]
pub fn save_on_sigterm(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut term = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(term) => term,
            Err(error) => return tracing::warn!(%error, "no SIGTERM handler: a kill saves only what the periodic save saved"),
        };
        if term.recv().await.is_some() {
            before_exit(&app);
            std::process::exit(128 + 15);
        }
    });
}

/// Shows, unminimizes and focuses `main`, and tells the ticker and the player the window is back
/// before returning (a reopen from the tray never leaves the player thinking it is hidden).
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    if let Some(context) = app.try_state::<AppContext>() {
        note_reopened(&context);
    }
}

/// Hides `main` through [`note_hidden`].
pub fn hide_main(app: &AppHandle) {
    let hide_window = || {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    };
    match app.try_state::<AppContext>() {
        Some(context) => note_hidden(&context, hide_window),
        None => hide_window(),
    }
}

/// The tray's "Show/Hide": a window on screen hides; a hidden or minimized one comes back.
pub fn toggle_main(app: &AppHandle) {
    let on_screen = app.get_webview_window("main").is_some_and(|window| window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false));
    if on_screen {
        hide_main(app);
    } else {
        show_main(app);
    }
}

/// One tick of the watch: reads `main` and tells the player when the reading changed, covering
/// what the OS does by itself (minimizing, a window manager hiding it).
pub fn watch_main(app: &AppHandle) {
    let (Some(context), Some(window)) = (app.try_state::<AppContext>(), app.get_webview_window("main")) else { return };
    let generation = context.window_watch.generation();
    let (Ok(visible), Ok(minimized)) = (window.is_visible(), window.is_minimized()) else { return };
    if let Some((visible, minimized)) = context.window_watch.observe(generation, (visible, minimized)) {
        context.player.set_window(visible, minimized);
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
    fn a_minimize_right_after_a_reopen_pauses_at_once() {
        let watch = WindowWatch::default();
        assert_eq!(watch.observe(watch.generation(), MINIMIZED), Some(MINIMIZED));
        watch.set(VISIBLE); // show_main
        // A reading taken after the reopen, on the very next tick: it counts, with no grace.
        let generation = watch.generation();
        assert_eq!(watch.observe(generation, MINIMIZED), Some(MINIMIZED));
        assert_eq!(watch.observe(watch.generation(), MINIMIZED), None);
    }

    #[test]
    fn the_browser_opens_at_most_once_per_gap() {
        let gate = PopupGate::default();
        assert!(gate.allow(1_000), "the first window opens");
        assert!(!gate.allow(1_000), "a second one at once does not");
        assert!(!gate.allow(1_000 + POPUP_GAP_MS - 1), "nor within the gap");
        assert!(gate.allow(1_000 + POPUP_GAP_MS), "after the gap, one more");
        // A burst (an ad's script opening in a loop) opens one window per gap, however long it lasts.
        let gate = PopupGate::default();
        let burst = (0..100u64).filter(|k| gate.allow(1_000 + 100 * k)).count();
        assert_eq!(burst, 2, "10 s of a window every 100 ms: one at its start and one after {POPUP_GAP_MS} ms");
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
