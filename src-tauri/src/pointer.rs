//! Is the mouse button down? That is what tells the person dragging the window's border from a size the
//! program or the window manager gave: the YouTube mode's window hugs its content only after the person lets
//! go of the border (`src/player/fit.ts`, spec 10.1).
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Window, WindowEvent};

/// The last resize came with the button down. Read on the resize itself, so a drag that is over before the page
/// asks (its events come late, or all at once when the border is released) is still a drag: the first question
/// after it says so, and the next one says the button is up.
static RESIZED_PRESSED: AtomicBool = AtomicBool::new(false);

/// The button now, or at the last resize when nobody asked since.
fn answer(now: bool, resized: &AtomicBool) -> bool {
    resized.swap(false, Ordering::SeqCst) || now
}

/// `on_window_event`: every resize of `main` notes whether the button was down.
pub fn note_resize(window: &Window, event: &WindowEvent) {
    if window.label() == "main" && matches!(event, WindowEvent::Resized(_)) {
        RESIZED_PRESSED.store(pressed_now(window), Ordering::SeqCst);
    }
}

/// The page asks while it follows a resize. A plain (not async) command: it runs on the main thread, which
/// GTK asks for.
#[tauri::command]
pub fn pointer_pressed(window: Window) -> bool {
    #[cfg(feature = "control")]
    held::asked();
    answer(pressed_now(&window), &RESIZED_PRESSED)
}

fn pressed_now(window: &Window) -> bool {
    #[cfg(feature = "control")]
    if held::down() {
        return true;
    }
    button_down(window)
}

/// macOS: AppKit's own answer, for every button of the mouse; bit 0 is the left one.
#[cfg(target_os = "macos")]
fn button_down(_window: &Window) -> bool {
    objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0
}

/// Windows: the physical buttons. `VK_LBUTTON` is the left one even when the person swapped them, and the
/// border is dragged with the primary one, so either counts.
#[cfg(windows)]
fn button_down(_window: &Window) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    // The sign bit: down now.
    // SAFETY: it only reads the keyboard and mouse state.
    [VK_LBUTTON, VK_RBUTTON].iter().any(|key| unsafe { GetAsyncKeyState(i32::from(*key)) } < 0)
}

/// Linux: the pointer's state from X11, right even while the window manager holds the pointer for the
/// resize. Wayland tells a window nothing about the pointer during it, and what GDK last knew may stay
/// "down" for good: there it is `false`, and the window keeps the size the person gave it.
#[cfg(target_os = "linux")]
fn button_down(window: &Window) -> bool {
    use gtk::gdk;
    use gtk::prelude::{ObjectExt, SeatExt, WidgetExt};
    let Ok(gtk_window) = window.gtk_window() else { return false };
    let Some(surface) = gtk_window.window() else { return false };
    let display = surface.display();
    if display.type_().name() == "GdkWaylandDisplay" {
        return false;
    }
    let Some(pointer) = display.default_seat().and_then(|seat| seat.pointer()) else { return false };
    let (_, _, _, state) = surface.device_position(&pointer);
    state.contains(gdk::ModifierType::BUTTON1_MASK)
}

/// The control CLI's `window --drag`: the button counts as down, with no input made up.
#[cfg(feature = "control")]
pub mod held {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    static DOWN: AtomicBool = AtomicBool::new(false);
    static ASKED: AtomicU32 = AtomicU32::new(0);
    /// The page asks on the resize it sees; it never comes when the size did not change or outside the mode.
    const SEEN_WITHIN: Duration = Duration::from_secs(3);

    pub(super) fn down() -> bool {
        DOWN.load(Ordering::SeqCst)
    }

    pub(super) fn asked() {
        ASKED.fetch_add(1, Ordering::SeqCst);
    }

    /// Holds the button while `resize` runs and until the page has asked about it, then lets go. Whether the
    /// page did.
    pub fn during(resize: impl FnOnce() -> bool) -> bool {
        let before = ASKED.load(Ordering::SeqCst);
        DOWN.store(true, Ordering::SeqCst);
        let resized = resize();
        let start = Instant::now();
        while resized && ASKED.load(Ordering::SeqCst) == before && start.elapsed() < SEEN_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
        }
        let seen = ASKED.load(Ordering::SeqCst) != before;
        DOWN.store(false, Ordering::SeqCst);
        resized && seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_over_before_the_question_is_still_told_once() {
        let resized = AtomicBool::new(true);
        assert!(answer(false, &resized));
        // The next question: the button is up.
        assert!(!answer(false, &resized));
    }

    #[test]
    fn a_button_down_is_told_every_time() {
        let resized = AtomicBool::new(false);
        assert!(answer(true, &resized));
        assert!(answer(true, &resized));
        assert!(!answer(false, &resized));
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_held_drag_lets_go_when_the_page_asked_or_the_resize_failed() {
        assert!(held::during(|| {
            assert!(held::down());
            held::asked();
            true
        }));
        assert!(!held::down());
        assert!(!held::during(|| false));
        assert!(!held::down());
    }
}
