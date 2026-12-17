//! YouTube Premium in Linea's player (docs/plans/2026-12-17-youtube-premium-login.md). YouTube's
//! embed knows a signed-in account (Premium: no ads) by YouTube's own cookies, and the player's frame
//! is a third party in the `main` window (`tauri://localhost` → `http://localhost:<port>` → YouTube).
//! This module owns:
//! - the lever, one per system, chosen at compile time ([`allow_youtube_cookies`]): the webview
//!   lets YouTube's frame read and write its cookies, always (signed in or not), applied before the
//!   player's frame can exist and read back;
//! - the sign-in window (the tray's "Sign in to YouTube…"), on the `main` window's data store, which
//!   the app only watches by its top-level URL;
//! - signing out: the data of Google's and YouTube's sites removed from that store.
//!
//! The app never reads a field, a page, a password or a cookie of the sign-in, never copies or
//! injects a cookie, and never changes the user agent: the session lives only in the webview's store.
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::account::{self, PageLoad, SignInEnds, SignInWatch};
use crate::app_state::AppContext;

/// The sign-in window's label. No capability names it: every `invoke` from it is denied.
pub const SIGN_IN_LABEL: &str = "youtube-signin";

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

fn lever_cell() -> &'static Mutex<LeverReading> {
    static LEVER: OnceLock<Mutex<LeverReading>> = OnceLock::new();
    LEVER.get_or_init(|| Mutex::new(LeverReading { lever: LEVER_NAME, applied: None, detail: None }))
}

fn record(applied: bool, detail: Option<String>) {
    if !applied {
        tracing::warn!(lever = LEVER_NAME, detail = detail.as_deref().unwrap_or(""), "YouTube's frame cannot keep its cookies: a Premium account sees ads in the player");
    }
    *lever_cell().lock().unwrap_or_else(|e| e.into_inner()) = LeverReading { lever: LEVER_NAME, applied: Some(applied), detail };
}

/// The lever as last read back (the control build's `premium state`).
#[cfg_attr(not(feature = "control"), allow(dead_code))]
pub fn lever() -> LeverReading {
    lever_cell().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(target_os = "macos")]
const LEVER_NAME: &str = "itp-off";
#[cfg(target_os = "linux")]
const LEVER_NAME: &str = "accept-always";
#[cfg(windows)]
const LEVER_NAME: &str = "tracking-basic";

/// Builds `main` (`build`) with the lever on its store: on macOS before it exists (the store is the
/// process's default one, which wry gives every webview without `incognito` nor
/// `data_store_identifier`), on Linux and Windows on its webview right after (the player's frame only
/// exists once the YouTube mode opens, after setup). Never fails the app: a lever that does not hold
/// is a `warn` and a reading of `applied: false`.
pub fn allow_youtube_cookies(build: impl FnOnce() -> tauri::Result<WebviewWindow>) -> tauri::Result<WebviewWindow> {
    #[cfg(target_os = "macos")]
    mac::turn_off_itp();
    let main = build()?;
    #[cfg(target_os = "linux")]
    linux::accept_always(&main);
    #[cfg(windows)]
    windows::basic_tracking(&main);
    Ok(main)
}

