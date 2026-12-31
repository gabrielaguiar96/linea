//! The person's drag of the window's border, the only thing that chooses a size: the YouTube mode's window hugs its
//! content and remembers its size, and the locked bar is left, once a drag is over (`src/player/modeWindow.ts`, spec
//! 10.1). Each system says itself that its border is being dragged ([`border`]). A size the program gives, another
//! screen or scale, a window maximized or tiled, and one dragged back out of that by its top bar are no drag.
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{Window, WindowEvent};

use crate::window_size::{Size, sizeless};

/// A drag of the border, in the page's own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Drag {
    /// The window's size just before it.
    from: Size,
    /// The border was let go, and the last size has come.
    over: bool,
}

impl Drag {
    /// The border is in the person's hand.
    pub fn goes_on(self) -> bool {
        !self.over
    }
}

/// How long with no other size, the border let go, before a drag is over: its last size may come after the release.
const SETTLED: Duration = Duration::from_millis(150);

/// `main`'s sizes, in the page's own pixels, where another scale is no other size.
#[derive(Debug)]
struct Sizes {
    last: Option<Size>,
    /// When the last one came.
    at: Option<Instant>,
    /// The size the program asked for, until the window has one: hidden, GTK takes it only when it is shown.
    coming: Option<Size>,
    /// Kept once over, so any reading may tell it, until the window has a size that is not this drag's.
    drag: Option<Drag>,
    /// The window is minimized on Windows, where it has no size at all.
    minimized: bool,
}

/// Noted on the resize itself: a whole drag may come before the page reads.
static SIZES: Mutex<Sizes> = Mutex::new(Sizes { last: None, at: None, coming: None, drag: None, minimized: false });

impl Sizes {
    /// The window has `size` (`None`, it is minimized on Windows), its border `held` or not. The size to give it once
    /// it is back, when it was asked for meanwhile.
    fn came(&mut self, size: Option<Size>, held: bool, now: Instant) -> Option<Size> {
        let Some(size) = size else {
            self.minimized = true;
            return None;
        };
        let restored = std::mem::take(&mut self.minimized);
        if let Some(coming) = self.coming.filter(|coming| restored && !coming.near(size)) {
            self.last = Some(size);
            return Some(coming);
        }
        if self.last == Some(size) {
            return None;
        }
        let programs = self.coming.take().is_some_and(|coming| coming.near(size));
        if held && !programs {
            if self.drag.is_none_or(|drag| drag.over) {
                self.drag = Some(Drag { from: self.last.unwrap_or(size), over: false });
            }
        } else if self.drag.is_some_and(|drag| drag.over) {
            self.drag = None;
        }
        self.last = Some(size);
        self.at = Some(now);
        None
    }

    /// The program gives the window, now at `from`, the size `to`: a drag from before it counts no more.
    fn asked(&mut self, from: Size, to: Size) {
        self.last = Some(from);
        self.drag = None;
        self.coming = (!from.near(to)).then_some(to);
    }

    /// A size came by the border's drag since `before`: one the program gave may still land with the border held.
    #[cfg(feature = "control")]
    fn dragged_since(&self, before: Option<Instant>) -> bool {
        self.at != before && self.drag.is_some_and(|drag| !drag.over)
    }

    /// The drag as it is now, its border still `held` or not.
    fn drag(&mut self, held: bool, now: Instant) -> Option<Drag> {
        let settled = self.at.is_none_or(|at| now.saturating_duration_since(at) >= SETTLED);
        let drag = self.drag.as_mut()?;
        drag.over |= settled && !held;
        Some(*drag)
    }
}

fn sizes() -> MutexGuard<'static, Sizes> {
    SIZES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The program is about to give `main`, now at `from`, the size `to`.
pub fn program_asks(from: Size, to: Size) {
    sizes().asked(from, to);
}

/// The size the program asked for that `main` does not have yet.
pub fn coming() -> Option<Size> {
    sizes().coming
}

/// The last size `main` had: a minimized window has none on Windows.
pub fn last_size() -> Option<Size> {
    sizes().last
}

/// The drag of `main`'s border: going on, or the last one until another size comes. On the main thread, for GTK.
pub fn drag(window: &Window) -> Option<Drag> {
    // Wayland does not tell of the release: there a pause is the end, and what follows it another drag.
    let held = tells_release(window) && held(window);
    sizes().drag(held, Instant::now())
}

