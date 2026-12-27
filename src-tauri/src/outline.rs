//! Where the window's content ends, for a compositor that draws a border and a shadow around every window (`Desktop::frames`).
//! Between two forms the window is big enough for both and what is not covered is transparent (`window_size::stretch_window`):
//! the border and the shadow would be around all of it. X11 has a word for what of a window is only its shadow
//! (`_GTK_FRAME_EXTENTS`), and COSMIC draws around the rest (measured, cosmic-comp 2a9fa03). Not said to the others: around a
//! window with no title bar they draw nothing, and KWin and Mutter take the word as a new size for the window.
use std::cell::Cell;

use gtk::prelude::{ContainerExt, WidgetExt};
use tauri::Window;

use crate::desktop::desktop;
use crate::window_size::Size;

thread_local! {
    /// What the page draws of the window; `None`, all of it. GTK's thread alone, as the others.
    static CONTENT: Cell<Option<Content>> = const { Cell::new(None) };
    /// What was last said to be past it, at the right and at the foot.
    static SAID: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// What was, when the window asked for another size, until it has it.
    static HELD: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
}

/// The page says a step before it draws it, and what GTK draws meanwhile still has the one before: the border goes around what
/// both have, so that there is never an empty stretch inside it.
#[derive(Clone, Copy)]
struct Content {
    last: Size,
    drawn: Size,
}

impl Content {
    fn after(before: Option<Content>, now: Size) -> Self {
        let last = before.map_or(now, |before| before.last);
        Self { last: now, drawn: Size { width: last.width.min(now.width), height: last.height.min(now.height) } }
    }
}

fn told() -> bool {
    desktop().x11 && desktop().frames
}

/// `main` was just built. The compositor takes the word at once, and draws around the pixels it has: said before the window's
/// drawing, or long after, the border is a frame around all of the window, or around none of it. So it is said right after
/// each drawing, by the size the window has then.
pub fn watch(main: &tauri::WebviewWindow) {
    if !told() {
        return;
    }
    let Ok(window) = main.gtk_window() else { return };
    // COSMIC adds what is past the content to a size asked for: nothing is, for as long as it takes to hear it. GTK draws
    // nothing until the window has the size, and the compositor has the drawing from before.
    window.connect_check_resize(|window| {
        HELD.set(SAID.get());
        say(window.window(), (0, 0));
    });
    window.connect_configure_event(|window, _| {
        let held = HELD.take();
        if CONTENT.get().is_some() && held != (0, 0) {
            say(window.window(), held);
        }
        false
    });
    if window.window().is_some() {
        after_drawings(&window);
    } else {
        window.connect_realize(after_drawings);
    }
}

fn after_drawings(window: &gtk::ApplicationWindow) {
    let Some(clock) = window.window().and_then(|surface| surface.frame_clock()) else { return };
    let window = window.clone();
    clock.connect_after_paint(move |_| {
        if let (Some(content), Some(surface)) = (CONTENT.get(), window.window()) {
            let past = beyond((surface.width(), surface.height()), content.drawn);
            say(Some(surface), past);
        }
    });
}

fn say(surface: Option<gtk::gdk::Window>, past: (i32, i32)) {
    let Some(surface) = surface else { return };
    if SAID.replace(past) != past {
        surface.set_shadow_width(0, past.0, 0, past.1);
        // Now, and not once this turn of GTK's loop is over: a whole drawing may come before that.
        surface.display().flush();
    }
}

/// How much of a window of size `surface` is past `content`, at its right and at its foot. A part of a pixel is content.
fn beyond(surface: (i32, i32), content: Size) -> (i32, i32) {
    let past = |has: i32, content: f64| (has - content.ceil() as i32).max(0);
    (past(surface.0, content.width), past(surface.1, content.height))
}

/// From the next drawing on, the window's content is `content`; with `None`, all of the window, from now on.
pub fn set(window: &Window, content: Option<Size>) -> tauri::Result<()> {
    if !told() {
        return Ok(());
    }
    let main = window.clone();
    window.run_on_main_thread(move || {
        CONTENT.set(content.map(|now| Content::after(CONTENT.get(), now)));
        if content.is_none() {
            say(main.gtk_window().ok().and_then(|window| window.window()), (0, 0));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_content_does_not_reach_is_past_it() {
        let size = |width, height| Size { width, height };
        assert_eq!(beyond((960, 600), size(400.0, 600.0)), (560, 0));
        assert_eq!(beyond((960, 600), size(720.4, 92.0)), (239, 508));
        // Growing to 440 and shrinking to 420, it is around what is surely drawn.
        let first = Content::after(None, size(400.0, 600.0));
        let grows = Content::after(Some(first), size(440.0, 500.0));
        assert_eq!([first, grows, Content::after(Some(grows), size(420.0, 520.0))].map(|content| beyond((960, 600), content.drawn)), [(560, 0), (560, 100), (540, 100)]);
        // A window that is smaller by now has nothing past it.
        assert_eq!(beyond((400, 64), size(960.0, 600.0)), (0, 0));
    }
}
