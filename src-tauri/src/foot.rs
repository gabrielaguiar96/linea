//! What is under the clip stays where it is on the screen as the window's top goes up for an ad, and down as it ends
//! (`window_size::ad_room`). The window and what Linea's page shows in it go by two processes, and one is seen before the other: all that is
//! under the clip was that much off for some frames, with the desktop at the window's foot (measured on the three systems,
//! `docs/spikes/video-imersivo.md`). Each system has one way to it, on the main thread:
//! - Linux: the page's last picture is late, for 1 to 6 frames, and the app draws the page itself: it draws the late one where it was
//!   (`ytmusic::native::lowers`);
//! - Windows: it is late too, but the browser draws straight to the screen: what was there is held over it in a window of its own ([`still`]);
//! - macOS: either may be the first one seen, by a frame: a picture of the page is held over it in a layer of the page's own ([`still`]).
use tauri::Window;

use crate::window_size::Frame;

/// The window is about to go from `before` to `after`; `unit` is a pixel of Linea's own in the space of both.
pub fn stays(window: &Window, before: &Frame, after: &Frame, unit: f64) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        crate::ytmusic::native::lowers((before.y - after.y) / unit, before.height.min(after.height) / unit);
        if let Ok(window) = window.gtk_window() {
            window.queue_draw();
        }
    }
    #[cfg(windows)]
    {
        let _ = unit;
        // What the window leaves is none of it.
        let left = (before.y + before.height - after.y - after.height).max(0.0).round() as i32;
        if let Err(error) = still::shows(window, left) {
            tracing::warn!(%error, "what is under the clip is not held as the window goes for an ad");
            #[cfg(feature = "control")]
            crate::control::seen::note_foot(false);
        }
    }
    // Its picture was asked for before (`taken`), and goes with the window (`gone`).
    #[cfg(target_os = "macos")]
    let _ = (window, before, after, unit);
}

/// Before the window goes from `before` to `after`: WebKit gives the page's picture some milliseconds after it is asked.
#[cfg(target_os = "macos")]
pub async fn taken(window: &Window, before: &Frame, after: &Frame, unit: f64) {
    // What the window leaves, over the clip and at its foot, is none of it.
    let over = (after.y - before.y).max(0.0) / unit;
    let left = (before.y + before.height - after.y - after.height).max(0.0) / unit;
    if let Err(error) = still::takes(window, over, left).await {
        tracing::warn!(%error, "what is under the clip is not held as the window goes for an ad");
        #[cfg(feature = "control")]
        crate::control::seen::note_foot(false);
    }
}

/// The window went, in this same turn of the main thread.
#[cfg(target_os = "macos")]
pub fn gone() {
    still::stays();
}

/// The window did not go, or goes elsewhere.
pub fn lets_go() {
    #[cfg(target_os = "linux")]
    crate::ytmusic::native::lowers_no_more();
    #[cfg(any(windows, target_os = "macos"))]
    still::goes();
}

/// The page says that it is painted at its new size. On Linux its picture itself says it, as it comes.
pub fn painted(window: &Window) -> tauri::Result<()> {
    on_the_screen();
    #[cfg(any(windows, target_os = "macos"))]
    window.run_on_main_thread(still::goes)?;
    let _ = window;
    Ok(())
}

/// What Linea's page has just said that it painted is on the screen as this ends, some of the screen's frames after the page's own two. Until
/// then the clip under it was seen gone for one of them on Windows (measured, 3 of 120 ends of an ad), or the desktop in its place (19 of
/// 240 songs that took the clip's; with the wait, 0 of 180 of each), and on a Mac too, for two (1 of 400).
pub fn on_the_screen() {
    #[cfg(windows)]
    for _ in 0..FRAMES {
        // SAFETY: it takes nothing, and only waits.
        unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
    }
    // Nothing public there says when a page's picture is on the screen.
    #[cfg(target_os = "macos")]
    std::thread::sleep(LATE);
}

/// The screen's frames from the page's word to its picture.
#[cfg(windows)]
const FRAMES: u32 = 2;

