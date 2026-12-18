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
use std::sync::atomic::{AtomicBool, Ordering};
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

/// A sign-in window is being built: a second call meanwhile does nothing (the window comes up).
static OPENING: AtomicBool = AtomicBool::new(false);

/// The tray's "Sign in to YouTube…": a window on `main`'s store, at YouTube's sign-in. A second call
/// while it is open brings it to the front. When it ends ([`SignInWatch`]), the window goes, the mark
/// is written, the tray offers signing out and an open player frames again with the new cookies.
///
/// Called on the main thread (the tray's menu event, and the control build's `tray` route dispatches
/// it there the same way). The window is built on a thread of its own: building a webview from an
/// event handler deadlocks WebView2 (`tauri::WebviewWindowBuilder`: "On Windows, this function
/// deadlocks when used in a synchronous command and event handlers"). One path on every system.
pub fn open_sign_in(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SIGN_IN_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    if OPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let ends = sign_in_ends();
    std::thread::spawn(move || {
        if let Err(error) = build_sign_in(&app, ends) {
            tracing::warn!(%error, "the YouTube sign-in window did not open");
        }
        OPENING.store(false, Ordering::SeqCst);
    });
}

/// Whether the sign-in window may go to `url`, in any of its frames: a web page over `https`, or an
/// empty frame (`about:blank`, `about:srcdoc`: pages make them, and they load nothing); in a control
/// build also `http` on the loopback (`127.0.0.1`, `localhost`), where its test's fakes are. Never the
/// app's own pages (`tauri:`, `http://tauri.localhost`, `ipc:`, `asset:`), `file:`, `data:`, `blob:`
/// or anything else.
pub fn sign_in_may_open(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => cfg!(feature = "control") && matches!(url.host_str(), Some("127.0.0.1" | "localhost")),
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        _ => false,
    }
}

/// The sign-in window, off the main thread. It feeds its [`SignInWatch`] from its navigations
/// (`on_navigation`, which also refuses every URL [`sign_in_may_open`] refuses) and from the end of
/// each top-level load with whether it loaded, per webview:
/// - macOS: wry's `on_page_load` `Finished` is `didFinishNavigation`, a load that loaded (a failed
///   one is `didFailNavigation`, which wry does not report);
/// - Linux: `Finished` follows `load-failed` for a failed load: the window watches `load-failed`;
/// - Windows: `Finished` is `NavigationCompleted` whatever the outcome: the window reads that event's
///   `IsSuccess` itself instead.
fn build_sign_in(app: &AppHandle, ends: SignInEnds) -> tauri::Result<()> {
    let labels = crate::window::tray_labels(sys_locale::get_locale().as_deref());
    let watch = Arc::new(Mutex::new(SignInWatch::new(ends.clone())));
    let navigations = watch.clone();
    let builder = WebviewWindowBuilder::new(app, SIGN_IN_LABEL, WebviewUrl::External(ends.start))
        .title(labels.sign_in.trim_end_matches('…'))
        .inner_size(480.0, 680.0)
        .center()
        .resizable(true)
        // `main` floats over every window: the sign-in would open behind it.
        .always_on_top(true)
        // Google's sign-in needs no other window; a link that asks for one opens nothing.
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_navigation(move |url| {
            if !sign_in_may_open(url) {
                tracing::warn!(scheme = url.scheme(), "the YouTube sign-in window went to a URL it may not open: refused");
                return false;
            }
            navigations.lock().unwrap_or_else(|e| e.into_inner()).navigation(url);
            true
        });
    #[cfg(not(windows))]
    let failed = Arc::new(AtomicBool::new(false));
    #[cfg(not(windows))]
    let builder = {
        let (watch, failed) = (watch.clone(), failed.clone());
        builder.on_page_load(move |window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let ok = !failed.swap(false, Ordering::SeqCst);
                loaded(window.app_handle(), &watch, payload.url(), ok);
            }
        })
    };
    let window = builder.build()?;
    #[cfg(target_os = "linux")]
    linux::watch_failures(&window, failed);
    // macOS reports only the loads that loaded: nothing to watch beside `on_page_load`.
    #[cfg(target_os = "macos")]
    let _ = (window, failed);
    #[cfg(windows)]
    windows::watch_loads(&window, watch);
    Ok(())
}

