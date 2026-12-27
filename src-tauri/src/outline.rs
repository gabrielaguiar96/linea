//! Where the window's content ends, for a compositor that draws a border and a shadow around every window (`Desktop::frames`).
//! Between two forms the window is big enough for both and what is not covered is transparent (`window_size::stretch_window`):
//! the border and the shadow would be around all of it. X11 has a word for what of a window is only its shadow
//! (`_GTK_FRAME_EXTENTS`), and COSMIC draws around the rest (measured, cosmic-comp 2a9fa03). Not said to the others: around a
//! window with no title bar they draw nothing, and KWin and Mutter take the word as a new size for the window.
use std::cell::Cell;

use gtk::gdk::prelude::WindowExtManual;
use gtk::prelude::{ContainerExt, WidgetExt};
use tauri::Window;

use crate::desktop::desktop;

thread_local! {
    /// The window is on its way between two forms, and may be bigger than what it shows. GTK's thread alone, as the others.
    static ON_THE_WAY: Cell<bool> = const { Cell::new(false) };
    /// What was last said to be past the content, at the right and at the foot.
    static SAID: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// The content's size when the window asked for another one, until it has it.
    static HELD: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

fn told() -> bool {
    desktop().x11 && desktop().frames
}

/// `main` was just built. The compositor takes the word at once, and draws around the pixels it has: said before the window's
/// drawing, or a drawing later, the border has an empty stretch inside it. So it is said right after each drawing, and read
/// from it: the page's own word of its size is of a step that is not drawn yet, or no longer is.
pub fn watch(main: &tauri::WebviewWindow) {
    if !told() {
        return;
    }
    let Ok(window) = main.gtk_window() else { return };
    // COSMIC adds what is past the content to a size asked for: nothing is, for as long as it takes to hear it. GTK asks in
    // this same turn, so the two go together, and draws nothing until the window has the size.
    window.connect_check_resize(|window| {
        if let Some(surface) = window.window().filter(|_| ON_THE_WAY.get()) {
            let past = SAID.get();
            HELD.set(Some((surface.width() - past.0, surface.height() - past.1)));
            say(&surface, (0, 0));
        }
    });
    window.connect_configure_event(|window, event| {
        if let (Some(content), Some(surface)) = (HELD.take().filter(|_| ON_THE_WAY.get()), window.window()) {
            // Until its next drawing it shows the one from before.
            let (width, height) = event.size();
            say(&surface, ((width as i32 - content.0).max(0), (height as i32 - content.1).max(0)));
            surface.display().flush();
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
        let Some(surface) = window.window().filter(|_| ON_THE_WAY.get()) else { return };
        if let Some(past) = drawn_past(&surface) {
            say(&surface, past);
            // Now, and not once this turn of GTK's loop is over: a whole drawing may come before that.
            surface.display().flush();
        }
    });
}

fn say(surface: &gtk::gdk::Window, past: (i32, i32)) {
    if SAID.replace(past) != past {
        surface.set_shadow_width(0, past.0, 0, past.1);
    }
}

/// How much of the window has nothing drawn on it, at its right and at its foot: the content starts at its top left corner and
/// covers all of its own box, so a line along the top and one along the left tell. `None`, a window with nothing drawn yet.
fn drawn_past(surface: &gtk::gdk::Window) -> Option<(i32, i32)> {
    let (width, height) = (surface.width(), surface.height());
    let line = |width, height| {
        let pixels = surface.pixbuf(EDGE, EDGE, width, height)?;
        let alphas = pixels.has_alpha().then(|| pixels.read_pixel_bytes())?;
        // The longer side is the line; the other is as thick as the scale, and its first row or column does.
        let (across, step) = if width > height { (pixels.width(), 4) } else { (pixels.height(), pixels.rowstride()) };
        let empty = (0..across).rev().take_while(|at| alphas.get((at * step + 3) as usize).is_none_or(|alpha| *alpha < SHOWN)).count() as i32;
        (empty < across).then_some(empty / surface.scale_factor())
    };
    Some((line(width - EDGE, 1)?, line(1, height - EDGE)?))
}

/// The lines are this far from the edge, which may be softened, and a pixel is of the content from this much on.
const EDGE: i32 = 1;
const SHOWN: u8 = 128;

/// From the next drawing on, the window may be bigger than its content; with `false`, the content is all of it, from now on.
pub fn on_the_way(window: &Window, is: bool) -> tauri::Result<()> {
    if !told() {
        return Ok(());
    }
    let main = window.clone();
    window.run_on_main_thread(move || {
        ON_THE_WAY.set(is);
        if let Some(surface) = main.gtk_window().ok().and_then(|window| window.window()).filter(|_| !is) {
            say(&surface, (0, 0));
            surface.display().flush();
        }
    })
}
