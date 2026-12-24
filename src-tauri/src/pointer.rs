//! The person dragging the window's border, told apart from everything else that resizes it or presses the button:
//! the YouTube mode's window hugs its content only after they let go of the border (`src/player/modeWindow.ts`,
//! spec 10.1).
use std::sync::{Mutex, MutexGuard};

use tauri::{Window, WindowEvent};

/// `main`'s resizes, in the pixels tao gives: whether one of them was the person's since the last reading.
#[derive(Debug, Default)]
struct Resizes {
    /// The last size that came.
    last: Option<(u32, u32)>,
    /// The last size the program asked for (`window_size::resize_window`).
    program: Option<(u32, u32)>,
    dragged: bool,
}

/// Noted on the resize itself, so a drag that is over before the page reads (its events come late, or all at once
/// when the border is released) is still a drag.
static RESIZES: Mutex<Resizes> = Mutex::new(Resizes { last: None, program: None, dragged: false });

impl Resizes {
    /// A resize to `size` came, the button `pressed` or not. The button down makes it a drag only if the window
    /// really took another size, and not the one the program asked for: a click while the YouTube mode opens is
    /// just a click. One with the button up never erases a drag (its last size may come after the release).
    fn came(&mut self, size: (u32, u32), pressed: bool) {
        let near = |other: (u32, u32)| size.0.abs_diff(other.0) <= 2 && size.1.abs_diff(other.1) <= 2;
        let moved = self.last != Some(size) && !self.program.is_some_and(near);
        self.last = Some(size);
        self.dragged |= pressed && moved;
    }

    /// The program gives the window `size`: a drag from before it, in the regular window too, counts no more.
    fn asked(&mut self, size: (u32, u32)) {
        self.program = Some(size);
        self.dragged = false;
    }
}

fn resizes() -> MutexGuard<'static, Resizes> {
    RESIZES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The program is about to give `main` this size, in tao's pixels.
pub fn program_asks(size: tauri::PhysicalSize<u32>) {
    resizes().asked((size.width, size.height));
}

/// `on_window_event`: every resize of `main`.
pub fn note_resize(window: &Window, event: &WindowEvent) {
    if let (WindowEvent::Resized(size), "main") = (event, window.label()) {
        let pressed = pressed_now(window);
        resizes().came((size.width, size.height), pressed);
    }
}

/// Whether the person dragged the border since the last time this was asked. Only `window_now` asks.
pub fn take_drag() -> bool {
    let dragged = std::mem::take(&mut resizes().dragged);
    #[cfg(feature = "control")]
    if dragged {
        held::told();
    }
    dragged
}

/// The mouse button is down now. On the main thread, which GTK asks for.
pub fn pressed_now(window: &Window) -> bool {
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
pub fn tells_release(_window: &Window) -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn tells_release(window: &Window) -> bool {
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
    if !tells_release(window) {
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
    static TOLD: AtomicU32 = AtomicU32::new(0);
    /// The page reads on the resize it sees; it never does when the size did not change or outside the mode.
    const SEEN_WITHIN: Duration = Duration::from_secs(3);

    pub(super) fn down() -> bool {
        DOWN.load(Ordering::SeqCst)
    }

    pub(super) fn told() {
        TOLD.fetch_add(1, Ordering::SeqCst);
    }

    /// The drag was noted, and the page cannot read it yet: a test holds the resize it waits for (`control::hold`).
    fn noted() -> bool {
        crate::control::hold::held() && super::resizes().dragged
    }

    /// Holds the button while `resize` runs and until the page was told of the drag, or cannot be yet, then lets go.
    /// Whether there was one.
    pub fn during(resize: impl FnOnce() -> bool) -> bool {
        let before = TOLD.load(Ordering::SeqCst);
        DOWN.store(true, Ordering::SeqCst);
        let resized = resize();
        let start = Instant::now();
        let seen = || TOLD.load(Ordering::SeqCst) != before || noted();
        while resized && !seen() && start.elapsed() < SEEN_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
        }
        let seen = seen();
        DOWN.store(false, Ordering::SeqCst);
        resized && seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: (u32, u32) = (960, 480);

    /// The window at `OPEN`, a size the program gave.
    fn opened() -> Resizes {
        let mut window = Resizes::default();
        window.came((600, 600), false);
        window.asked(OPEN);
        window.came(OPEN, false);
        window
    }

    #[test]
    fn a_resize_with_the_button_down_is_a_drag_even_when_it_ends_with_the_button_up() {
        let mut window = opened();
        window.came((1000, 480), true);
        // The border was released; the drag's last size arrives after it, before the page reads.
        window.came((1040, 480), false);
        assert!(window.dragged);
    }

    #[test]
    fn a_click_while_the_program_resizes_the_window_is_no_drag() {
        let mut window = Resizes::default();
        window.came((600, 600), false);
        window.asked(OPEN);
        // The button is down while the program's own size lands, rounded by a fractional scale, and repeated.
        window.came((961, 480), true);
        window.came((961, 480), true);
        assert!(!window.dragged);
        // The same click held, and the border pulled: that is one.
        window.came((1000, 480), true);
        assert!(window.dragged);
    }

    #[test]
    fn a_resize_that_changes_nothing_is_no_drag() {
        let mut window = opened();
        window.came((1100, 600), false);
        window.came((1100, 600), true);
        assert!(!window.dragged);
    }

    #[test]
    fn a_drag_from_before_a_size_the_program_gives_is_forgotten() {
        let mut window = opened();
        window.came((1000, 480), true);
        window.asked(OPEN);
        assert!(!window.dragged);
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_held_drag_lets_go_when_the_page_was_told_or_the_resize_failed() {
        assert!(held::during(|| {
            assert!(held::down());
            held::told();
            true
        }));
        assert!(!held::down());
        assert!(!held::during(|| false));
        assert!(!held::down());
    }
}
