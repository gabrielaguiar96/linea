//! Every size `main` had while it was on screen, since the app started, and when: `GET window`'s `seenSizes`. A look
//! from outside misses a size that lasts less than the time between two looks.
use std::sync::{Mutex, MutexGuard};

use tauri::Window;

use crate::window_size::Size;

/// Enough for an opening; a long run's drags stop being noted.
const KEPT: usize = 256;

static SEEN: Mutex<Vec<(u64, Size)>> = Mutex::new(Vec::new());

fn seen() -> MutexGuard<'static, Vec<(u64, Size)>> {
    SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The size `window` really has. On GTK its surface's: tao's own is only told by an event, after the window is
/// already on screen. On the main thread.
pub fn size(window: &Window) -> Option<Size> {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Some(surface) = window.gtk_window().ok().and_then(|window| window.window()) {
            return Some(Size { width: surface.width().into(), height: surface.height().into() });
        }
    }
    Some(window.inner_size().ok()?.to_logical::<f64>(window.scale_factor().ok()?).into())
}

/// `window` was just shown, or has another size. On the main thread.
pub fn note(window: &Window) {
    if window.label() != "main" || !window.is_visible().unwrap_or(false) {
        return;
    }
    let Some(size) = size(window) else { return };
    let mut seen = seen();
    if seen.len() < KEPT && seen.last().is_none_or(|(_, last)| !last.near(size)) {
        seen.push((crate::app_state::now_ms(), size));
    }
}

/// `[when (ms since 1970), width, height]`, in order.
pub fn list() -> Vec<(u64, f64, f64)> {
    seen().iter().map(|(at, size)| (*at, size.width.round(), size.height.round())).collect()
}
