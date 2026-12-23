//! Is the mouse button down? That is what tells the person dragging the window's border from a size the
//! program or the window manager gave: the YouTube mode's window hugs its content only after the person lets
//! go of the border (`src/player/fit.ts`, spec 10.1).
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Window, WindowEvent};

/// The one owner of "the person dragged the border since the last question". Read on the resize itself, so a drag
/// that is over before the page asks (its events come late, or all at once when the border is released) is still
/// a drag: the first question after it says so, and the next one says the button is up. A resize with the
/// button up never erases it (the last one of a drag may come after the release); a size the program gives does
/// ([`forget_drag`]), and entering the YouTube mode is one.
static DRAGGED: AtomicBool = AtomicBool::new(false);

/// The button now, or at any resize since the last question.
fn answer(now: bool, dragged: &AtomicBool) -> bool {
    dragged.swap(false, Ordering::SeqCst) || now
}

/// A resize came, the button `pressed` or not.
fn note(pressed: bool, dragged: &AtomicBool) {
    dragged.fetch_or(pressed, Ordering::SeqCst);
}

/// The program is about to give the window a size (`window_size::resize_window`): a drag from before it, in the
/// regular window too, is not one to answer any more.
pub fn forget_drag() {
    DRAGGED.store(false, Ordering::SeqCst);
}

/// `on_window_event`: every resize of `main` notes whether the button was down.
pub fn note_resize(window: &Window, event: &WindowEvent) {
    if window.label() == "main" && matches!(event, WindowEvent::Resized(_)) {
        note(pressed_now(window), &DRAGGED);
    }
}

/// The page asks while it follows a resize. A plain (not async) command: it runs on the main thread, which
/// GTK asks for.
#[tauri::command]
pub fn pointer_pressed(window: Window) -> bool {
    #[cfg(feature = "control")]
    held::asked();
    answer(pressed_now(&window), &DRAGGED)
}

fn pressed_now(window: &Window) -> bool {
    #[cfg(feature = "control")]
    if held::down() {
        return true;
    }
    // The person's own clicks, somewhere else on their Mac, are no drag of a test's window.
    !crate::window::out_of_sight() && button_down(window)
}

/// The system tells when the person lets go of the border: everywhere but on Wayland, where the window cannot
/// follow its content and the YouTube mode has a taller minimum (`playerMinSize`, `src/player/layout.ts`).
#[cfg(not(target_os = "linux"))]
pub fn told(_window: &Window) -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn told(window: &Window) -> bool {
    use gtk::prelude::{ObjectExt, WidgetExt};
    window.gtk_window().ok().and_then(|gtk_window| gtk_window.window()).is_none_or(|surface| surface.display().type_().name() != "GdkWaylandDisplay")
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
    use gtk::prelude::{SeatExt, WidgetExt};
    if !told(window) {
        return false;
    }
    let Ok(gtk_window) = window.gtk_window() else { return false };
    let Some(surface) = gtk_window.window() else { return false };
    let Some(pointer) = surface.display().default_seat().and_then(|seat| seat.pointer()) else { return false };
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

    #[test]
    fn a_late_resize_with_the_button_up_never_erases_the_drag() {
        let dragged = AtomicBool::new(false);
        note(true, &dragged);
        // The border was released; the drag's last size arrives after it, before the page asks.
        note(false, &dragged);
        assert!(answer(false, &dragged));
        assert!(!answer(false, &dragged));
    }

    #[test]
    fn a_drag_from_before_a_size_the_program_gives_is_forgotten() {
        note(true, &DRAGGED);
        forget_drag();
        assert!(!answer(false, &DRAGGED));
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
