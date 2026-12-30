//! Who is over whom in the window: Linea's own page and the YouTube Music page are two webviews side by side in it, and
//! `place::is_under` says which goes over the other. Each system has one way to do it (docs/spikes/video-imersivo.md).
use tauri::Webview;

/// `webview` goes over all the others of its window: what is drawn, and what gets the presses.
#[cfg(target_os = "macos")]
pub fn raise(webview: &Webview) -> tauri::Result<()> {
    use objc2::{msg_send, runtime::AnyObject};
    webview.with_webview(|webview| {
        let view = webview.inner().cast::<AnyObject>();
        // SAFETY: a live WKWebView, on the main thread; put again in the superview it has, it only changes places there.
        // NSWindowAbove is 1: over all the others, with none named.
        unsafe {
            let parent: *mut AnyObject = msg_send![view, superview];
            let _: () = msg_send![parent, addSubview: view, positioned: 1isize, relativeTo: std::ptr::null_mut::<AnyObject>()];
        }
    })
}

/// And Tauri's border, a window of its own, goes back over it: the video, or Linea's page, reaches the window's edge.
#[cfg(windows)]
pub fn raise(webview: &Webview) -> tauri::Result<()> {
    crate::pointer::border::raise_under(webview)
}

/// Its own window, by which the pointer goes; the container draws by the windows' order (`native::draws_in_order`).
#[cfg(target_os = "linux")]
pub fn raise(webview: &Webview) -> tauri::Result<()> {
    use gtk::prelude::WidgetExt;
    webview.with_webview(|webview| {
        let view = webview.inner();
        if let Some(own) = view.window() {
            own.raise();
        }
        // All of the window: what is over what changed.
        if let Some(top) = view.toplevel() {
            top.queue_draw();
        }
    })
}

/// What the tests ask of the system itself, with no click and no key: whose a point of the window is, and the keyboard.
#[cfg(feature = "control")]
pub mod asked {
    use tauri::{AppHandle, Manager, Webview};