/// The tray's "Sign in to YouTube…": a window on `main`'s store, at `ends.start`. A second call while it
/// is open brings it to the front. When it ends ([`SignInWatch`]), the window goes, the mark is
/// written, the tray offers signing out and an open player frames again with the new cookies.
pub fn open_sign_in(app: &AppHandle, ends: SignInEnds) {
    if let Some(window) = app.get_webview_window(SIGN_IN_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let labels = crate::window::tray_labels(sys_locale::get_locale().as_deref());
    let watch = Mutex::new(SignInWatch::new(ends.clone()));
    let built = WebviewWindowBuilder::new(app, SIGN_IN_LABEL, WebviewUrl::External(ends.start))
        .title(labels.sign_in.trim_end_matches('…'))
        .inner_size(480.0, 680.0)
        .center()
        .resizable(true)
        // `main` floats over every window: the sign-in would open behind it.
        .always_on_top(true)
        // Google's sign-in needs no other window; a link that asks for one opens nothing.
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(move |window, payload| {
            let event = match payload.event() {
                PageLoadEvent::Started => PageLoad::Started,
                PageLoadEvent::Finished => PageLoad::Finished,
            };
            let done = watch.lock().unwrap_or_else(|e| e.into_inner()).page(event, payload.url());
            if done {
                // Out of the webview's own callback: the window goes on the next turn of the loop.
                let app = window.app_handle().clone();
                let _ = app.clone().run_on_main_thread(move || {
                    if let Some(window) = app.get_webview_window(SIGN_IN_LABEL) {
                        let _ = window.destroy();
                    }
                    signed_in(&app);
                });
            }
        })
        .build();
    if let Err(error) = built {
        tracing::warn!(%error, "the YouTube sign-in window did not open");
    }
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

/// The tray's "Sign out of YouTube": Google's and YouTube's data leave `main`'s store (and `extra`'s, a
/// control build's test fakes), then the mark goes, the tray offers signing in and an open player
/// frames again. `then` gets how many sites were removed, or the error (the mark stays then).
pub fn sign_out(app: &AppHandle, extra: Vec<String>, then: impl FnOnce(Result<usize, String>) + Send + 'static) {
    let handle = app.clone();
    remove_site_data(app, extra, move |removed| {
        match &removed {
            Ok(count) => {
                tracing::info!(sites = count, "signed out of YouTube");
                if let Err(error) = account::unmark(&account::mark_path()) {
                    tracing::warn!(%error, "the YouTube sign-in mark not removed");
                }
                crate::window::refresh_tray(&handle);
                if let Some(context) = handle.try_state::<AppContext>() {
                    context.player.reframe();
                }
            }
            Err(error) => tracing::warn!(%error, "YouTube's data not removed: still signed in"),
        }
        then(removed);
    });
}

/// Removes, from `main`'s store, the data of every site [`account::signed_in_data`] names.
fn remove_site_data(app: &AppHandle, extra: Vec<String>, done: impl FnOnce(Result<usize, String>) + Send + 'static) {
    #[cfg(target_os = "macos")]
    mac::remove_site_data(app, extra, done);
    #[cfg(target_os = "linux")]
    linux::remove_site_data(app, extra, done);
    #[cfg(windows)]
    windows::remove_site_data(app, extra, done);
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
        // DIAG (temporary): the shared cookie storage's accept policy, which WebKit's default session follows.
        let policy: usize = unsafe {
            let storage: *mut objc2::runtime::AnyObject = msg_send![objc2::class!(NSHTTPCookieStorage), sharedHTTPCookieStorage];
            msg_send![storage, cookieAcceptPolicy]
        };
        record(!enabled, Some(format!("DIAG cookieAcceptPolicy={policy}")));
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
    use gtk::gio::Cancellable;
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webkit2gtk::{CookieAcceptPolicy, CookieManagerExt, WebContextExt, WebViewExt, WebsiteData, WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes};

    use super::{account, record};

    fn data_manager(webview: &webkit2gtk::WebView) -> Option<WebsiteDataManager> {
        webview.context().and_then(|context| context.website_data_manager())
    }

    /// `ACCEPT_ALWAYS` on the cookie manager of `main`'s context (every window of the app shares it):
    /// WebKitGTK's default, `NO_THIRD_PARTY`, lets YouTube's frame read the cookies it has but refuses
    /// the ones it sets, so the embed's session renewals fail. Read back with `get_accept_policy`.
    pub fn accept_always(main: &WebviewWindow) {
        let ran = main.with_webview(|webview| {
            let Some(cookies) = data_manager(&webview.inner()).and_then(|manager| manager.cookie_manager()) else {
                return record(false, Some("the webview has no cookie manager".into()));
            };
            cookies.set_accept_policy(CookieAcceptPolicy::Always);
            cookies.accept_policy(None::<&Cancellable>, |policy| match policy {
                Ok(CookieAcceptPolicy::Always) => record(true, None),
                Ok(other) => record(false, Some(format!("the cookie policy read back is {other:?}"))),
                Err(error) => record(false, Some(error.to_string())),
            });
        });
        if let Err(error) = ran {
            record(false, Some(error.to_string()));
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

    use tauri::{AppHandle, Manager, WebviewWindow};
    use webview2_com::GetCookiesCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2Profile3, ICoreWebView2_13, ICoreWebView2_2, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
    };
    use windows_core::{Interface, PCWSTR, PWSTR};

    use super::{account, record};

    /// Tracking prevention at `BASIC` on the profile of `main` (every window of the app shares it):
    /// at WebView2's default, `BALANCED`, YouTube's frame neither sees nor sets its cookies; at `BASIC`
    /// it does both (the measurement in docs/plans/2026-12-17-youtube-premium-login.md). Read back
    /// with `PreferredTrackingPreventionLevel`.
    pub fn basic_tracking(main: &WebviewWindow) {
        let ran = main.with_webview(|webview| {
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
                Ok(level) if level == COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC => record(true, None),
                Ok(level) => record(false, Some(format!("the tracking prevention read back is {}", level.0))),
                Err(error) => record(false, Some(error.to_string())),
            }
        });
        if let Err(error) = ran {
            record(false, Some(error.to_string()));
        }
    }

    /// The cookies of `main`'s profile whose domain is Google's or YouTube's, deleted (WebView2 has no
    /// removal by site for the other kinds of data; the session that signs in is the cookies). Only
    /// each cookie's domain is read, never its value.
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
            // handler runs there too.
            let asked = unsafe {
                (|| -> windows_core::Result<()> {
                    let manager = webview.controller().CoreWebView2()?.cast::<ICoreWebView2_2>()?.CookieManager()?;
                    let deleting = manager.clone();
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |result: windows_core::Result<()>, list: Option<ICoreWebView2CookieList>| {
                        answer(result.and_then(|()| delete_signed_in(&deleting, list, &extra)).map_err(|error| error.to_string()));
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

    /// Deletes the listed cookies of Google's and YouTube's domains (and `extra`'s); how many domains.
    fn delete_signed_in(manager: &ICoreWebView2CookieManager, list: Option<ICoreWebView2CookieList>, extra: &[String]) -> windows_core::Result<usize> {
        let Some(list) = list else { return Ok(0) };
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
        Ok(domains.len())
    }
}
