//! The end of the page's own process, as each system says it (memory ran out, a crash): the page is gone at once, with no
//! wait for it to go unanswered. A process that only hangs says nothing: that one is the driver's to count.
use tauri::Webview;

/// `ended` runs when `page`'s process is gone. (macOS tells the app, for all its webviews: `Engine::ended`.)
#[cfg(target_os = "macos")]
pub fn watch(_page: &Webview, _ended: impl Fn() + Send + 'static) -> tauri::Result<()> {
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn watch(page: &Webview, ended: impl Fn() + Send + 'static) -> tauri::Result<()> {
    use webkit2gtk::WebViewExt;
    page.with_webview(move |page| {
        page.inner().connect_web_process_terminated(move |_, _| ended());
    })
}

#[cfg(windows)]
pub fn watch(page: &Webview, ended: impl Fn() + Send + 'static) -> tauri::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2ProcessFailedEventArgs, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED};
    page.with_webview(move |page| {
        let handler = webview2_com::ProcessFailedEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2ProcessFailedEventArgs>| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = Default::default();
            // SAFETY: WebView2's own arguments, on the webview's thread. The other kinds are of a frame, of a helper that
            // comes back by itself, or of a page that only hangs.
            unsafe { args.ProcessFailedKind(&mut kind) }?;
            if [COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED].contains(&kind) {
                ended();
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
        let added = unsafe { page.controller().CoreWebView2().and_then(|core| core.add_ProcessFailed(&handler, &mut token)) };
        if let Err(error) = added {
            tracing::warn!(%error, "the page's process is not watched: its end shows as a page that does not answer");
        }
    })
}

/// `nothing` runs if `page` has no document and none is on its way: its first load failed, with no network say, and WebKit
/// tells that to nobody but the webview's own delegate, which is wry's.
#[cfg(target_os = "macos")]
pub fn when_nothing_comes(page: &Webview, nothing: impl FnOnce() + Send + 'static) -> tauri::Result<()> {
    page.with_webview(|page| {
        // SAFETY: a live WKWebView, on the main thread, and two of its public properties.
        let failed = unsafe {
            let page: *mut objc2::runtime::AnyObject = page.inner().cast();
            let loading: bool = objc2::msg_send![page, isLoading];
            let url: *mut objc2::runtime::AnyObject = objc2::msg_send![page, URL];
            !loading && url.is_null()
        };
        if failed {
            nothing();
        }
    })
}

/// The page is over, whatever it is doing: closing alone leaves the process of a page that hangs running for good, a core
/// of the machine with it (macOS), or sounding on for a while (WebKitGTK).
#[cfg(target_os = "macos")]
pub fn end(page: &Webview) -> tauri::Result<()> {
    page.with_webview(|page| {
        // SAFETY: a live WKWebView, on the main thread. The word is WebKit's own, so it is asked for first.
        unsafe {
            let page: *mut objc2::runtime::AnyObject = page.inner().cast();
            let end = objc2::sel!(_killWebContentProcess);
            let knows: bool = objc2::msg_send![page, respondsToSelector: end];
            if knows {
                let () = objc2::msg_send![page, _killWebContentProcess];
            }
        }
    })
}

#[cfg(target_os = "linux")]
pub fn end(page: &Webview) -> tauri::Result<()> {
    use webkit2gtk::WebViewExt;
    page.with_webview(|page| page.inner().terminate_web_process())
}

/// The page's process dies, as when the system takes it: the tests' `player crash`.
#[cfg(all(feature = "control", target_os = "linux"))]
pub fn crash(page: &Webview) -> tauri::Result<()> {
    end(page)
}

/// Killed as the system does: WebKit tells nobody of a process that the app itself asked it to end.
#[cfg(all(feature = "control", target_os = "macos"))]
pub fn crash(page: &Webview) -> tauri::Result<()> {
    page.with_webview(|page| {
        // SAFETY: WebKit's own word for the process of a live WKWebView, on the main thread.
        let process: i32 = unsafe {
            let page: *mut objc2::runtime::AnyObject = page.inner().cast();
            objc2::msg_send![page, _webProcessIdentifier]
        };
        if process > 0 {
            let _ = std::process::Command::new("kill").args(["-9", &process.to_string()]).status();
        }
    })
}

#[cfg(all(feature = "control", windows))]
pub fn crash(page: &Webview) -> tauri::Result<()> {
    page.with_webview(|page| {
        let handler = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
        let asked = unsafe {
            page.controller().CoreWebView2().and_then(|core| core.CallDevToolsProtocolMethod(windows_core::w!("Page.crash"), windows_core::w!("{}"), &handler))
        };
        if let Err(error) = asked {
            tracing::warn!(%error, "the page did not crash");
        }
    })
}

/// Whether the system hears `page`, as its engine says it: a song can go on, by its own clock, with no sound at all.
/// `None` where nobody says.
#[cfg(feature = "control")]
pub fn audible(page: &Webview) -> Option<bool> {
    let (tx, answer) = std::sync::mpsc::channel();
    page.with_webview(move |page| {
        let _ = tx.send(is_audible(&page));
    })
    .ok()?;
    answer.recv_timeout(std::time::Duration::from_secs(2)).ok()?
}

#[cfg(all(feature = "control", target_os = "macos"))]
fn is_audible(page: &tauri::webview::PlatformWebview) -> Option<bool> {
    // SAFETY: a live WKWebView, on the main thread. The word is WebKit's own, so it is asked for first.
    unsafe {
        let page: *mut objc2::runtime::AnyObject = page.inner().cast();
        let knows: bool = objc2::msg_send![page, respondsToSelector: objc2::sel!(_isPlayingAudio)];
        knows.then(|| objc2::msg_send![page, _isPlayingAudio])
    }
}

#[cfg(all(feature = "control", target_os = "linux"))]
fn is_audible(page: &tauri::webview::PlatformWebview) -> Option<bool> {
    use webkit2gtk::WebViewExt;
    Some(page.inner().is_playing_audio())
}

#[cfg(all(feature = "control", windows))]
fn is_audible(page: &tauri::webview::PlatformWebview) -> Option<bool> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;
    let mut playing = Default::default();
    // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
    unsafe { page.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_8>()).and_then(|core| core.IsDocumentPlayingAudio(&mut playing)) }.ok()?;
    Some(playing.as_bool())
}
