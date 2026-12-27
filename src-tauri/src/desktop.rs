//! What a Linux session lets Linea's window do, read once as the process starts, before GTK opens a display, from what the
//! session says of itself in the environment. Every choice that depends on the desktop is made of this ([`desktop`]).
//!
//! Linea is an X11 client wherever there is an X server to be one of, a Wayland desktop's XWayland too. Wayland lets no window
//! say where it goes nor that it stays above the others, and on COSMIC none that floats changes its own size: it tells every
//! one that it is tiled, and GTK 3 (`should_use_fixed_size`, gdkwindow-wayland.c) then holds the first size it had, so the
//! sign-in was cut, two columns were drawn in one's window and the bar in a column's (measured, cosmic-comp 2a9fa03).
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desktop {
    /// Linea is a client of the session's X server.
    pub x11: bool,
    /// The session is a Wayland one: other programs' windows are not in X11's space, whatever Linea's own is in.
    pub wayland: bool,
    /// The compositor frames every window: it rounds its corners, and draws a line and a shadow around its own edges, whatever
    /// the window draws. The page then rounds nothing, and the window says where its content ends (`outline`). COSMIC does
    /// (`clip_floating_windows`, on by default).
    pub frames: bool,
    /// A window that asks for a place goes there. No Wayland one can ask; and COSMIC never gives an X11 one the place, but takes the
    /// asking for a change of size, to the one of the last picture the window gave it (`configure_request`, cosmic-comp 2a9fa03):
    /// asked just after a size, before the first picture of it, a place undoes that size (measured: two columns that went back to
    /// the width of one).
    pub places: bool,
}

/// The session's own word, by the variables it gives. `GDK_BACKEND` is where a person, or a session, says what GTK's programs
/// may use: COSMIC's `wayland,x11` lets them use X11, and so does none; `wayland` alone does not, and is kept.
fn read(var: impl Fn(&str) -> Option<String>) -> Desktop {
    let given = |name: &str| var(name).filter(|value| !value.is_empty());
    let allowed = given("GDK_BACKEND").is_none_or(|list| list.split(',').any(|backend| backend == "x11" || backend == "*"));
    let x11 = given("DISPLAY").is_some() && allowed;
    let cosmic = given("XDG_CURRENT_DESKTOP").is_some_and(|names| names.split(':').any(|name| name.eq_ignore_ascii_case("COSMIC")));
    Desktop { x11, wayland: given("WAYLAND_DISPLAY").is_some(), frames: cosmic, places: x11 && !cosmic }
}

static DESKTOP: LazyLock<Desktop> = LazyLock::new(|| read(|name| std::env::var(name).ok()));

pub fn desktop() -> Desktop {
    *DESKTOP
}

/// Before anything of GTK's runs. Said to GTK in this process, not in the environment: the browser a link opens, and every other
/// program Linea starts, has the session's own choice.
pub fn choose() {
    if desktop().x11 {
        gtk::gdk::set_allowed_backends("x11");
    }
}

/// Once GTK has its display, before the first window. A desktop at a scale that is not whole gives X11's programs the whole one
/// under it and letters of more dots per inch, and WebKit takes these as a zoom of the page (measured on COSMIC at 1.5: a scale
/// of 1, and a `devicePixelRatio` of 1.5). It was drawn for 713 px in the 475 it was left with, and cut. A pixel of the page is one of the window's, as on every system.
pub fn a_page_pixel_is_a_window_pixel() {
    use gtk::prelude::ObjectExt;
    if let Some(settings) = gtk::Settings::default().filter(|_| desktop().x11) {
        // GTK counts it in 1024ths. What the program says of it stays, whatever the desktop says later.
        settings.set_property("gtk-xft-dpi", 96 * 1024);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(vars: &[(&str, &str)]) -> Desktop {
        read(|name| vars.iter().find(|(given, _)| *given == name).map(|(_, value)| value.to_string()))
    }

    #[test]
    fn an_x_server_is_used_wherever_there_is_one() {
        let cosmic = [("DISPLAY", ":1"), ("WAYLAND_DISPLAY", "wayland-1"), ("GDK_BACKEND", "wayland,x11"), ("XDG_CURRENT_DESKTOP", "COSMIC")];
        assert_eq!(of(&cosmic), Desktop { x11: true, wayland: true, frames: true, places: false });
        assert_eq!(of(&[("DISPLAY", ":0"), ("WAYLAND_DISPLAY", "wayland-0"), ("XDG_CURRENT_DESKTOP", "ubuntu:GNOME")]), Desktop { x11: true, wayland: true, frames: false, places: true });
        assert_eq!(of(&[("DISPLAY", ":0")]), Desktop { x11: true, wayland: false, frames: false, places: true });
        // The AppImage's own start says so.
        assert!(of(&[("DISPLAY", ":0"), ("GDK_BACKEND", "x11")]).x11);
        assert!(of(&[("DISPLAY", ":0"), ("GDK_BACKEND", "wayland,*")]).x11);
    }

    #[test]
    fn without_one_or_where_gtk_was_told_wayland_alone_it_is_wayland() {
        assert_eq!(of(&[("WAYLAND_DISPLAY", "wayland-1"), ("GDK_BACKEND", "wayland,x11"), ("XDG_CURRENT_DESKTOP", "COSMIC")]), Desktop { x11: false, wayland: true, frames: true, places: false });
        assert!(!of(&[("DISPLAY", ""), ("WAYLAND_DISPLAY", "wayland-1")]).x11);
        let told = of(&[("DISPLAY", ":1"), ("WAYLAND_DISPLAY", "wayland-1"), ("GDK_BACKEND", "wayland"), ("XDG_CURRENT_DESKTOP", "COSMIC")]);
        assert_eq!(told, Desktop { x11: false, wayland: true, frames: true, places: false });
    }
}
