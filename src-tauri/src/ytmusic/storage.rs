//! Where the page keeps what a site keeps: its cookies, the account's among them, its cache, the song it was left at.
use std::path::{Path, PathBuf};

use tauri::webview::WebviewBuilder;
use tauri::Wry;

/// The page keeps its things with the app's own (`settings::config_dir`). An app that was given a config of its own, as
/// every script that runs one does, never reaches the person's: on their computer it would be in their account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    /// The system's place for this app.
    Person,
    /// This folder, which goes with the config. (On macOS a page can be given no folder: it keeps nothing.)
    Apart(PathBuf),
    /// A store of the system's, by its id, which stays on the computer (`LINEA_YTMUSIC_STORED`). WebKit tells the
    /// system nothing of what a page that keeps nothing plays: the test of what it shows needs one that keeps.
    #[cfg(all(feature = "control", target_os = "macos"))]
    Stored([u8; 16]),
}

impl Storage {
    /// `config`: `$LINEA_CONFIG_DIR`.
    pub fn of(config: Option<&Path>) -> Self {
        config.map_or(Storage::Person, |dir| Storage::Apart(dir.join("youtube-music-page")))
    }

    /// The same place, kept by the system: another one for each config, and never the person's.
    #[cfg(all(feature = "control", target_os = "macos"))]
    pub fn stored(self) -> Self {
        use sha2::Digest;
        use std::os::unix::ffi::OsStrExt;
        match self {
            Storage::Apart(folder) => Storage::Stored(std::array::from_fn(|i| sha2::Sha256::digest(folder.as_os_str().as_bytes())[i])),
            other => other,
        }
    }

    pub fn give(&self, builder: WebviewBuilder<Wry>) -> WebviewBuilder<Wry> {
        match self {
            Storage::Person => builder,
            // Never `incognito` on Windows: a WebView2 like that tells the system nothing of what it plays.
            Storage::Apart(folder) => builder.incognito(cfg!(target_os = "macos")).data_directory(folder.clone()),
            #[cfg(all(feature = "control", target_os = "macos"))]
            Storage::Stored(id) => builder.profile_identifier(*id),
        }
    }
}

/// Where the live page says it keeps its things: its folder, its store, or that it keeps nothing. For the tests (`player page`).
#[cfg(feature = "control")]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kept {
    #[cfg_attr(windows, expect(dead_code, reason = "a page there always has a folder"))]
    Nowhere,
    /// `None`: the system's place, the person's.
    In(Option<PathBuf>),
    /// A store of the system's with an id: none of the person's has one.
    #[cfg(target_os = "macos")]
    Store,
}

#[cfg(all(feature = "control", target_os = "macos"))]
fn kept_by(page: &tauri::webview::PlatformWebview) -> Option<Kept> {
    // SAFETY: a live WKWebView, on the main thread; both words are WebKit's public ones.
    let (persists, id): (bool, Option<objc2::rc::Retained<objc2::runtime::AnyObject>>) = unsafe {
        let page: *mut objc2::runtime::AnyObject = page.inner().cast();
        let configuration: *mut objc2::runtime::AnyObject = objc2::msg_send![page, configuration];
        let store: *mut objc2::runtime::AnyObject = objc2::msg_send![configuration, websiteDataStore];
        (objc2::msg_send![store, isPersistent], objc2::msg_send![store, identifier])
    };
    Some(match id {
        Some(_) => Kept::Store,
        None if persists => Kept::In(None),
        None => Kept::Nowhere,
    })
}

#[cfg(all(feature = "control", target_os = "linux"))]
fn kept_by(page: &tauri::webview::PlatformWebview) -> Option<Kept> {
    use webkit2gtk::{WebViewExt, WebsiteDataManagerExt};
    let store = page.inner().website_data_manager()?;
    Some(if store.is_ephemeral() { Kept::Nowhere } else { Kept::In(store.base_data_directory().map(|folder| folder.as_str().into())) })
}

#[cfg(all(feature = "control", windows))]
fn kept_by(page: &tauri::webview::PlatformWebview) -> Option<Kept> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment7, ICoreWebView2_2};
    use windows_core::Interface;
    let mut folder = windows_core::PWSTR::null();
    // SAFETY: WebView2's own calls, on the webview's thread; it gives a string that `take_pwstr` frees.
    unsafe {
        let core = page.controller().CoreWebView2().ok()?.cast::<ICoreWebView2_2>().ok()?;
        core.Environment().ok()?.cast::<ICoreWebView2Environment7>().ok()?.UserDataFolder(&mut folder).ok()?;
    }
    Some(Kept::In(Some(webview2_com::take_pwstr(folder).into())))
}

#[cfg(feature = "control")]
pub fn kept(page: &tauri::Webview) -> Option<Kept> {
    let (tx, answer) = std::sync::mpsc::channel();
    page.with_webview(move |page| drop(tx.send(kept_by(&page)))).ok()?;
    answer.recv_timeout(std::time::Duration::from_secs(5)).ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "control", target_os = "macos"))]
    #[test]
    fn a_store_is_the_configs_own_and_the_person_has_none() {
        let of = |config: &str| Storage::of(Some(Path::new(config))).stored();
        assert!(matches!(of("/tmp/a-run"), Storage::Stored(_)));
        assert_eq!(of("/tmp/a-run"), of("/tmp/a-run"));
        assert_ne!(of("/tmp/a-run"), of("/tmp/another"));
        assert_eq!(Storage::of(None).stored(), Storage::Person);
    }

    #[test]
    fn an_app_with_a_config_of_its_own_never_reaches_the_persons_page() {
        assert_eq!(Storage::of(None), Storage::Person);
        assert_eq!(Storage::of(Some(Path::new("/tmp/a-run"))), Storage::Apart("/tmp/a-run/youtube-music-page".into()));
    }
}
