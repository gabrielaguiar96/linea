//! The `main` window as the player sees it: it is created here (for its `on_new_window`), shown
//! and hidden through one path each, and watched at 4 Hz for what the OS does to it.
use std::sync::Mutex;

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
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

/// How many ticks (2 s at 4 Hz) the OS gets to agree with a path that hid or showed the window.
const SETTLE_READINGS: u8 = 8;

/// The ticker's last reading of the window, which the paths that hide or show the window also
/// write at the moment they do it. After a write, readings that disagree with it are dropped until
/// one agrees, for at most [`SETTLE_READINGS`] ticks: a reading of "hidden" taken just before a
/// reopen, or of "minimized" before the window manager has restored the window, never stops or
/// pauses the player that was just shown. What the OS does by itself still gets through after that.
pub struct WindowWatch(Mutex<Watched>);

struct Watched {
    last: (bool, bool),
    /// Readings left before a disagreeing one counts again; 0 once the OS agreed with the write.
    settling: u8,
}

impl Default for WindowWatch {
    /// The window starts visible (`tauri.conf.json`).
    fn default() -> Self {
        WindowWatch(Mutex::new(Watched { last: (true, false), settling: 0 }))
    }
}

impl WindowWatch {
    fn lock(&self) -> std::sync::MutexGuard<'_, Watched> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A path that hides or shows the window writes what it made it.
    pub fn set(&self, reading: (bool, bool)) {
        let mut watched = self.lock();
        watched.last = normalized(reading);
        watched.settling = SETTLE_READINGS;
    }

    /// The ticker's `reading`: the transition to tell the player, if any.
    pub fn observe(&self, reading: (bool, bool)) -> Option<(bool, bool)> {
        let mut watched = self.lock();
        if watched.settling > 0 {
            if normalized(reading) == watched.last {
                watched.settling = 0;
            } else {
                watched.settling -= 1;
            }
            return None;
        }
        let transition = window_transition(watched.last, reading)?;
        watched.last = transition;
        Some(transition)
    }
}

/// Creates `main` from its own `tauri.conf.json` entry (`"create": false`), so it keeps all the
/// configuration gave it, plus the `on_new_window` hook: a new window is always denied in the app,
/// and an `http(s)` link opens in the system browser. The hook also covers `window.open` from a
/// frame, on the three webviews. No `on_navigation`: the frame's sandbox keeps the top in place,
/// and wry calls that hook for frame navigations too.
pub fn build_main(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app.config().app.windows.iter().find(|window| window.label == "main").cloned().ok_or(tauri::Error::WindowNotFound)?;
    let opener = app.clone();
    WebviewWindowBuilder::from_config(app, &config)?
        .on_new_window(move |url, _features| {
            if outside_action(url.as_str()) == Outside::OpenInBrowser {
                if let Err(error) = opener.opener().open_url(url.as_str(), None::<&str>) {
                    tracing::warn!(%error, "link not opened in the browser");
                }
            }
            NewWindowResponse::Deny
        })
        .build()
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
        context.window_watch.set((true, false));
        context.player.set_window(true, false);
    }
}

/// Hides `main`: the player stops first (and gives the clock back), and the ticker's reading
/// becomes "hidden" at the same moment.
pub fn hide_main(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        context.player.hide();
        context.window_watch.set((false, false));
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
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
    let (Ok(visible), Ok(minimized)) = (window.is_visible(), window.is_minimized()) else { return };
    if let Some((visible, minimized)) = context.window_watch.observe((visible, minimized)) {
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
        assert_eq!(watch.observe(HIDDEN), None, "the OS agrees");
        // The ticker reads "hidden", then the window is reopened before it compares.
        watch.set(VISIBLE); // show_main
        assert_eq!(watch.observe(HIDDEN), None, "the stale reading never reaches the player");
        assert_eq!(watch.observe(VISIBLE), None, "the window as it is now: no change");
        // What the OS does by itself still gets through.
        assert_eq!(watch.observe(MINIMIZED), Some(MINIMIZED));
        assert_eq!(watch.observe(MINIMIZED), None);
    }

    #[test]
    fn the_os_gets_a_moment_to_restore_the_window() {
        let watch = WindowWatch::default();
        assert_eq!(watch.observe(MINIMIZED), Some(MINIMIZED));
        watch.set(VISIBLE); // show_main unminimizes; the window manager is slower
        for _ in 0..SETTLE_READINGS {
            assert_eq!(watch.observe(MINIMIZED), None, "a reopen is not paused by a window still on its way back");
        }
        // The OS never restored it: after 2 s the reading counts, and the player pauses.
        assert_eq!(watch.observe(MINIMIZED), Some(MINIMIZED));
        // A write the OS agrees with ends the wait at once.
        watch.set(VISIBLE);
        assert_eq!(watch.observe(VISIBLE), None);
        assert_eq!(watch.observe(HIDDEN), Some(HIDDEN));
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