/// As long as three of the frames of a screen of 60 Hz: two were seen.
#[cfg(target_os = "macos")]
const LATE: std::time::Duration = std::time::Duration::from_millis(50);

/// More than a page takes to be painted, on a busy computer too.
#[cfg(any(windows, target_os = "macos"))]
const AT_MOST: std::time::Duration = std::time::Duration::from_secs(1);

/// The part of the window under the clip, as it is on the screen, in a window of its own right over it. It takes no press and no focus,
/// and goes by itself if nobody says that the page is painted.
#[cfg(windows)]
mod still {
    use std::cell::Cell;
    use std::io::Error;
    use std::ptr::{null, null_mut};

    use tauri::{Manager, Window};
    use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
    use windows_sys::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, SRCCOPY};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowLongPtrW, ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, SW_SHOWNOACTIVATE, ULW_OPAQUE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_sys::core::w;

    use super::AT_MOST;

    thread_local! {
        /// The one that is up, and its number.
        static UP: Cell<(HWND, u64)> = const { Cell::new((null_mut(), 0)) };
    }

    pub fn goes() {
        let (up, turn) = UP.get();
        if !up.is_null() {
            UP.set((null_mut(), turn));
            // SAFETY: a window of this thread's own; of one that is gone it only says so.
            unsafe { DestroyWindow(up) };
        }
    }

    /// All that the window has under the clip, but for its last `left` px.
    pub fn shows(window: &Window, left: i32) -> tauri::Result<()> {
        goes();
        let (corner, size) = (window.inner_position()?, window.inner_size()?);
        let Some(top) = crate::ytmusic::seen_until(window) else { return Ok(()) };
        let (width, height) = (size.width as i32, size.height as i32 - left - top);
        if top < 0 || width <= 0 || height <= 0 {
            return Ok(());
        }
        let up = pictured(window.hwnd()?.0.cast(), POINT { x: corner.x, y: corner.y + top }, SIZE { cx: width, cy: height })?;
        let turn = UP.get().1 + 1;
        UP.set((up, turn));
        #[cfg(feature = "control")]
        crate::control::seen::note_foot(true);
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(AT_MOST).await;
            let _ = app.run_on_main_thread(move || {
                if UP.get().1 == turn && !UP.get().0.is_null() {
                    tracing::warn!("the page never said that it is painted at the size an ad gave it");
                    goes();
                }
            });
        });
        Ok(())
    }

    /// A window of `main`'s, over it, with what the screen has there.
    fn pictured(main: HWND, at: POINT, size: SIZE) -> Result<HWND, Error> {
        // SAFETY: `main` is a live window of this thread, and all that is made here is let go here, but the window that is given back.
        unsafe {
            let over = GetWindowLongPtrW(main, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST;
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | over;
            let own = CreateWindowExW(style, w!("STATIC"), null(), WS_POPUP, at.x, at.y, size.cx, size.cy, main, null_mut(), null_mut(), null());
            if own.is_null() {
                return Err(Error::last_os_error());
            }
            let screen = GetDC(null_mut());
            let picture = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, size.cx, size.cy);
            let was = SelectObject(picture, bitmap);
            let drawn = BitBlt(picture, 0, 0, size.cx, size.cy, screen, at.x, at.y, SRCCOPY) != 0
                && UpdateLayeredWindow(own, screen, &at, &size, picture, &POINT { x: 0, y: 0 }, 0, null(), ULW_OPAQUE) != 0;
            let failed = Error::last_os_error();
            SelectObject(picture, was);
            DeleteObject(bitmap);
            DeleteDC(picture);
            ReleaseDC(null_mut(), screen);
            if !drawn {
                DestroyWindow(own);
                return Err(failed);
            }
            ShowWindow(own, SW_SHOWNOACTIVATE);
            Ok(own)
        }
    }
}

/// The part of Linea's page under the clip, as WebKit gives its picture, in a layer over all that the page draws there. A layer takes no
/// press, and it goes by itself if nobody says that the page is painted.
#[cfg(target_os = "macos")]
mod still {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use objc2::encode::{Encoding, RefEncode};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use tauri::{Manager, Window};
    use tokio::sync::oneshot;