/// `on_window_event`: every size of `main`.
pub fn note_resize(window: &Window, event: &WindowEvent) {
    let (WindowEvent::Resized(size), "main") = (event, window.label()) else { return };
    let Ok(scale) = window.scale_factor() else { return };
    let size = (!sizeless(window)).then(|| size.to_logical::<f64>(scale).into());
    let held = held(window);
    // Not in the `if`: the lock is let go before the window is asked, which may tell of its size at once.
    let again = sizes().came(size, held, Instant::now());
    if let Some(size) = again {
        let _ = window.set_size(tauri::LogicalSize::from(size));
    }
}

fn held(window: &Window) -> bool {
    #[cfg(feature = "control")]
    if held::down() {
        return true;
    }
    border::held(window)
}

/// `main` was just built.
pub fn watch(main: &tauri::WebviewWindow) {
    if let Err(error) = border::watch(main) {
        tracing::warn!(%error, "the border is not watched: no drag of it counts");
    }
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

/// macOS: AppKit's live resize, with the left button down. A zoom and any animated resize are live resizes to it too
/// (measured), with the button up.
#[cfg(target_os = "macos")]
mod border {
    use objc2_app_kit::{NSEvent, NSWindow};

    pub fn watch(_main: &tauri::WebviewWindow) -> tauri::Result<()> {
        Ok(())
    }

    pub fn held(window: &tauri::Window) -> bool {
        let Ok(ns_window) = window.ns_window() else { return false };
        // SAFETY: the window's own NSWindow, alive as long as it; events and plain commands are on the main thread.
        let live = unsafe { &*ns_window.cast::<NSWindow>() }.inLiveResize();
        live && NSEvent::pressedMouseButtons() & 1 != 0
    }
}

/// Windows: `WM_SIZING` comes only while the person drags the border (moving the window sends `WM_MOVING`), before each
/// size, and `WM_EXITSIZEMOVE` when they let go.
#[cfg(windows)]
pub mod border {
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::core::w;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, SetWindowPos, HWND_TOP, SIZE_MINIMIZED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_SHOWWINDOW, WM_SIZE, WM_SIZING};

    static SIZING: AtomicBool = AtomicBool::new(false);

    pub fn watch(main: &tauri::WebviewWindow) -> tauri::Result<()> {
        // Tauri gives its undecorated border only to a webview that is the whole of its window; asked again, to any.
        main.set_resizable(true)?;
        // SAFETY: `main`'s own handle, on the thread that made it; the procedure lives as long as the app.
        if unsafe { SetWindowSubclass(main.hwnd()?.0, Some(procedure), 1, 0) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }

    pub fn held(_window: &tauri::Window) -> bool {
        SIZING.load(Ordering::SeqCst)
    }

    /// Tauri's border, a window of its own over the webviews; null when there is none.
    pub fn over(main: HWND) -> HWND {
        // SAFETY: a live handle, and names that live as long as the app.
        unsafe { FindWindowExW(main, std::ptr::null_mut(), w!("TAURI_DRAG_RESIZE_BORDERS"), std::ptr::null()) }
    }

    /// The window a webview is in, one of the main window's own; 0 if it does not say.
    pub fn window_of(webview: &tauri::webview::PlatformWebview) -> isize {
        let mut own = Default::default();
        // SAFETY: the webview's own controller, on its thread.
        match unsafe { webview.controller().ParentWindow(&mut own) } {
            Ok(()) => own.0 as isize,
            Err(_) => 0,
        }
    }

    /// `webview` at this point of the window, at once: asked of the webview itself, it gives its size again first and goes later.
    pub fn puts(webview: &tauri::webview::PlatformWebview, at: tauri::PhysicalPosition<i32>) {
        // SAFETY: a handle of this thread's own window; of a null one it only says that it is none.
        if unsafe { SetWindowPos(window_of(webview) as HWND, std::ptr::null_mut(), at.x, at.y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER) } == 0 {
            tracing::warn!("the page stays where it was in the window: {}", std::io::Error::last_os_error());
        }
    }

    /// `webview` goes over the others, and the border over it: what it shows may reach the window's edge.
    pub fn raise_under(webview: &tauri::Webview) -> tauri::Result<()> {
        let main = webview.window().hwnd()?.0 as isize;
        webview.with_webview(move |webview| {
            for one in [window_of(&webview) as HWND, over(main as HWND)] {
                // SAFETY: handles of this thread's own windows; of a null one it only says that it is none.
                if unsafe { SetWindowPos(one, HWND_TOP, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) } == 0 {
                    tracing::warn!(error = %std::io::Error::last_os_error(), "the window's webviews, or its border, are not in their order");
                }
            }
        })
    }

    /// Whether the border is what the pointer would meet at the left edge of `main`, halfway down: the tests look.
    #[cfg(feature = "control")]
    pub fn meets(main: &tauri::Window) -> bool {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::WindowFromPoint;
        let (Ok(handle), Ok(at), Ok(size)) = (main.hwnd(), main.inner_position(), main.inner_size()) else { return false };
        // SAFETY: only asks.
        let met = unsafe { WindowFromPoint(POINT { x: at.x + 1, y: at.y + size.height as i32 / 2 }) };
        !met.is_null() && met == over(handle.0)
    }

    unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        match message {
            WM_SIZING => SIZING.store(true, Ordering::SeqCst),
            WM_EXITSIZEMOVE => SIZING.store(false, Ordering::SeqCst),
            // In the person's hand, or out of sight: nothing of it stays behind on the screen.
            WM_ENTERSIZEMOVE | WM_SHOWWINDOW => crate::foot::lets_go(),
            WM_SIZE if w == SIZE_MINIMIZED as WPARAM => crate::foot::lets_go(),
            _ => {}
        }
        // SAFETY: the message as it came, to the next procedure.
        unsafe { DefSubclassProc(window, message, w, l) }
    }
}