/// A top-level load of the sign-in window ended: when it ends the sign-in (once), the window goes and
/// the app takes the sign-in, only if the window is still there (closed meanwhile: nothing).
fn loaded(app: &AppHandle, watch: &Mutex<SignInWatch>, url: &Url, ok: bool) {
    if !watch.lock().unwrap_or_else(|e| e.into_inner()).loaded(url, ok) {
        return;
    }
    // Out of the webview's own callback: the window goes on the next turn of the loop.
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = handle.get_webview_window(SIGN_IN_LABEL) else { return };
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

/// A sign-out is running: a second one meanwhile does nothing.
static SIGNING_OUT: AtomicBool = AtomicBool::new(false);

/// The tray's "Sign out of YouTube", on a thread of its own (it waits on the page and on the
/// webview): the sign-in window closes if open; the player's frame goes down
/// ([`linea_core::player::YouTubePlayer::unframe`]) and the page says it is gone, so the old embed
/// cannot write a cookie back; Google's and YouTube's data leave `main`'s store; then the mark goes,
/// the tray offers signing in, and the player frames again. A removal that fails keeps the mark.
pub fn sign_out(app: &AppHandle) {
    if SIGNING_OUT.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(SIGN_IN_LABEL) {
            let _ = window.destroy();
        }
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
        let _ = app.run_on_main_thread(move || {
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
            SIGNING_OUT.store(false, Ordering::SeqCst);
        });
    });
}

/// What became of the player's frame before the data went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDown {
    /// The mode was closed: no frame on the page.
    NoFrame,
    /// The page said the frame is gone (or the mode closed meanwhile), at this instant.
    Gone(std::time::SystemTime),
    /// The page did not answer within [`UNFRAME_LIMIT`].
    NoAnswer,
}

/// The page's answers to [`take_frame_down`]: the stays whose frame it took down.
static UNFRAMED: Mutex<Option<mpsc::Sender<u64>>> = Mutex::new(None);

/// The page took the frame of stay `session` down (`player_unframed`).
pub fn unframed(session: u64) {
    if let Some(tx) = UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(session);
    }
}

/// The player's frame down before the data goes: the player holds it (`unframe`), and the page answers
/// once the frame of the new stay's page is gone.
fn take_frame_down(app: &AppHandle) -> FrameDown {
    let Some(context) = app.try_state::<AppContext>() else { return FrameDown::NoFrame };
    let (tx, rx) = mpsc::channel();
    // Listening before the player changes: the page's answer cannot come first.
    *UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let down = if context.player.unframe() { wait_for_page(&context, &rx) } else { FrameDown::NoFrame };
    *UNFRAMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    down
}

/// The page's answer for the player's stay after `unframe`, within [`UNFRAME_LIMIT`].
fn wait_for_page(context: &AppContext, rx: &mpsc::Receiver<u64>) -> FrameDown {
    let session = context.player.state().session;
    let deadline = Instant::now() + UNFRAME_LIMIT;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(answered) if answered == session => return FrameDown::Gone(std::time::SystemTime::now()),
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if !context.player.state().shown {
            // The mode closed meanwhile: the page took the frame out with it.
            return FrameDown::Gone(std::time::SystemTime::now());
        }
    }
    tracing::warn!("the page did not take the player's frame down: YouTube's data goes with the old frame still there");
    FrameDown::NoAnswer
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
    windows::remove_site_data(app, hosts, extra, done);
}

/// What only a control build has: the lever's reading for `premium state`, the test's fakes for the
/// tray's sign-in and sign-out, and the last sign-out's outcome.
#[cfg(feature = "control")]
pub mod control {
    use std::sync::Mutex;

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

    struct Fakes {
        ends: Option<SignInEnds>,
        sites: Vec<Url>,
    }

    static LEVER: Mutex<Option<LeverReading>> = Mutex::new(None);
    static FAKES: Mutex<Fakes> = Mutex::new(Fakes { ends: None, sites: Vec::new() });
    static SIGN_OUT: Mutex<Option<SignOutReading>> = Mutex::new(None);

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
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use gtk::gio::Cancellable;
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webkit2gtk::{CookieAcceptPolicy, CookieManagerExt, WebContextExt, WebViewExt, WebsiteData, WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes};

    use super::{account, record, youtube_loaded_before};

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