    use super::AT_MOST;

    /// How long the window waits for the picture, which took WebKit from 50 to 90 ms on a Retina screen.
    const TAKES: Duration = Duration::from_millis(250);

    /// `--panel-radius` of `tokens.css`.
    const CORNER: f64 = 18.0;
    /// `kCALayerMinXMaxYCorner | kCALayerMaxXMaxYCorner`: the page's view counts from its top.
    const FOOT_CORNERS: usize = 4 | 8;

    struct Up {
        view: Retained<AnyObject>,
        /// Each layer of this module's own, and where it is on the screen, in AppKit's own space.
        layers: Vec<(Retained<AnyObject>, NSRect)>,
    }

    /// Core Graphics' own, only ever handed from one word of the system's to another.
    #[repr(C)]
    struct CGColor([u8; 0]);
    // SAFETY: the name that the system itself gives to what a CGColorRef points at.
    unsafe impl RefEncode for CGColor {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
    }

    thread_local! {
        static UP: RefCell<Option<Up>> = const { RefCell::new(None) };
        /// The number of the last one asked for, or let go: a picture that comes after it is of no use.
        static TURN: Cell<u64> = const { Cell::new(0) };
    }

    /// `does`, with nothing of it animated.
    fn at_once(does: impl FnOnce()) {
        // SAFETY: Core Animation's public words, on the main thread.
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction), setDisableActions: true];
            does();
            let _: () = msg_send![class!(CATransaction), commit];
        }
    }

    pub fn goes() {
        TURN.set(TURN.get() + 1);
        if let Some(up) = UP.take() {
            // SAFETY: a live view and the layers of this module's own, on the main thread.
            at_once(|| unsafe {
                let of: *mut AnyObject = msg_send![&*up.view, layer];
                let _: () = msg_send![of, setMask: std::ptr::null::<AnyObject>()];
                for (layer, _) in &up.layers {
                    let _: () = msg_send![&**layer, removeFromSuperlayer];
                }
            });
        }
    }

    /// All of it is again where it was on the screen, wherever the window is now.
    pub fn stays() {
        UP.with_borrow(|up| {
            let Some(up) = up else { return };
            // SAFETY: a live view in a window, and layers of its own, on the main thread.
            at_once(|| unsafe {
                let window: *mut AnyObject = msg_send![&*up.view, window];
                if window.is_null() {
                    return;
                }
                for (layer, at) in &up.layers {
                    let at: NSRect = msg_send![window, convertRectFromScreen: *at];
                    let at: NSRect = msg_send![&*up.view, convertRect: at, fromView: std::ptr::null::<AnyObject>()];
                    let at: NSRect = msg_send![&*up.view, convertRectToLayer: at];
                    let _: () = msg_send![&**layer, setFrame: at];
                }
            });
        });
    }

    /// From the end of this on, what the window has under the clip is held, and nothing is seen of its first `over` px nor of its last
    /// `left` ones, which it is about to leave.
    pub async fn takes(window: &Window, over: f64, left: f64) -> tauri::Result<()> {
        let main = window.clone();
        let taken = crate::ytmusic::on_main(window, move || {
            goes();
            let turn = TURN.get();
            let (tx, taken) = oneshot::channel();
            let scale = main.scale_factor()?;
            let size = main.inner_size()?.to_logical::<f64>(scale);
            let (Some(top), Some(linea)) = (crate::ytmusic::seen_until(&main), main.get_webview("main")) else { return Ok(None) };
            let top = f64::from(top) / scale;
            let part = |from: f64| NSRect::new(NSPoint::new(0.0, from), NSSize::new(size.width, (size.height - left - from).max(0.0)));
            let (kept, at) = (part(over), part(top));
            if top < 0.0 || kept.size.width < 1.0 || kept.size.height < 1.0 {
                return Ok(None);
            }
            linea.with_webview(move |webview| {
                // SAFETY: a live WKWebView, on the main thread, where WebKit calls the block too; all are its public words. The
                // view's own space begins at its top left.
                unsafe {
                    let Some(view) = Retained::retain(webview.inner().cast::<AnyObject>()) else { return };
                    if at.size.height < 1.0 {
                        let _ = tx.send(holds(&view, None, kept));
                        return;
                    }
                    let asks: Retained<AnyObject> = msg_send![class!(WKSnapshotConfiguration), new];
                    let _: () = msg_send![&*asks, setRect: at];
                    let (tx, of) = (Cell::new(Some(tx)), view.clone());
                    let given = block2::RcBlock::new(move |picture: *mut AnyObject, _error: *mut AnyObject| {
                        let up = turn == TURN.get() && !picture.is_null() && holds(&of, Some((picture, at)), kept);
                        if let Some(tx) = tx.take() {
                            let _ = tx.send(up);
                        }
                    });
                    let _: () = msg_send![&*view, takeSnapshotWithConfiguration: &*asks, completionHandler: &*given];
                }
            })?;
            Ok(Some((turn, taken)))
        })?;
        let Some((turn, taken)) = taken else { return Ok(()) };
        let up = tokio::time::timeout(TAKES, taken).await;
        if !matches!(up, Ok(Ok(true))) {
            window.run_on_main_thread(goes)?;
            return Err(std::io::Error::other("WebKit gave no picture of the page").into());
        }
        #[cfg(feature = "control")]
        crate::control::seen::note_foot(true);
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(AT_MOST).await;
            let _ = app.run_on_main_thread(move || {
                if TURN.get() == turn && UP.with_borrow(Option::is_some) {
                    tracing::warn!("the page never said that it is painted at the size an ad gave it");
                    goes();
                }
            });
        });
        Ok(())
    }

    /// Of `view` only the part `kept` is seen, and the picture of a part of it goes over that one. The foot of `kept` has the window's own
    /// corners: the page rounds only its own foot, and while what it draws is off that one is elsewhere.
    ///
    /// # Safety
    /// A live view and an NSImage, on the main thread.
    unsafe fn holds(view: &Retained<AnyObject>, picture: Option<(*mut AnyObject, NSRect)>, kept: NSRect) -> bool {
        let window: *mut AnyObject = msg_send![&**view, window];
        let over: *mut AnyObject = msg_send![&**view, layer];
        if window.is_null() || over.is_null() {
            return false;
        }
        let on_screen = |at: NSRect| -> NSRect {
            let at: NSRect = msg_send![&**view, convertRect: at, toView: std::ptr::null::<AnyObject>()];
            msg_send![window, convertRectToScreen: at]
        };
        let mask: Retained<AnyObject> = msg_send![class!(CALayer), layer];
        let mut layers = vec![(mask.clone(), on_screen(kept))];
        at_once(|| {
            let black: Retained<AnyObject> = msg_send![class!(NSColor), blackColor];
            let black: *mut CGColor = msg_send![&*black, CGColor];
            let _: () = msg_send![&*mask, setBackgroundColor: black];
            let _: () = msg_send![&*mask, setCornerRadius: CORNER];
            let _: () = msg_send![&*mask, setMaskedCorners: FOOT_CORNERS];
            if let Some((picture, at)) = picture {
                let scale: f64 = msg_send![window, backingScaleFactor];
                let whole: Retained<AnyObject> = msg_send![picture, layerContentsForContentsScale: scale];
                let layer: Retained<AnyObject> = msg_send![class!(CALayer), layer];
                // At the screen's own scale, or a Retina's would be of half its points, blurred.
                let _: () = msg_send![&*layer, setContentsScale: scale];
                let _: () = msg_send![&*layer, setContents: &*whole];
                // Over what WebKit itself has there.
                let _: () = msg_send![&*layer, setZPosition: 1.0_f64];
                let _: () = msg_send![over, addSublayer: &*layer];
                layers.push((layer, on_screen(at)));
            }
            // Each has its place before it is seen: with a mask of no size yet, all of the page was gone for a frame.
            UP.set(Some(Up { view: view.clone(), layers }));
            stays();
            let _: () = msg_send![over, setMask: &*mask];
        });
        true
    }
}