/// Linux: the border's drag starts here, on a press by the window's edge that goes no further. Tauri starts it only for
/// a webview that is the whole of its window, not for one that shares it. The border is held until the button is up
/// (X11, asked of the server, right even while the window manager holds the pointer) or the pointer is back in the
/// window (all that Wayland tells).
#[cfg(target_os = "linux")]
pub mod border {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gtk::gdk::{Cursor, CursorType, EventMask, EventType, ModifierType, WindowEdge};
    use gtk::glib::Propagation;
    use gtk::prelude::{Cast, GtkWindowExt, IsA, SeatExt, WidgetExt, WidgetExtManual};

    static PRESSED: AtomicBool = AtomicBool::new(false);

    /// How close to the window's edge the border is, in GTK's pixels: as Tauri's own.
    const INSET: f64 = 5.0;

    pub fn watch(main: &tauri::WebviewWindow) -> tauri::Result<()> {
        main.with_webview(|webview| lets_drag(&webview.inner()))
    }

    /// The window's border goes on under `view`, which may reach the window's edge.
    pub fn lets_drag(view: &impl IsA<gtk::Widget>) {
        view.add_events(EventMask::POINTER_MOTION_MASK | EventMask::BUTTON1_MOTION_MASK | EventMask::BUTTON_PRESS_MASK | EventMask::TOUCH_MASK);
        view.connect_motion_notify_event(|view, event| {
            let (Some((_, edge)), Some(surface)) = (edge_under(view, event.root()), view.window()) else { return Propagation::Proceed };
            surface.set_cursor(Cursor::for_display(&surface.display(), cursor_of(edge)).as_ref());
            Propagation::Stop
        });
        view.connect_button_press_event(|view, event| {
            PRESSED.store(false, Ordering::SeqCst);
            let (x, y) = event.root();
            let Some((window, edge)) = edge_under(view, (x, y)).filter(|_| event.button() == 1) else { return Propagation::Proceed };
            PRESSED.store(true, Ordering::SeqCst);
            window.begin_resize_drag(edge, 1, x as i32, y as i32, event.time());
            Propagation::Stop
        });
        view.connect_enter_notify_event(|_, _| {
            PRESSED.store(false, Ordering::SeqCst);
            Propagation::Proceed
        });
        // Once per touch: asked again of the same one, a compositor may end the session.
        view.connect_touch_event(|view, event| {
            let begins = event.event_type() == EventType::TouchBegin;
            let (true, Some((x, y)), Some(device)) = (begins, event.root_coords(), event.device()) else { return Propagation::Proceed };
            if let Some((window, edge)) = edge_under(view, (x, y)) {
                window.begin_resize_drag_for_device(edge, &device, 0, x as i32, y as i32, event.time());
            }
            Propagation::Proceed
        });
    }

