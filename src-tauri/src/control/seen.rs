//! Every size `main` had while it was on screen, since the app started, and when: `GET window`'s `seenSizes`. A look
//! from outside misses a size that lasts less than the time between two looks. And its last places with the size it had at each,
//! `seenFrames`: a window that moves and changes its size by two calls has one of the two for a moment.
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use tauri::Window;

use crate::window_size::{window_frame, Size};

/// Enough for an opening; a long run's drags stop being noted.
const KEPT: usize = 256;

static SEEN: Mutex<Vec<(u64, Size)>> = Mutex::new(Vec::new());

fn seen() -> MutexGuard<'static, Vec<(u64, Size)>> {
    SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `window` was just shown, or has another size. On the main thread.
pub fn note(window: &Window) {
    if window.label() != "main" || !window.is_visible().unwrap_or(false) {
        return;
    }
    let Ok(size) = crate::window_size::inner(window) else { return };
    let mut seen = seen();
    if seen.len() < KEPT && seen.last().is_none_or(|(_, last)| !last.near(size)) {
        seen.push((crate::app_state::now_ms(), size));
    }
}

/// Enough for a few ways.
const FRAMES: usize = 64;

/// When, where its top left corner was, and its size.
type Seen = (u64, f64, f64, f64, f64);

static AT: Mutex<VecDeque<Seen>> = Mutex::new(VecDeque::new());

/// `window` has another place or size. On the main thread.
pub fn note_frame(window: &Window) {
    if window.label() != "main" {
        return;
    }
    let (Ok(frame), Ok(size)) = (window_frame(window), crate::window_size::inner(window)) else { return };
    let now = (frame.x.round(), frame.y.round(), size.width.round(), size.height.round());
    let mut at = AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if at.back().is_none_or(|&(_, x, y, width, height)| (x, y, width, height) != now) {
        if at.len() == FRAMES {
            at.pop_front();
        }
        at.push_back((crate::app_state::now_ms(), now.0, now.1, now.2, now.3));
    }
}

/// How often what is under the clip was looked at as the window's top went for an ad, or back, and how often it was not where it was on the
/// screen: on Linux at each time Linea's page is drawn until it has its new size, on Windows once, as what holds it is put up
/// (`crate::foot`).
static FEET: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// Nothing holds it on a Mac.
#[cfg(not(target_os = "macos"))]
pub fn note_foot(there: bool) {
    let mut feet = FEET.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *feet = (feet.0 + 1, feet.1 + u32::from(!there));
}

/// `[looked, bare]`, since the app started.
pub fn feet() -> (u32, u32) {
    *FEET.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `[when (ms since 1970), x, y, width, height]`, in order.
pub fn frames() -> Vec<Seen> {
    AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().copied().collect()
}

/// `[when (ms since 1970), width, height]`, in order.
pub fn list() -> Vec<(u64, f64, f64)> {
    seen().iter().map(|(at, size)| (*at, size.width.round(), size.height.round())).collect()
}