    /// `linea`, `page`, on Windows the window's `border`, or `other`, at a point of the window in Linea's own pixels.
    pub fn under(app: &AppHandle, at: (f64, f64)) -> Option<&'static str> {
        let (linea, page) = (app.get_webview("main")?, super::super::page(app));
        super::super::on_main(&linea.window(), move || Ok(system::under(&linea, page.as_ref(), at))).ok()
    }

    /// Whose the keyboard is, of the two.
    pub fn keyboard(app: &AppHandle) -> Option<&'static str> {
        let (linea, page) = (app.get_webview("main")?, super::super::page(app));
        super::super::on_main(&linea.window(), move || Ok(system::keyboard(&linea, page.as_ref()))).ok()
    }

    /// `reads` of the webview, asked on the main thread, where it is answered at once.
    fn of<T: Send + 'static>(webview: &Webview, reads: impl FnOnce(tauri::webview::PlatformWebview) -> T + Send + 'static) -> Option<T> {
        let (tx, said) = std::sync::mpsc::channel();
        webview.with_webview(move |webview| drop(tx.send(reads(webview)))).ok()?;
        said.recv_timeout(std::time::Duration::from_secs(1)).ok()
    }

    #[cfg(target_os = "macos")]
    mod system {
        use objc2::{msg_send, runtime::AnyObject, sel};
        use objc2_foundation::{NSPoint, NSRect};
        use tauri::Webview;

        fn view_of(webview: &Webview) -> usize {
            super::of(webview, |webview| webview.inner() as usize).unwrap_or(0)
        }

        /// The one of the two that `view` is in.
        ///
        /// # Safety
        /// A live responder, or nil, on the main thread.
        unsafe fn whose(mut view: *mut AnyObject, linea: usize, page: usize) -> &'static str {
            while !view.is_null() {
                if view as usize == linea {
                    return "linea";
                }
                if view as usize == page {
                    return "page";
                }
                let is_view: bool = msg_send![view, respondsToSelector: sel!(superview)];
                view = if is_view { msg_send![view, superview] } else { std::ptr::null_mut() };
            }
            "other"
        }

        pub fn under(linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> &'static str {
            let (linea, page) = (view_of(linea), page.map_or(0, view_of));
            // SAFETY: Linea's view and its window are alive on the main thread, where this runs.
            unsafe {
                let window: *mut AnyObject = msg_send![linea as *mut AnyObject, window];
                let content: *mut AnyObject = msg_send![window, contentView];
                let frame: NSRect = msg_send![content, frame];
                whose(msg_send![content, hitTest: NSPoint::new(at.0, frame.size.height - at.1)], linea, page)
            }
        }

        pub fn keyboard(linea: &Webview, page: Option<&Webview>) -> &'static str {
            let (linea, page) = (view_of(linea), page.map_or(0, view_of));
            // SAFETY: as in `under`.
            unsafe {
                let window: *mut AnyObject = msg_send![linea as *mut AnyObject, window];
                whose(msg_send![window, firstResponder], linea, page)
            }
        }
    }

    #[cfg(windows)]
    mod system {
        use tauri::Webview;
        use windows_sys::Win32::Foundation::{HWND, POINT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, IsChild, WindowFromPoint, GUITHREADINFO};

        use crate::pointer::border;

        fn whose(found: HWND, linea: &Webview, page: Option<&Webview>) -> &'static str {
            let within = |of: isize| of != 0 && (found as isize == of || unsafe { IsChild(of as HWND, found) } != 0);
            let own = |webview| super::of(webview, |webview| border::window_of(&webview)).unwrap_or(0);
            if page.is_some_and(|page| within(own(page))) {
                "page"
            } else if within(own(linea)) {
                "linea"
            } else {
                "other"
            }
        }

        pub fn under(linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> &'static str {
            let window = linea.window();
            let (Ok(origin), Ok(scale), Ok(main)) = (window.inner_position(), window.scale_factor(), window.hwnd()) else { return "other" };
            // SAFETY: only asks.
            let found = unsafe { WindowFromPoint(POINT { x: origin.x + (at.0 * scale) as i32, y: origin.y + (at.1 * scale) as i32 }) };
            if !found.is_null() && found == border::over(main.0) { "border" } else { whose(found, linea, page) }
        }

        pub fn keyboard(linea: &Webview, page: Option<&Webview>) -> &'static str {
            let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            // SAFETY: only asks, of whatever thread is in front.
            unsafe { GetGUIThreadInfo(0, &mut info) };
            whose(info.hwndFocus, linea, page)
        }
    }

    #[cfg(target_os = "linux")]
    mod system {
        use gtk::prelude::WidgetExt;
        use tauri::Webview;

        /// Where the webview's window is among the others, from the top one down, if it holds the point: the order X11 gives the pointer by.
        fn place(webview: &Webview, at: (f64, f64)) -> Option<usize> {
            super::of(webview, move |webview| {
                let own = webview.inner().window()?;
                let (x, y) = own.position();
                let holds = at.0 >= f64::from(x) && at.1 >= f64::from(y) && at.0 < f64::from(x + own.width()) && at.1 < f64::from(y + own.height());
                own.parent()?.children().iter().position(|one| holds && one == &own)
            })?
        }

        pub fn under(linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> &'static str {
            match (place(linea, at), page.and_then(|page| place(page, at))) {
                (Some(linea), Some(page)) if page < linea => "page",
                (None, Some(_)) => "page",
                (Some(_), _) => "linea",
                (None, None) => "other",
            }
        }

        pub fn keyboard(linea: &Webview, page: Option<&Webview>) -> &'static str {
            let has = |webview: &Webview| super::of(webview, |webview| webview.inner().is_focus()).unwrap_or(false);
            if has(linea) {
                "linea"
            } else if page.is_some_and(has) {
                "page"
            } else {
                "other"
            }
        }
    }
}
