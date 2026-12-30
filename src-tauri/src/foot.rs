//! What is under the clip stays where it is on the screen as the window's top goes up for an ad (`window_size::ad_room`). A webview
//! draws its last picture from its own top left corner until it has one of its new size, and that corner has gone up with the
//! window's: for 1 to 6 frames all that Linea's page shows was that much higher, and the desktop showed under it (measured, Linux
//! and Windows). Each system has one way to it, on the main thread:
//! - Linux: the app draws the page's picture itself, and draws the late one lower (`ytmusic::native::lowers`);
//! - Windows: the browser draws straight to the screen, so what was there is held over it in a window of its own ([`still`]);
//! - macOS: nothing is done, and nobody measured whether it needs it.
use tauri::Window;

/// The window's top is about to go `up`, and it is `height` tall: both in Linea's own pixels.
pub fn stays(window: &Window, up: f64, height: f64) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        crate::ytmusic::native::lowers(up, height);
        if let Ok(window) = window.gtk_window() {
            window.queue_draw();
        }
    }
    #[cfg(windows)]
    {
        let _ = (up, height);
        if let Err(error) = still::shows(window) {
            tracing::warn!(%error, "what is under the clip is not held as the window grows for an ad");
            #[cfg(feature = "control")]
            crate::control::seen::note_foot(false);
        }
    }
    #[cfg(target_os = "macos")]
    let _ = (window, up, height);
}

/// The window did not go, or goes elsewhere.
pub fn lets_go() {
    #[cfg(target_os = "linux")]
    crate::ytmusic::native::lowers_no_more();
    #[cfg(windows)]
    still::goes();
}

/// The page says that it is painted at its new size. On Linux its picture itself says it, as it comes.
pub fn painted(window: &Window) -> tauri::Result<()> {
    #[cfg(windows)]
    {
        // What the page painted is on the screen some frames after it says so.
        for _ in 0..still::FRAMES {
            // SAFETY: it takes nothing, and only waits.
            unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
        }
        window.run_on_main_thread(still::goes)?;
    }
    let _ = window;
    Ok(())
}

/// The part of the window under the clip, as it is on the screen, in a window of its own right over it. It takes no press and no focus,
/// and goes by itself if nobody says that the page is painted.
#[cfg(windows)]
mod still {
    use std::cell::Cell;
    use std::io::Error;
    use std::ptr::{null, null_mut};
    use std::time::Duration;

    use tauri::{Manager, Window};
    use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
    use windows_sys::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, SRCCOPY};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetWindowLongPtrW, ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, SW_SHOWNOACTIVATE, ULW_OPAQUE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_sys::core::w;

    /// The screen's frames from the page's word to its picture.
    pub const FRAMES: u32 = 2;
    /// More than a page takes to be painted, on a busy computer too.
    const AT_MOST: Duration = Duration::from_secs(1);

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

    pub fn shows(window: &Window) -> tauri::Result<()> {
        goes();
        let (corner, size) = (window.inner_position()?, window.inner_size()?);
        let Some(top) = crate::ytmusic::seen_until(window) else { return Ok(()) };
        let (width, height) = (size.width as i32, size.height as i32 - top);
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