    /// WebKitGTK ends a failed load with `load-failed`, then `load-changed` `FINISHED`, which wry
    /// reports as `Finished`: the flag tells that `Finished` apart.
    pub fn watch_failures(window: &WebviewWindow, failed: Arc<AtomicBool>) {
        let watched = window.with_webview(move |webview| {
            webview.inner().connect_load_failed(move |_, _, _, _| {
                failed.store(true, Ordering::SeqCst);
                false // WebKit goes on and shows its error page.
            });
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "the sign-in window's failed loads not watched: a failed load of YouTube's home ends the sign-in");
        }
    }

    /// The items of `main`'s data manager whose name (a domain) is Google's or YouTube's, removed with
    /// every data type, on GTK's main loop.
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

    use tauri::{AppHandle, Manager, Url, WebviewWindow};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2NavigationCompletedEventArgs, ICoreWebView2Profile3, ICoreWebView2_13, ICoreWebView2_2,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
    };
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, GetCookiesCompletedHandler, NavigationCompletedEventHandler};
    use windows_core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};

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
    /// `Finished` does not say whether it loaded: the sign-in window reads `IsSuccess` itself.
    pub fn watch_loads(window: &WebviewWindow, watch: Arc<Mutex<SignInWatch>>) {
        let app = window.app_handle().clone();
        let watched = window.with_webview(move |webview| {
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
                            super::loaded(&app, &watch, &url, success.as_bool());
                        }
                        Ok(())
                    }));
                    let mut token = 0i64;
                    core.add_NavigationCompleted(&handler, &mut token)
                })
            };
            if let Err(error) = added {
                tracing::warn!(%error, "the sign-in window's loads not watched: it never closes by itself");
            }
        });
        if let Err(error) = watched {
            tracing::warn!(%error, "the sign-in window's loads not watched: it never closes by itself");
        }
    }

    /// Google's and YouTube's data in `main`'s profile: the cookies whose domain is theirs (or
    /// `extra`'s), deleted by the profile's cookie manager (only each cookie's domain is read, never
    /// its value), then every other kind of their data (local storage, IndexedDB, cache storage,
    /// service workers, …) by DevTools' `Storage.clearDataForOrigin`, origin by origin:
    /// [`account::storage_origins`] (their known origins, the origins of the cookie domains removed,
    /// and `extra_origins`). How many cookie domains were removed.
    pub fn remove_site_data(app: &AppHandle, extra: Vec<String>, extra_origins: Vec<Url>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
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
                    let manager = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let deleting = manager.clone();
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |result: windows_core::Result<()>, list: Option<ICoreWebView2CookieList>| {
                        let domains = match result.and_then(|()| delete_signed_in(&deleting, list, &extra)) {
                            Ok(domains) => domains,
                            Err(error) => {
                                answer(Err(error.to_string()));
                                return Ok(());
                            }
                        };
                        let origins = account::storage_origins(&domains, &extra_origins);
                        clear_storage(&core, origins, domains.len(), answer);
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

    /// `Storage.clearDataForOrigin` (every storage type) for each origin, one after the other; `answer`
    /// gets `sites` once the last is done, or the first error.
    fn clear_storage(core: &ICoreWebView2, mut origins: Vec<String>, sites: usize, answer: impl Fn(Result<usize, String>) + Clone + 'static) {
        let Some(origin) = origins.pop() else { return answer(Ok(sites)) };
        let params = serde_json::json!({ "origin": origin, "storageTypes": "all" }).to_string();
        let next = core.clone();
        let failed = answer.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result: windows_core::Result<()>, _json: String| {
            match result {
                Ok(()) => clear_storage(&next, origins, sites, answer),
                Err(error) => answer(Err(format!("{origin}: {error}"))),
            }
            Ok(())
        }));
        // SAFETY: on the webview's thread (the caller's: `with_webview`, or the previous handler).
        let asked = unsafe { core.CallDevToolsProtocolMethod(windows_core::w!("Storage.clearDataForOrigin"), &HSTRING::from(params), &handler) };
        if let Err(error) = asked {
            failed(Err(error.to_string()));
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
        ] {
            assert!(!sign_in_may_open(&url(refused)), "{refused}");
        }
        for fake in ["http://127.0.0.1:47915/ServiceLogin", "http://localhost:47915/"] {
            assert_eq!(sign_in_may_open(&url(fake)), cfg!(feature = "control"), "plain http only for the control build's fakes: {fake}");
        }
    }
}
