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
    /// GTK's thread alone.
    static OUTLINE: Cell<Outline> = const { Cell::new(Outline { content: None, said: (0, 0), asked: false, held: None }) };
}

/// What is known of the window's border. Each word of it answers what is past the content from then on, at the right and at
/// the foot, if that is known then.
#[derive(Clone, Copy, Default)]
struct Outline {
    /// What the page draws of the window; `None`, all of it.
    content: Option<Content>,
    /// What was last said to be past it.
    said: (i32, i32),
    /// The program asks for a size, and the window does not have it yet.
    asked: bool,
    /// The window's size and what was past its content as it asked for another size, until it has it.
    held: Option<Held>,
}

impl Outline {
    /// The page's word. A step of the way, or its end, is after any size it was asked for.
    fn shows(&mut self, content: Option<Size>) -> Option<(i32, i32)> {
        *self = Self { content: content.map(|now| Content::after(self.content, now)), said: self.said, asked: false, held: None };
        content.is_none().then_some((0, 0))
    }

    /// GTK is about to lay the window out, and to ask for its size if it is to have another: COSMIC adds what is past the
    /// content to a size asked for, so nothing is, for as long as it takes to hear it. GTK lays it out for much else: for the
    /// video's place inside it, and once more after each new size. None of that is a size asked for.
    fn lays_out(&mut self, size: (i32, i32)) -> Option<(i32, i32)> {
        if !self.asked {
            return None;
        }
        self.held.get_or_insert((size, self.said));
        Some((0, 0))
    }

    /// The window is said to have `size`: the one it had, when it only moved.
    fn has(&mut self, size: (i32, i32)) -> Option<(i32, i32)> {
        let held = self.held.take_if(|held| held.0 != size)?;
        self.asked = false;
        Some(until_drawn(held, size))
    }

    /// The window was drawn at `size`.
    fn drawn(&mut self, size: (i32, i32)) -> Option<(i32, i32)> {
        let content = self.content?;
        self.held = None;
        Some(beyond(size, content.drawn()))
    }
}

/// The page says a step before it draws it, and what the compositor has by then is of a step or more before: the border goes
/// around what all of the last ones have, so that there is no empty stretch inside it.
#[derive(Clone, Copy)]
struct Content([Size; STEPS]);

/// How far behind the page's word its drawing on the screen may be (measured, with the machine busy too: 3 steps).
const STEPS: usize = 4;

impl Content {
    fn after(before: Option<Content>, now: Size) -> Self {
        let mut last = before.map_or([now; STEPS], |before| before.0);
        last.rotate_right(1);
        last[0] = now;
        Self(last)
    }

