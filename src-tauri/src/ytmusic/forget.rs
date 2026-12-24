//! Signing out: what Google's and YouTube's sites left where the page keeps its things goes, from the computer too. Any
//! webview over that store will do. Nothing of it is read but whose site it is.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::webview::Webview;
use tokio::sync::oneshot;

/// The systems take well under a second: past this it did not happen.
const WITHIN: Duration = Duration::from_secs(10);

/// Whose the sites are, by the name the system gives each (a domain).
pub type Theirs = fn(&str) -> bool;
/// The one word on how it went: how many sites are gone, or why not.
type Done = Arc<dyn Fn(Result<usize, String>) + Send + Sync>;

/// How many of `theirs` were there and are gone.
pub async fn forget(webview: &Webview, theirs: Theirs) -> Result<usize, String> {
    let (tx, went) = oneshot::channel();
    let tx = Mutex::new(Some(tx));
    let done: Done = Arc::new(move |result| {
        if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tx.send(result);
        }
    });
    webview.with_webview(move |webview| system::forget(&webview, theirs, done)).map_err(|error| error.to_string())?;
    match tokio::time::timeout(WITHIN, went).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("the webview went first".into()),
        Err(_) => Err("no answer".into()),
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ptr::NonNull;

    use objc2::{msg_send, rc::Retained, runtime::AnyObject, MainThreadMarker};
    use objc2_foundation::NSArray;
    use objc2_web_kit::{WKWebsiteDataRecord, WKWebsiteDataStore};
    use tauri::webview::PlatformWebview;

    use super::{Done, Theirs};

    pub fn forget(webview: &PlatformWebview, theirs: Theirs, done: Done) {
        let Some(main) = MainThreadMarker::new() else { return done(Err("not on the main thread".into())) };
        // SAFETY: a live WKWebView, on the main thread; both words are WebKit's public ones.
        let store: Retained<WKWebsiteDataStore> = unsafe {
            let webview: *mut AnyObject = webview.inner().cast();
            let configuration: Retained<AnyObject> = msg_send![webview, configuration];
            msg_send![&*configuration, websiteDataStore]
        };
        // SAFETY: on the main thread (the marker).
        let types = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(main) };
        let (removing, all) = (store.clone(), types.clone());
        let found = block2::RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
            // SAFETY: WebKit gives the block an array that lives as long as the call.
            let records = unsafe { records.as_ref() };
            // SAFETY: WebKit calls the block on the main thread.
            let chosen: Vec<Retained<WKWebsiteDataRecord>> = records.iter().filter(|record| theirs(&unsafe { record.displayName() }.to_string())).collect();
            let (count, done) = (chosen.len(), done.clone());
            let removed = block2::RcBlock::new(move || done(Ok(count)));
            // SAFETY: the same.
            unsafe { removing.removeDataOfTypes_forDataRecords_completionHandler(&all, &NSArray::from_retained_slice(&chosen), &removed) };
        });
        // SAFETY: on the main thread (the marker).
        unsafe { store.fetchDataRecordsOfTypes_completionHandler(&types, &found) };
    }
}

#[cfg(target_os = "linux")]
mod system {
    use gtk::gio::Cancellable;
    use tauri::webview::PlatformWebview;
    use webkit2gtk::{WebContextExt, WebViewExt, WebsiteData, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes};

    use super::{Done, Theirs};

    pub fn forget(webview: &PlatformWebview, theirs: Theirs, done: Done) {
        let Some(store) = webview.inner().context().and_then(|context| context.website_data_manager()) else { return done(Err("no data manager".into())) };
        let removing = store.clone();
        store.fetch(WebsiteDataTypes::ALL, None::<&Cancellable>, move |found| {
            let chosen: Vec<WebsiteData> = match found {
                Ok(found) => found.into_iter().filter(|site| site.name().is_some_and(|name| theirs(&name))).collect(),
                Err(error) => return done(Err(error.to_string())),
            };
            // WebKitGTK refuses an empty list, and then never answers.
            if chosen.is_empty() {
                return done(Ok(0));
            }
            let count = chosen.len();
            let sites: Vec<&WebsiteData> = chosen.iter().collect();
            removing.remove(WebsiteDataTypes::ALL, &sites, None::<&Cancellable>, move |removed| done(removed.map(|()| count).map_err(|error| error.to_string())));
        });
    }
}

/// WebView2 deletes cookies by their site, and a site's storage only all together: the profile's, where nobody else keeps
/// any (Linea's own page has none, nor the sheet but Google's).
#[cfg(windows)]
mod system {
    use std::collections::BTreeSet;

    use tauri::webview::PlatformWebview;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2CookieList, ICoreWebView2CookieManager, ICoreWebView2Profile2, ICoreWebView2_13, ICoreWebView2_2, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
    };
    use webview2_com::{ClearBrowsingDataCompletedHandler, GetCookiesCompletedHandler};
    use windows_core::{Interface, PCWSTR, PWSTR};

    use super::{Done, Theirs};

    pub fn forget(webview: &PlatformWebview, theirs: Theirs, done: Done) {
        let answer = done.clone();
        // SAFETY: WebView2's calls run on the webview's thread, where `with_webview` runs this, and so do its handlers.
        let asked = unsafe {
            (|| -> windows_core::Result<()> {
                let core = webview.controller().CoreWebView2()?;
                let profile: ICoreWebView2Profile2 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
                let cookies = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
                let deleting = cookies.clone();
                let found = GetCookiesCompletedHandler::create(Box::new(move |result: windows_core::Result<()>, list: Option<ICoreWebView2CookieList>| {
                    match result.and_then(|()| delete(&deleting, list, theirs)) {
                        Ok(sites) => clear_storage(&profile, sites, answer),
                        Err(error) => answer(Err(error.to_string())),
                    }
                    Ok(())
                }));
                cookies.GetCookies(PCWSTR::null(), &found)
            })()
        };
        if let Err(error) = asked {
            done(Err(error.to_string()));
        }
    }

    fn delete(cookies: &ICoreWebView2CookieManager, list: Option<ICoreWebView2CookieList>, theirs: Theirs) -> windows_core::Result<usize> {
        let Some(list) = list else { return Ok(0) };
        let mut sites = BTreeSet::new();
        // SAFETY: on the webview's thread; `Domain` hands over a string that `take_pwstr` frees.
        unsafe {
            let mut count = 0u32;
            list.Count(&mut count)?;
            for at in 0..count {
                let cookie = list.GetValueAtIndex(at)?;
                let mut site = PWSTR::null();
                cookie.Domain(&mut site)?;
                let site = webview2_com::take_pwstr(site);
                if theirs(&site) {
                    cookies.DeleteCookie(&cookie)?;
                    sites.insert(site);
                }
            }
        }
        Ok(sites.len())
    }

    fn clear_storage(profile: &ICoreWebView2Profile2, sites: usize, done: Done) {
        let answer = done.clone();
        let cleared = ClearBrowsingDataCompletedHandler::create(Box::new(move |result: windows_core::Result<()>| {
            answer(result.map(|()| sites).map_err(|error| error.to_string()));
            Ok(())
        }));
        // SAFETY: on the webview's thread, the cookies' handler's.
        if let Err(error) = unsafe { profile.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE, &cleared) } {
            done(Err(error.to_string()));
        }
    }
}