    /// The window of `view` and its edge at `root`, a point of the desktop; `None` off the border, or for a window that
    /// has none now.
    fn edge_under(view: &impl IsA<gtk::Widget>, root: (f64, f64)) -> Option<(gtk::gdk::Window, WindowEdge)> {
        let window = view.toplevel()?.downcast::<gtk::Window>().ok()?;
        if window.is_decorated() || !window.is_resizable() || window.is_maximized() {
            return None;
        }
        let surface = window.window()?;
        // GDK's own pixels, all of it: whatever the monitor's scale, it has divided by it already.
        let (x, y) = surface.position();
        let at = (root.0 - f64::from(x), root.1 - f64::from(y));
        let edge = edge_at(at, (surface.width().into(), surface.height().into()), INSET)?;
        Some((surface, edge))
    }

    /// The edge of a window of `size` within `inset` of the point `at`.
    fn edge_at((x, y): (f64, f64), (width, height): (f64, f64), inset: f64) -> Option<WindowEdge> {
        let side = |at: f64, length: f64| if at < inset { -1 } else { i32::from(at >= length - inset) };
        Some(match (side(x, width), side(y, height)) {
            (0, 0) => return None,
            (-1, -1) => WindowEdge::NorthWest,
            (0, -1) => WindowEdge::North,
            (1, -1) => WindowEdge::NorthEast,
            (-1, 0) => WindowEdge::West,
            (1, 0) => WindowEdge::East,
            (-1, _) => WindowEdge::SouthWest,
            (0, _) => WindowEdge::South,
            _ => WindowEdge::SouthEast,
        })
    }

    fn cursor_of(edge: WindowEdge) -> CursorType {
        match edge {
            WindowEdge::NorthWest => CursorType::TopLeftCorner,
            WindowEdge::North => CursorType::TopSide,
            WindowEdge::NorthEast => CursorType::TopRightCorner,
            WindowEdge::West => CursorType::LeftSide,
            WindowEdge::East => CursorType::RightSide,
            WindowEdge::SouthWest => CursorType::BottomLeftCorner,
            WindowEdge::South => CursorType::BottomSide,
            _ => CursorType::BottomRightCorner,
        }
    }

    pub fn held(window: &tauri::Window) -> bool {
        PRESSED.load(Ordering::SeqCst) && (!super::tells_release(window) || button_down(window))
    }

    fn button_down(window: &tauri::Window) -> bool {
        let Ok(gtk_window) = window.gtk_window() else { return false };
        let Some(surface) = gtk_window.window() else { return false };
        let Some(pointer) = surface.display().default_seat().and_then(|seat| seat.pointer()) else { return false };
        let (_, _, _, state) = surface.device_position(&pointer);
        state.contains(ModifierType::BUTTON1_MASK)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_border_is_the_windows_edge_and_nothing_inside_it() {
            let at = |x: f64, y: f64| edge_at((x, y), (960.0, 480.0), INSET);
            assert_eq!(at(480.0, 240.0), None);
            assert_eq!((at(5.0, 240.0), at(954.0, 240.0)), (None, None));
            assert_eq!((at(4.0, 240.0), at(955.0, 240.0)), (Some(WindowEdge::West), Some(WindowEdge::East)));
            assert_eq!((at(480.0, 0.0), at(480.0, 479.0)), (Some(WindowEdge::North), Some(WindowEdge::South)));
            assert_eq!((at(0.0, 0.0), at(959.0, 0.0)), (Some(WindowEdge::NorthWest), Some(WindowEdge::NorthEast)));
            assert_eq!((at(0.0, 479.0), at(959.0, 479.0)), (Some(WindowEdge::SouthWest), Some(WindowEdge::SouthEast)));
        }
    }
}

/// The control CLI's `window --drag`: the border counts as held, with no input made up.
#[cfg(feature = "control")]
pub mod held {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    static DOWN: AtomicBool = AtomicBool::new(false);
    /// No size comes when the window already has it.
    const COMES_WITHIN: Duration = Duration::from_secs(3);

    pub(super) fn down() -> bool {
        DOWN.load(Ordering::SeqCst)
    }