    fn drawn(&self) -> Size {
        let least = |side: fn(&Size) -> f64| self.0.iter().map(side).fold(f64::INFINITY, f64::min);
        Size { width: least(|size| size.width), height: least(|size| size.height) }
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
    // GTK asks for the size in this same turn, so that the two go together, and draws nothing until the window has it: until then
    // what is seen is the drawing from before.
    window.connect_check_resize(|window| {
        if let Some(surface) = window.window() {
            say(&surface, |outline| outline.lays_out((surface.width(), surface.height())));
        }
    });
    // The compositor has the size by now, and shows the drawing from before until there is one of that size.
    window.connect_configure_event(|window, event| {
        if let Some(surface) = window.window() {
            let (width, height) = event.size();
            say_now(&surface, |outline| outline.has((width as i32, height as i32)));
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
        if let Some(surface) = window.window() {
            say_now(&surface, |outline| outline.drawn((surface.width(), surface.height())));
        }
    });
}

/// Tells the compositor what `word` of the outline answers, where it is news.
fn say(surface: &gtk::gdk::Window, word: impl FnOnce(&mut Outline) -> Option<(i32, i32)>) -> bool {
    let mut outline = OUTLINE.get();
    let past = word(&mut outline).filter(|&past| past != outline.said);
    outline.said = past.unwrap_or(outline.said);
    OUTLINE.set(outline);
    if let Some((right, foot)) = past {
        surface.set_shadow_width(0, right, 0, foot);
    }
    past.is_some()
}

/// [`say`], now, and not once this turn of GTK's loop is over: a whole drawing may come before that.
fn say_now(surface: &gtk::gdk::Window, word: impl FnOnce(&mut Outline) -> Option<(i32, i32)>) {
    if say(surface, word) {
        surface.display().flush();
    }
}

/// A window's size, and what was past its content at the right and at the foot.
type Held = ((i32, i32), (i32, i32));

/// What to say from when the window has the size `now` until it is drawn at it: what was, as the drawing from before is what is
/// seen; and never more than is past that content in the new size, whose drawing may come first: past all of the window, the
/// compositor shows none of it.
fn until_drawn((size, past): Held, now: (i32, i32)) -> (i32, i32) {
    let side = |size: i32, past: i32, now: i32| past.min(now - (size - past)).max(0);
    (side(size.0, past.0, now.0), side(size.1, past.1, now.1))
}

/// How much of a window of size `surface` is past `content`, at its right and at its foot. A part of a pixel is content.
fn beyond(surface: (i32, i32), content: Size) -> (i32, i32) {
    let past = |has: i32, content: f64| (has - content.ceil() as i32).max(0);
    (past(surface.0, content.width), past(surface.1, content.height))
}

/// From the next drawing on, the window's content is `content`; with `None`, all of the window, from now on.
pub fn set(window: &Window, content: Option<Size>) -> tauri::Result<()> {
    tell(window, move |outline| outline.shows(content))
}

/// The program is about to ask for another size for the window, with its content already said ([`set`]).
pub fn asks(window: &Window) -> tauri::Result<()> {
    tell(window, |outline| {
        outline.asked = outline.content.is_some();
        None
    })
}

fn tell(window: &Window, word: impl FnOnce(&mut Outline) -> Option<(i32, i32)> + Send + 'static) -> tauri::Result<()> {
    if !told() {
        return Ok(());
    }
    let main = window.clone();
    window.run_on_main_thread(move || {
        if let Some(surface) = main.gtk_window().ok().and_then(|window| window.window()) {
            say_now(&surface, word);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: (i32, i32) = (960, 600);

    /// On its way from a column to two, the window already with room for both.
    fn on_the_way() -> Outline {
        let mut outline = Outline::default();
        outline.shows(Some(Size { width: 700.0, height: 600.0 }));
        outline.said = outline.drawn(WIDE).unwrap();
        assert_eq!(outline.said, (260, 0));
        outline
    }

    #[test]
    fn a_layout_that_asks_for_no_size_says_nothing() {
        // The video's place moves inside the window, or GTK lays it out again after a new size.
        let mut outline = on_the_way();
        assert_eq!(outline.lays_out(WIDE), None);
        // And the move of the window after it finds nothing kept from before.
        assert_eq!(outline.has(WIDE), None);
    }

    #[test]
    fn a_size_asked_for_goes_with_nothing_past_the_content_and_a_move_is_no_size() {
        let mut outline = on_the_way();
        outline.asked = true;
        assert_eq!(outline.lays_out(WIDE), Some((0, 0)));
        outline.said = (0, 0);
        // Laid out twice before it is drawn, it is still what the drawing has.
        assert_eq!(outline.lays_out(WIDE), Some((0, 0)));
        assert_eq!(outline.has(WIDE), None, "it only moved");
        assert_eq!(outline.has((820, 600)), Some((120, 0)));
        assert_eq!([outline.lays_out((820, 600)), outline.has((830, 600))], [None, None], "it has the size");
    }

    #[test]
    fn nothing_of_a_size_asked_for_is_left_for_the_next_way() {
        // Refused, by the next step; or never answered, by the end of the way.
        for (next, says) in [(Some(Size { width: 720.0, height: 600.0 }), None), (None, Some((0, 0)))] {
            let mut outline = on_the_way();
            outline.asked = true;
            outline.lays_out(WIDE);
            assert_eq!(outline.shows(next), says);
            assert_eq!([outline.lays_out(WIDE), outline.has((400, 600))], [None, None]);
        }
    }

    #[test]
    fn until_a_new_size_is_drawn_what_was_past_the_content_never_passes_the_window() {
        // To the bar, whose 70 px have none of the 530 past them; and as it grows, what is seen is still all of the old one.
        assert_eq!(until_drawn(((600, 600), (0, 530)), (600, 70)), (0, 0));
        assert_eq!(until_drawn(((600, 600), (0, 0)), (820, 600)), (0, 0));
        assert_eq!(until_drawn(((820, 600), (220, 0)), (960, 600)), (220, 0));
        assert_eq!(until_drawn(((820, 600), (220, 0)), (700, 600)), (100, 0));
    }

    #[test]
    fn what_the_content_does_not_reach_is_past_it() {
        let size = |width, height| Size { width, height };
        assert_eq!(beyond((960, 600), size(400.0, 600.0)), (560, 0));
        assert_eq!(beyond((960, 600), size(720.4, 92.0)), (239, 508));
        // Growing to 440 and shrinking to 420, it is around what is surely drawn.
        let first = Content::after(None, size(400.0, 600.0));
        let grows = Content::after(Some(first), size(440.0, 500.0));
        assert_eq!([first, grows, Content::after(Some(grows), size(420.0, 520.0))].map(|content| beyond((960, 600), content.drawn())), [(560, 0), (560, 100), (560, 100)]);
        // Four steps on, nothing of the first is on the screen.
        let settled = (0..4).fold(grows, |content, _| Content::after(Some(content), size(440.0, 520.0)));
        assert_eq!(beyond((960, 600), settled.drawn()), (520, 80));
        // A window that is smaller by now has nothing past it.
        assert_eq!(beyond((400, 64), size(960.0, 600.0)), (0, 0));
    }
}