    /// Holds the border while `resize` runs and until the window has another size by it, then lets go. Whether it had one.
    pub fn during(resize: impl FnOnce() -> bool) -> bool {
        let before = super::sizes().at;
        DOWN.store(true, Ordering::SeqCst);
        let start = Instant::now();
        let resized = resize();
        let came = || super::sizes().dragged_since(before);
        while resized && !came() && start.elapsed() < COMES_WITHIN {
            std::thread::sleep(Duration::from_millis(10));
        }
        DOWN.store(false, Ordering::SeqCst);
        resized && came()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn size(width: f64, height: f64) -> Size {
        Size { width, height }
    }
    const COLUMN: Size = size(600.0, 600.0);
    const OPEN: Size = size(960.0, 480.0);

    /// `Sizes` over a clock the test moves: 10 ms go by before each thing that happens.
    struct Rig(Sizes, Instant);

    impl Rig {
        /// The window at `OPEN`, a size the program gave.
        fn opened() -> Self {
            let mut rig = Rig(Sizes { last: None, at: None, coming: None, drag: None, minimized: false }, Instant::now());
            rig.0.asked(COLUMN, OPEN);
            rig.comes(OPEN);
            rig
        }
        fn came(&mut self, size: Size, held: bool) -> Option<Size> {
            self.1 += Duration::from_millis(10);
            self.0.came(Some(size), held, self.1)
        }
        fn minimized(&mut self) {
            assert_eq!(self.0.came(None, false, self.1), None);
        }
        /// A size with nobody at the border.
        fn comes(&mut self, size: Size) {
            assert_eq!(self.came(size, false), None);
        }
        fn dragged(&mut self, size: Size) {
            assert_eq!(self.came(size, true), None);
        }
        /// The drag read at once, or `after` a while.
        fn drag(&mut self, held: bool, after: Duration) -> Option<Drag> {
            self.1 += after;
            self.0.drag(held, self.1)
        }
        fn settled(&mut self) -> Option<Drag> {
            self.drag(false, SETTLED)
        }
    }

    const fn over(from: Size) -> Option<Drag> {
        Some(Drag { from, over: true })
    }

    #[test]
    fn a_drag_starts_at_the_size_before_it_and_is_over_after_the_release_and_its_last_size() {
        let mut window = Rig::opened();
        assert_eq!(window.settled(), None);
        window.dragged(size(1000.0, 480.0));
        window.dragged(size(1040.0, 480.0));
        // Held still, however long.
        assert_eq!(window.drag(true, SETTLED * 4), Some(Drag { from: OPEN, over: false }));
        // Released, and its last size comes after that.
        window.comes(size(1044.0, 480.0));
        assert_eq!(window.drag(false, Duration::ZERO), Some(Drag { from: OPEN, over: false }));
        assert_eq!(window.settled(), over(OPEN));
        // Any reading may tell it, and none takes it.
        assert_eq!(window.settled(), over(OPEN));
    }

    #[test]
    fn the_next_drag_starts_where_the_window_is() {
        let mut window = Rig::opened();
        window.dragged(size(960.0, 560.0));
        assert_eq!(window.settled(), over(OPEN));
        // I3: the fit landed, and nobody read the window since.
        window.0.asked(size(960.0, 560.0), size(1168.0, 560.0));
        window.comes(size(1168.0, 560.0));
        window.dragged(size(1168.0, 600.0));
        assert_eq!(window.settled(), over(size(1168.0, 560.0)));
        // With nothing to fit between the two.
        window.dragged(size(1168.0, 640.0));
        assert_eq!(window.settled(), over(size(1168.0, 600.0)));
    }

    #[test]
    fn a_mode_that_takes_its_size_late_is_dragged_from_it() {
        // I3: asked while hidden, taken when shown, then dragged.
        let mut window = Rig::opened();
        window.0.asked(OPEN, COLUMN);
        window.comes(COLUMN);
        window.0.asked(COLUMN, OPEN);
        assert_eq!(window.0.coming, Some(OPEN));
        window.comes(OPEN);
        window.dragged(size(960.0, 560.0));
        assert_eq!(window.settled(), over(OPEN));
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_size_the_program_gave_that_lands_with_the_border_held_does_not_let_go_of_it() {
        let mut window = Rig::opened();
        window.0.asked(OPEN, COLUMN);
        let before = window.0.at;
        assert!(!window.0.dragged_since(before));
        window.dragged(COLUMN);
        assert!(!window.0.dragged_since(before));
        window.dragged(size(560.0, 580.0));
        assert!(window.0.dragged_since(before));
        assert_eq!(window.settled(), over(COLUMN));
        // Another drag, after that one.
        let before = window.0.at;
        assert!(!window.0.dragged_since(before));
        window.dragged(size(600.0, 600.0));
        assert!(window.0.dragged_since(before));
    }

    #[test]
    fn a_size_with_nobody_at_the_border_is_no_drag() {
        // Tiled, maximized, or back from it as the person pulls the top bar: the button is down, the border is not held.
        let mut window = Rig::opened();
        window.comes(size(1920.0, 1080.0));
        window.comes(OPEN);
        assert_eq!(window.settled(), None);
        // After a drag that is over, it is not that drag's end either.
        window.dragged(size(1040.0, 511.0));
        assert_eq!(window.settled(), over(OPEN));
        window.comes(size(1920.0, 1080.0));
        assert_eq!(window.settled(), None);
    }

    #[test]
    fn another_scale_is_no_other_size() {
        // Moved to a screen at 200%: twice the pixels, the same size in the page.
        let mut window = Rig::opened();
        let on = |scale: f64, width: u32, height: u32| Size::from(tauri::PhysicalSize::new(width, height).to_logical::<f64>(scale));
        window.dragged(on(2.0, 1920, 960));
        assert_eq!(window.settled(), None);
        assert_eq!(window.0.last, Some(OPEN));
    }

    #[test]
    fn a_size_the_program_asked_for_is_no_drag_until_it_lands() {
        let mut window = Rig::opened();
        window.0.asked(OPEN, size(1100.0, 531.0));
        assert_eq!(window.0.coming, Some(size(1100.0, 531.0)));
        // The border is held as it lands, rounded by a fractional scale.
        window.dragged(size(1100.8, 531.2));
        assert_eq!((window.0.coming, window.settled()), (None, None));
        // Given another one by the window manager, and dragged back there in one step: that is a drag.
        window.comes(OPEN);
        window.dragged(size(1100.0, 531.0));
        assert_eq!(window.settled(), over(OPEN));
    }

    #[test]
    fn a_size_asked_for_is_coming_until_the_window_has_another() {
        let mut window = Rig::opened();
        // Hidden or refused: an echo of the size it has changes nothing.
        window.0.asked(OPEN, COLUMN);
        window.comes(OPEN);
        assert_eq!(window.0.coming, Some(COLUMN));
        // A third size, from the window manager: it has that one.
        window.comes(size(640.0, 480.0));
        assert_eq!(window.0.coming, None);
        // The size it already has is not coming: nothing would tell of it.
        window.0.asked(OPEN, OPEN);
        assert_eq!(window.0.coming, None);
    }

    #[test]
    fn a_drag_from_before_a_size_the_program_gives_is_forgotten() {
        let mut window = Rig::opened();
        window.dragged(size(1000.0, 480.0));
        window.0.asked(size(1000.0, 480.0), size(1000.0, 480.0));
        assert_eq!(window.settled(), None);
    }

    #[test]
    fn a_minimized_window_has_no_size_and_keeps_its_own() {
        // I2: Windows says 0 × 0, or a stub's size (`window_size::sizeless`).
        let mut window = Rig::opened();
        window.minimized();
        assert_eq!((window.0.last, window.settled()), (Some(OPEN), None));
        window.comes(OPEN);
        // Asked for while it was minimized: given again when it is back, until it has it.
        window.minimized();
        window.0.asked(OPEN, COLUMN);
        window.minimized();
        assert_eq!(window.came(OPEN, false), Some(COLUMN));
        assert_eq!(window.0.coming, Some(COLUMN));
        window.comes(COLUMN);
        assert_eq!((window.0.coming, window.0.last), (None, Some(COLUMN)));
    }

    #[test]
    fn where_nothing_tells_of_the_release_a_pause_is_the_end() {
        // Wayland: `drag` reads the border as let go, the sizes still come with it held.
        let mut window = Rig::opened();
        window.dragged(size(1000.0, 480.0));
        assert_eq!(window.drag(false, Duration::ZERO), Some(Drag { from: OPEN, over: false }));
        assert_eq!(window.settled(), over(OPEN));
        window.dragged(size(1040.0, 480.0));
        assert_eq!(window.settled(), over(size(1000.0, 480.0)));
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_held_border_lets_go_once_the_window_has_another_size_or_the_resize_failed() {
        assert!(held::during(|| {
            assert!(held::down());
            sizes().came(Some(OPEN), held::down(), Instant::now());
            true
        }));
        assert!(!held::down());
        assert!(!held::during(|| false));
        assert!(!held::down());
    }
}
