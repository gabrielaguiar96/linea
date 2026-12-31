//! Every size the program gives the `main` window goes through [`resize_window`]: the YouTube mode's fit and its
//! opening, the mini-player's growth, the bar's expansion and every way back. It is one rule: the window takes
//! the size, and what it really grew never puts it past its screen's work area.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, LogicalSize, Monitor, PhysicalPosition, PhysicalSize, Position, Window};

use crate::attached::screens::Screen;
use crate::pointer::{Drag, coming, drag, tells_release};

/// A size in the page's own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    /// One size: a fractional scale rounds by a pixel.
    pub fn near(self, other: Size) -> bool {
        (self.width - other.width).abs() <= 1.0 && (self.height - other.height).abs() <= 1.0
    }
}

impl From<LogicalSize<f64>> for Size {
    fn from(size: LogicalSize<f64>) -> Self {
        Size { width: size.width, height: size.height }
    }
}

impl From<Size> for LogicalSize<f64> {
    fn from(size: Size) -> Self {
        LogicalSize::new(size.width, size.height)
    }
}

/// A rectangle of the desktop, in its one space ([`desktop_unit`]): the window's outer one, or a screen's work area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    /// The same place: a fractional scale rounds by a pixel.
    fn is(self, other: Frame) -> bool {
        [(self.x, other.x), (self.y, other.y), (self.width, other.width), (self.height, other.height)].iter().all(|(a, b)| (a - b).abs() <= 1.0)
    }
}

/// What divides a value tao calls "physical", of something at `scale`, into the desktop's one space. Windows
/// lays its screens out in real pixels, so nothing. macOS and GTK lay them out in points, and tao multiplies
/// each value by the scale of what it was read from (a window's by the window's, a screen's by the screen's):
/// only back in points can the two be compared.
fn desktop_unit(scale: f64) -> f64 {
    if cfg!(windows) {
        1.0
    } else {
        scale
    }
}

fn frame_in(unit: f64, position: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> Frame {
    Frame { x: f64::from(position.x) / unit, y: f64::from(position.y) / unit, width: f64::from(size.width) / unit, height: f64::from(size.height) / unit }
}

pub fn window_frame(window: &Window) -> tauri::Result<Frame> {
    Ok(frame_in(desktop_unit(window.scale_factor()?), window.outer_position()?, window.outer_size()?))
}

fn work_area(monitor: &Monitor) -> Option<Frame> {
    let area = monitor.work_area();
    real_area(frame_in(desktop_unit(monitor.scale_factor()), area.position, area.size))
}

/// The work area of the screen `window` is on, which a size the program gives never puts it past. `None` where the desktop puts no
/// window where it asks to be (`Desktop::places`): nothing could bring it back, so nothing is asked.
fn kept_in(window: &Window) -> tauri::Result<Option<Frame>> {
    Ok(if places() { window.current_monitor()?.as_ref().and_then(work_area) } else { None })
}

/// What of the window keeps its place on the desktop as it takes another size, besides its top left corner: its right end
/// (`right`), or what is `down` px under its top, as the window that gives back the room of an ad ([`ad_room`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Stays {
    right: bool,
    down: f64,
}

impl Stays {
    /// Where the window that went from `before` to `after` goes for that, before any screen's edge is minded.
    fn moved(self, before: Frame, after: Frame, unit: f64) -> Frame {
        Frame { x: after.x + if self.right { before.width - after.width } else { 0.0 }, y: after.y + self.down * unit, ..after }
    }
}

/// The page's pixels in the desktop's space.
fn page_unit(window: &Window) -> tauri::Result<f64> {
    if cfg!(windows) { window.scale_factor() } else { Ok(1.0) }
}

/// Every screen there is, each with its scale.
pub fn screens(window: &Window) -> Vec<Screen> {
    let screen = |monitor: &Monitor| {
        let whole = real_area(frame_in(desktop_unit(monitor.scale_factor()), *monitor.position(), *monitor.size()))?;
        Some(Screen { whole, work: work_area(monitor)?, scale: monitor.scale_factor() })
    };
    window.available_monitors().unwrap_or_default().iter().filter_map(screen).collect()
}

/// `None` for a screen that is gone: tao answers 0 × 0 at 0,0 for one unplugged since it was asked about, and no
/// window is held to that.
fn real_area(area: Frame) -> Option<Frame> {
    (area.width > 0.0 && area.height > 0.0).then_some(area)
}

/// What the window that was at `before`, on the screen of work area `on`, is held to once its new size has
/// landed: that place and that area, wherever the growth took most of it, while a screen with that area is still
/// there (`screens`). When it is gone or changed meanwhile (unplugged, the Dock moved), the system may have put
/// the window elsewhere: the screen it is on `now`, whole, since it had no place there before.
fn held_to(before: Frame, on: Option<Frame>, screens: &[Frame], now: Option<Frame>) -> Option<(Frame, Frame)> {
    let on = on?;
    if screens.contains(&on) {
        return Some((before, on));
    }
    now.map(|area| (Frame { x: area.x, y: area.y, ..before }, area))
}

/// Where a window that went from `before` to `after` goes to stay in `area`; `None` where it is. It goes back
/// by what the growth put past an edge and no more: a window the person left partly out stays as far out, and
/// one that did not grow (the window manager refused) never moves.
fn pulled_back(before: Frame, after: Frame, area: Frame) -> Option<(f64, f64)> {
    /// One axis: where it starts and how long it is, before and after, and the area's.
    fn axis(before: (f64, f64), after: (f64, f64), area: (f64, f64)) -> f64 {
        if after.1 <= before.1 {
            return after.0;
        }
        let area_end = area.0 + area.1;
        let furthest_end = area_end.max(before.0 + before.1);
        let nearest_start = area.0.min(before.0);
        (after.0 - (after.0 + after.1 - furthest_end).max(0.0)).max(nearest_start)
    }
    let x = axis((before.x, before.width), (after.x, after.width), (area.x, area.width));
    let y = axis((before.y, before.height), (after.y, after.height), (area.y, area.height));
    ((x - after.x).abs() >= 0.5 || (y - after.y).abs() >= 0.5).then_some((x, y))
}

/// The window's own size, in the page's pixels; minimized, the one it had.
pub fn inner(window: &Window) -> tauri::Result<Size> {
    #[cfg(target_os = "linux")]
    if let Some(size) = surface(window)? {
        return Ok(size);
    }
    let size = Size::from(window.inner_size()?.to_logical::<f64>(window.scale_factor()?));
    Ok(if sizeless(window) { crate::pointer::last_size().unwrap_or(size) } else { size })
}

/// The size of the window's surface, which GTK keeps on the main thread. tao's own is told by an event alone, and none comes
/// for the size a hidden window was given and is shown with: it said the one from before that for as long as nothing else
/// moved the window, and the page took a wide window for a column (measured, 36 of 36 openings).
#[cfg(target_os = "linux")]
fn surface(window: &Window) -> tauri::Result<Option<Size>> {
    use gtk::prelude::WidgetExt;
    let (tells, told) = std::sync::mpsc::channel();
    let main = window.clone();
    window.run_on_main_thread(move || {
        let surface = main.gtk_window().ok().and_then(|window| window.window());
        let _ = tells.send(surface.map(|surface| Size { width: surface.width().into(), height: surface.height().into() }));
    })?;
    Ok(told.recv().ok().flatten())
}

/// The window is minimized on Windows, where it has no size of its own: it says 0 × 0 or a stub's, 160 × 28
/// (measured), and one given to it changes only the stub.
pub fn sizeless(window: &Window) -> bool {
    cfg!(windows) && window.is_minimized().unwrap_or(false)
}

/// How long the window has to take the size, before its own is read as its answer: GTK and Windows resize after
/// the call returns, and a window manager may refuse with no event at all.
const LANDS_WITHIN: Duration = Duration::from_millis(400);
const LOOK_EVERY: Duration = Duration::from_millis(8);

/// Resizes the window to `width` × `height` and answers with the size it really has then: hidden, GTK takes it only
/// when it is shown, and a window manager may refuse. Async, so the main thread is free to resize it meanwhile. The work area is the screen's the window was on before
/// ([`held_to`]). At the end of a way, `way` is the size the window had for it (`Way`): with another by then, the desktop
/// gave it one meanwhile (a shortcut that tiles, a window manager), and it keeps that.
#[tauri::command]
pub async fn resize_window(window: Window, width: f64, height: f64, way: Option<Size>, stays: Option<Stays>) -> Result<Size, String> {
    #[cfg(feature = "control")]
    crate::control::hold::pause(crate::control::hold::At::Before).await;
    if let Some(way) = way {
        let has = taking(inner(&window).map_err(|error| error.to_string())?);
        if !has.near(way) {
            outline(&window, None).map_err(|error| error.to_string())?;
            return Ok(has);
        }
    }
    let landed = or_whole(&window, resize(&window, Size { width, height }, stays.unwrap_or_default()).await);
    #[cfg(feature = "control")]
    crate::control::hold::pause(crate::control::hold::At::After).await;
    landed
}

/// A size the program gives `window`, in the page's pixels: never the person's drag, nor any drag from before it. One
/// with no size gets it when it is back (`pointer::note_resize`).
pub fn give(window: &Window, size: Size) -> tauri::Result<()> {
    crate::pointer::program_asks(inner(window)?, size);
    if sizeless(window) {
        return Ok(());
    }
    // Out of sight, the Mac grows a window with no border from its foot up (measured, macOS 27): its corner is given back.
    let corner = if cfg!(target_os = "macos") && !window.is_visible()? { Some(window.outer_position()?) } else { None };
    window.set_size(LogicalSize::from(size))?;
    corner.map_or(Ok(()), |corner| window.set_position(corner))
}

/// Gives the window `size` and waits for it to land: answers with the one it has then, and where it is if it took it. The page
/// draws `content` of it, from before it has it on ([`outline`]).
async fn land(window: &Window, size: Size, content: Size) -> tauri::Result<(Size, Frame)> {
    let before = window_frame(window)?;
    outline(window, Some(content))?;
    #[cfg(target_os = "linux")]
    crate::outline::asks(window)?;
    give(window, size)?;
    // Hidden, GTK takes it only when it is shown: nothing to wait for, and its place is what the size asked for makes it.
    let waits = cfg!(target_os = "linux") && !window.is_visible()?;
    let asked = Instant::now();
    let landed = loop {
        let now = inner(window)?;
        if waits || now.near(size) || asked.elapsed() >= LANDS_WITHIN {
            break now;
        }
        tokio::time::sleep(LOOK_EVERY).await;
    };
    Ok((landed, if waits { Frame { width: size.width, height: size.height, ..before } } else { window_frame(window)? }))
}

async fn resize(window: &Window, size: Size, stays: Stays) -> tauri::Result<Size> {
    let before = window_frame(window)?;
    let on = kept_in(window)?;
    let (landed, after) = land(window, size, size).await?;
    // All of it, whatever size it has.
    outline(window, None)?;
    // Asked again: a screen may have come or gone while the size landed.
    let screens: Vec<Frame> = window.available_monitors().unwrap_or_default().iter().filter_map(work_area).collect();
    let now = window.current_monitor().ok().flatten().as_ref().and_then(work_area);
    let wanted = if places() { stays.moved(before, after, page_unit(window)?) } else { after };
    let held = held_to(before, on, &screens, now).and_then(|(before, area)| pulled_back(before, wanted, area));
    if let Some((x, y)) = held.or_else(|| (wanted != after).then_some((wanted.x, wanted.y))) {
        window.set_position(desktop_position(x, y))?;
    }
    Ok(landed)
}

/// The size the window has, or takes as soon as it can.
fn taking(has: Size) -> Size {
    coming().unwrap_or(has)
}

/// Where the window goes with its content while one form becomes another, on the desktop: from `from`, by `by`; and the
/// `size` it has for that.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Way {
    from: (f64, f64),
    by: (f64, f64),
    size: Size,
}

/// The window made big enough to hold what it shows now (`content`) and what it goes to (`to`), at the same top left
/// corner: between the two only the page moves, and what it does not cover is transparent. It never shrinks here: the
/// page asks for the exact size at the end (`resize_window`). Past its screen's edge, it says how far the window goes
/// back on the way, by the resize's own rule (`place_window`), where windows can go back ([`kept_in`]).
#[tauri::command]
pub async fn stretch_window(window: Window, content: Size, to: Size, stays: Option<Stays>) -> Result<Way, String> {
    #[cfg(feature = "control")]
    {
        crate::control::hold::pause(crate::control::hold::At::Before).await;
        if crate::control::hold::refused() {
            return Err("refused".into());
        }
    }
    let way = or_whole(&window, stretch(&window, content, to, stays.unwrap_or_default()).await);
    #[cfg(feature = "control")]
    crate::control::hold::pause(crate::control::hold::At::After).await;
    way
}

async fn stretch(window: &Window, content: Size, to: Size, stays: Stays) -> tauri::Result<Way> {
    let unit = page_unit(window)?;
    let place = window_frame(window)?;
    let sized = |size: Size| Frame { width: size.width * unit, height: size.height * unit, ..place };
    let on = kept_in(window)?;
    let goes = if places() { stays.moved(sized(content), sized(to), unit) } else { place };
    let end = on.and_then(|area| pulled_back(sized(content), Frame { x: goes.x, y: goes.y, ..sized(to) }, area)).unwrap_or((goes.x, goes.y));
    let now = inner(window)?;
    let both = Size { width: now.width.max(to.width), height: now.height.max(to.height) };
    let has = if both.near(now) {
        // No size to give, but a drag from before it counts no more here either: one on the way is the person's (`landOn`).
        crate::pointer::program_asks(now, both);
        outline(window, Some(content))?;
        now
    } else {
        land(window, both, content).await?.0
    };
    Ok(Way { from: (place.x, place.y), by: (end.0 - place.x, end.1 - place.y), size: taking(has) })
}

/// The window at `to` in one step, its top `up` px higher (lower, under 0), with the page that plays where it was on the
/// screen: the room for an ad over and under the clip, or that room given back. As much of `up` as its screen has; on one
/// with no room for all of the window under it, higher. Where no window goes where it asks to be, none. Answers with how
/// far up its top really went, in the page's pixels. A border in the person's hand is an error, as is a minimized window, and nothing changes.
#[tauri::command]
pub async fn ad_room(window: Window, to: Size, up: f64) -> Result<f64, String> {
    room_for_ad(&window, to, up).await.map_err(|error| error.to_string())
}

/// How far up [`ad_room`] would take the window's top now: Linea's page draws by it as the window grows, before it is told.
#[tauri::command]
pub fn ad_lift(window: Window, to: Size, up: f64) -> Result<f64, String> {
    ad_way(&window, to, up).map(|(before, after, unit)| (before.y - after.y) / unit).map_err(|error| error.to_string())
}

/// Linea's page is painted at the size [`ad_room`] gave it: what stayed under the clip until then goes (`foot`).
#[tauri::command]
pub async fn ad_drawn(window: Window) -> Result<(), String> {
    crate::foot::painted(&window).map_err(|error| error.to_string())
}

/// Where the window is, where it goes for an ad, and the unit of both.
fn ad_way(window: &Window, to: Size, up: f64) -> tauri::Result<(Frame, Frame, f64)> {
    let unit = page_unit(window)?;
    let on = kept_in(window)?;
    let before = window_frame(window)?;
    let after = Frame { y: before.y - if places() { up * unit } else { 0.0 }, width: to.width * unit, height: to.height * unit, ..before };
    let after = match on.and_then(|area| pulled_back(before, after, area)) {
        Some((x, y)) => Frame { x, y, ..after },
        None => after,
    };
    Ok((before, after, unit))
}

async fn room_for_ad(window: &Window, to: Size, up: f64) -> tauri::Result<f64> {
    let (before, after, unit) = ad_way(window, to, up)?;
    #[cfg(target_os = "macos")]
    let (before, after, unit) = if (before.y - after.y).abs() > 0.5 {
        crate::foot::taken(window, &before, &after, unit).await;
        let now = ad_way(window, to, up)?;
        if now.0 != before {
            // The person moved it meanwhile, and the picture is of where it was.
            window.run_on_main_thread(crate::foot::lets_go)?;
        }
        now
    } else {
        (before, after, unit)
    };
    let main = window.clone();
    crate::ytmusic::on_main(window, move || {
        if drag(&main).is_some_and(Drag::goes_on) {
            crate::foot::lets_go();
            return Err(std::io::Error::other("the border is in the person's hand").into());
        }
        // Minimized since the page asked: `give` has a size for it once it is back, and its stub is not to be moved.
        if sizeless(&main) {
            crate::foot::lets_go();
            return Err(std::io::Error::other("the window is minimized").into());
        }
        crate::pointer::program_asks(inner_now(&main)?, to);
        if (before.y - after.y).abs() > 0.5 {
            crate::foot::stays(&main, &before, &after, unit);
        }
        // The window and the page in it go by two calls: from the start of one of the screen's frames, both are in the next.
        #[cfg(windows)]
        // SAFETY: it takes nothing, and only waits.
        unsafe {
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
        }
        #[cfg(target_os = "linux")]
        drawn_stays(&main, true)?;
        let gone = crate::ytmusic::stays_as(&main, ((before.x - after.x) / unit, (before.y - after.y) / unit), || put_whole(&main, before, after));
        if gone.is_err() {
            crate::foot::lets_go();
        }
        #[cfg(target_os = "macos")]
        crate::foot::gone();
        gone
    })?;
    let asked = Instant::now();
    while !inner(window)?.near(to) && asked.elapsed() < LANDS_WITHIN {
        tokio::time::sleep(LOOK_EVERY).await;
    }
    #[cfg(target_os = "linux")]
    {
        let main = window.clone();
        crate::ytmusic::on_main(window, move || {
            if !inner_now(&main)?.near(to) {
                crate::foot::lets_go();
            }
            drawn_stays(&main, false)
        })?;
    }
    // Minimized meanwhile, it says where its stub is.
    let y = if sizeless(window) { after.y } else { window_frame(window)?.y };
    Ok((before.y - y) / unit)
}

/// [`inner`], from the main thread itself.
fn inner_now(window: &Window) -> tauri::Result<Size> {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Some(surface) = window.gtk_window()?.window() {
            return Ok(Size { width: surface.width().into(), height: surface.height().into() });
        }
    }
    Ok(Size::from(window.inner_size()?.to_logical::<f64>(window.scale_factor()?)))
}

/// Place and size in one call to the system, on the main thread: in two, a frame of the window between them would show.
#[cfg(target_os = "macos")]
fn put_whole(window: &Window, before: Frame, after: Frame) -> tauri::Result<()> {
    use objc2_app_kit::NSWindow;
    // SAFETY: the window's own NSWindow, alive as long as it; this is the main thread.
    let ns_window = unsafe { &*window.ns_window()?.cast::<NSWindow>() };
    let mut frame = ns_window.frame();
    // From its foot up: its top goes by what `after` says of it.
    let top = frame.origin.y + frame.size.height + (before.y - after.y);
    frame.origin.x += after.x - before.x;
    frame.size.width = after.width;
    frame.size.height = after.height;
    frame.origin.y = top - after.height;
    ns_window.setFrame_display(frame, false);
    Ok(())
}

#[cfg(windows)]
fn put_whole(window: &Window, _before: Frame, after: Frame) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    let (outer, inner) = (window.outer_size()?, window.inner_size()?);
    let border = |outer: u32, inner: u32| outer.saturating_sub(inner) as i32;
    let whole = |side: f64| side.round() as i32;
    let (width, height) = (whole(after.width) + border(outer.width, inner.width), whole(after.height) + border(outer.height, inner.height));
    // SAFETY: the window's own handle, alive as long as it; this is its thread.
    let put = unsafe { SetWindowPos(window.hwnd()?.0.cast(), std::ptr::null_mut(), whole(after.x), whole(after.y), width, height, SWP_NOACTIVATE | SWP_NOZORDER) };
    if put == 0 { Err(std::io::Error::last_os_error().into()) } else { Ok(()) }
}

/// GTK's own two calls are two to the X server: `gtk_window_move` moves the window at once, and `gtk_window_resize` waits for the next
/// layout, with the window drawn meanwhile as it was, off by all that it moved (measured: the clip 48 px lower for a frame).
#[cfg(target_os = "linux")]
fn put_whole(window: &Window, _before: Frame, after: Frame) -> tauri::Result<()> {
    use gtk::prelude::WidgetExt;
    let size = LogicalSize::new(after.width, after.height);
    let Some(surface) = window.gtk_window()?.window().filter(|_| places()) else { return window.set_size(size) };
    let whole = |side: f64| side.round() as i32;
    surface.move_resize(whole(after.x), whole(after.y), whole(after.width), whole(after.height));
    Ok(())
}

/// What is drawn of the window stays where it is on the screen as it takes another place and size (`still`), until GTK draws it anew:
/// the X server keeps it by the window's top left corner, by GTK's own word, and that is what moves here.
#[cfg(target_os = "linux")]
fn drawn_stays(window: &Window, still: bool) -> tauri::Result<()> {
    use gtk::prelude::{Cast, WidgetExt};
    use x11::xlib::{CWBitGravity, NorthWestGravity, StaticGravity, XChangeWindowAttributes, XSetWindowAttributes};
    let Some(surface) = window.gtk_window()?.window() else { return Ok(()) };
    let (Ok(display), Ok(surface)) = (surface.display().downcast::<gdkx11::X11Display>(), surface.downcast::<gdkx11::X11Window>()) else { return Ok(()) };
    // SAFETY: the display and the window are GTK's own, alive on its thread, where this runs; of the attributes only the one named is read.
    unsafe {
        let mut asked: XSetWindowAttributes = std::mem::zeroed();
        asked.bit_gravity = if still { StaticGravity } else { NorthWestGravity };
        XChangeWindowAttributes(display.xdisplay(), surface.xid(), CWBitGravity, &mut asked);
    }
    Ok(())
}

/// Whether the desktop frames the window by itself (`Desktop::frames`): Linux's alone.
fn framed() -> bool {
    #[cfg(target_os = "linux")]
    return crate::desktop::desktop().frames;
    #[cfg(not(target_os = "linux"))]
    false
}

/// Whether a window goes where it asks to be (`Desktop::places`): everywhere but on some of Linux's desktops.
fn places() -> bool {
    #[cfg(target_os = "linux")]
    return crate::desktop::desktop().places;
    #[cfg(not(target_os = "linux"))]
    true
}

fn outline(_window: &Window, _content: Option<Size>) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    crate::outline::set(_window, _content)?;
    Ok(())
}

/// A size that failed leaves no way under it: the window is all content again.
fn or_whole<T>(window: &Window, sized: tauri::Result<T>) -> Result<T, String> {
    if sized.is_err() {
        let _ = outline(window, None);
    }
    sized.map_err(|error| error.to_string())
}

/// What the page draws of the window at this step of its way, where the desktop frames it ([`framed`]); with none, all of it:
/// the way is over and the window keeps the size it has.
#[tauri::command]
pub fn outline_window(window: Window, content: Option<Size>) -> Result<(), String> {
    outline(&window, content).map_err(|error| error.to_string())
}

/// The window's top left corner at `x`, `y` of the desktop, on its way (`stretch_window`). Once the person takes its border
/// (the way began with no drag, `program_asks`) it is theirs, and no step of the way pulls it from the hand.
#[tauri::command]
pub fn place_window(window: Window, x: f64, y: f64) -> Result<(), String> {
    if drag(&window).is_some() {
        return Ok(());
    }
    window.set_position(desktop_position(x, y)).map_err(|error| error.to_string())
}

/// The window at `frame` at once, where nothing pulls it back: the strip on the browser's video, and its way home
/// (`attached`). It is asked for whatever the window says of itself: a size asked for a moment ago may still be on its way.
pub fn put(window: &Window, frame: Frame) -> tauri::Result<()> {
    window.set_position(desktop_position(frame.x, frame.y))?;
    let (outer, inner) = (window.outer_size()?, window.inner_size()?);
    give(window, page_size(frame, (outer, inner), window.scale_factor()?))
}

/// The page's size in a window that is `frame` whole: a border of the system's, if there is one, is the window's and not the
/// page's (`now`, the whole window and its page as they are).
fn page_size(frame: Frame, now: (PhysicalSize<u32>, PhysicalSize<u32>), scale: f64) -> Size {
    let border = |outer: u32, inner: u32| f64::from(outer.saturating_sub(inner)) / scale;
    let page = if cfg!(windows) { scale } else { 1.0 };
    Size { width: frame.width / page - border(now.0.width, now.1.width), height: frame.height / page - border(now.0.height, now.1.height) }
}

/// As [`put`], for a window that is to stay there: nothing is asked of one that is there already.
pub fn keep(window: &Window, frame: Frame) -> tauri::Result<()> {
    if window_frame(window)?.is(frame) { Ok(()) } else { put(window, frame) }
}

/// [`put`], and the page's size once the window has it.
pub async fn put_there(window: &Window, frame: Frame) -> tauri::Result<Size> {
    // From before the window goes: the other screen's scale may come at any moment after it does, and [`put`] may have
    // gone by this one.
    let mut scale = window.scale_factor()?;
    put(window, frame)?;
    let asked = Instant::now();
    while !window_frame(window)?.is(frame) && asked.elapsed() < LANDS_WITHIN {
        tokio::time::sleep(LOOK_EVERY).await;
        // On a screen of another scale the size asked for was another.
        let now = window.scale_factor()?;
        if now != scale {
            scale = now;
            put(window, frame)?;
        }
    }
    inner(window)
}

/// `frame`, or the same size in the middle of the window's screen, when the one it was on is gone.
pub fn in_reach(window: &Window, frame: Frame) -> Frame {
    let screens: Vec<Frame> = window.available_monitors().unwrap_or_default().iter().filter_map(work_area).collect();
    let here = window.current_monitor().ok().flatten().as_ref().and_then(work_area);
    reached(frame, &screens, here)
}

/// As much of it as a hand can take is on some screen.
const REACH: f64 = 24.0;

fn reached(frame: Frame, screens: &[Frame], here: Option<Frame>) -> Frame {
    let on = |area: &Frame| {
        let shared = |at: f64, long: f64, area_at: f64, area_long: f64| (at + long).min(area_at + area_long) - at.max(area_at);
        shared(frame.x, frame.width, area.x, area.width) >= REACH && shared(frame.y, frame.height, area.y, area.height) >= REACH
    };
    match here {
        Some(area) if !screens.iter().any(on) => {
            Frame { x: area.x + ((area.width - frame.width) / 2.0).max(0.0), y: area.y + ((area.height - frame.height) / 2.0).max(0.0), ..frame }
        }
        _ => frame,
    }
}

/// A point of the desktop's one space ([`desktop_unit`]), as tao takes it.
fn desktop_position(x: f64, y: f64) -> Position {
    if cfg!(windows) {
        PhysicalPosition::new(x.round() as i32, y.round() as i32).into()
    } else {
        LogicalPosition::new(x, y).into()
    }
}

/// What the page decides the window's size from (`src/player/modeWindow.ts`), all of one moment: its own `resize`
/// events come late, and only say that something changed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WindowNow {
    size: Size,
    /// The size the program asked for that the window does not have yet.
    coming: Option<Size>,
    /// The biggest window its screen holds; `None` when the system does not say which screen it is on.
    room: Option<Size>,
    /// The window can follow the content after a drag: the system tells when the person lets go of the border.
    follows: bool,
    /// The person's drag of the border, the only size they choose.
    drag: Option<Drag>,
    /// The desktop rounds the window's corners and draws around it: the page does neither, and says on the way how far it goes.
    framed: bool,
}

/// A plain (not async) command: it runs on the main thread, which GTK asks for (`pointer::tells_release`).
#[tauri::command]
pub fn window_now(window: Window) -> Result<WindowNow, String> {
    // The work area in the page's pixels. On Windows those are real pixels over the window's own scale.
    let room = window.current_monitor().ok().flatten().as_ref().and_then(work_area).map(|area| {
        let page = if cfg!(windows) { window.scale_factor().unwrap_or(1.0) } else { 1.0 };
        Size { width: area.width / page, height: area.height / page }
    });
    let size = inner(&window).map_err(|error| error.to_string())?;
    let coming = coming().filter(|coming| !coming.near(size));
    Ok(WindowNow { size, coming, room, follows: tells_release(&window), drag: drag(&window), framed: framed() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
        Frame { x, y, width, height }
    }

    const SCREEN: Frame = Frame { x: 0.0, y: 25.0, width: 1512.0, height: 900.0 };

    #[test]
    fn what_stays_of_a_window_that_takes_another_size_is_its_right_end_or_what_is_so_far_down() {
        let (small, wide) = (frame(300.0, 100.0, 600.0, 600.0), frame(300.0, 100.0, 800.0, 450.0));
        assert_eq!(Stays::default().moved(small, wide, 1.0), wide);
        assert_eq!(Stays { right: true, down: 0.0 }.moved(small, wide, 1.0), frame(100.0, 100.0, 800.0, 450.0));
        assert_eq!(Stays { right: true, down: 0.0 }.moved(wide, small, 1.0), frame(500.0, 100.0, 600.0, 600.0));
        assert_eq!(Stays { right: false, down: 48.0 }.moved(small, wide, 2.0), frame(300.0, 196.0, 800.0, 450.0), "a page's pixel is two of a 200% screen on Windows");
        // To the left of its screen's start it does not go.
        let near = frame(100.0, 100.0, 600.0, 600.0);
        assert_eq!(pulled_back(near, Stays { right: true, down: 0.0 }.moved(near, frame(100.0, 100.0, 800.0, 450.0), 1.0), SCREEN), Some((0.0, 100.0)));
    }

    #[test]
    fn the_room_for_an_ad_is_as_much_over_the_window_as_its_screen_has() {
        let with_room = |y: f64| {
            let (before, after) = (frame(100.0, y, 800.0, 450.0), frame(100.0, y - 48.0, 800.0, 647.0));
            pulled_back(before, after, SCREEN).map_or(after.y, |(_, y)| y)
        };
        assert_eq!(with_room(200.0), 152.0);
        assert_eq!(with_room(45.0), 25.0, "20 px of the 48");
        assert_eq!(with_room(25.0), 25.0, "none: it grows down alone");
        assert_eq!(with_room(400.0), 278.0, "no room under it: higher");
    }

    #[test]
    fn a_window_put_back_never_grows_by_its_border() {
        let whole = frame(0.0, 0.0, 380.0, 600.0);
        let size = |width, height| PhysicalSize::new(width, height);
        assert_eq!(page_size(whole, (size(320, 72), size(320, 72)), 1.0), Size { width: 380.0, height: 600.0 });
        assert_eq!(page_size(whole, (size(336, 80), size(320, 72)), 1.0), Size { width: 364.0, height: 592.0 });
    }

    #[test]
    fn a_window_that_grew_past_the_edge_comes_back_by_that_much() {
        // Room to grow: it stays.
        assert_eq!(pulled_back(frame(100.0, 100.0, 960.0, 560.0), frame(100.0, 100.0, 1172.0, 560.0), SCREEN), None);
        // 160 past the right edge.
        assert_eq!(pulled_back(frame(500.0, 100.0, 960.0, 560.0), frame(500.0, 100.0, 1172.0, 560.0), SCREEN), Some((340.0, 100.0)));
        // Nothing playing, in the bottom right corner: the YouTube mode opens whole on the screen.
        assert_eq!(pulled_back(frame(1192.0, 625.0, 320.0, 300.0), frame(1192.0, 625.0, 960.0, 480.0), SCREEN), Some((552.0, 445.0)));
        // Already partly out: back by the growth only.
        assert_eq!(pulled_back(frame(700.0, 100.0, 960.0, 560.0), frame(700.0, 100.0, 1172.0, 560.0), SCREEN), Some((488.0, 100.0)));
        // Never past the screen's own start.
        assert_eq!(pulled_back(frame(10.0, 30.0, 1400.0, 560.0), frame(10.0, 30.0, 1600.0, 560.0), SCREEN), Some((0.0, 30.0)));
        // A window that grew upwards (its foot held) comes down.
        assert_eq!(pulled_back(frame(100.0, 100.0, 960.0, 300.0), frame(100.0, -80.0, 960.0, 480.0), SCREEN), Some((100.0, 25.0)));
    }

    #[test]
    fn a_refused_or_smaller_size_never_moves_the_window() {
        let out = frame(1000.0, 700.0, 960.0, 560.0);
        assert_eq!(pulled_back(out, out, SCREEN), None);
        assert_eq!(pulled_back(out, frame(1000.0, 700.0, 320.0, 300.0), SCREEN), None);
        // Refused in part: only what it really grew counts.
        assert_eq!(pulled_back(frame(500.0, 100.0, 960.0, 560.0), frame(500.0, 100.0, 1012.0, 560.0), SCREEN), None);
    }

    #[test]
    fn a_screen_left_of_the_main_one_or_at_another_scale_is_its_own_place() {
        // Windows, in real pixels: a 200% screen that starts 1920 px in, after a 100% one.
        let second = frame(1920.0, 0.0, 3840.0, 2080.0);
        assert_eq!(pulled_back(frame(3800.0, 100.0, 1920.0, 960.0), frame(3800.0, 100.0, 2344.0, 1120.0), second), Some((3416.0, 100.0)));
        assert_eq!(pulled_back(frame(1960.0, 100.0, 1920.0, 960.0), frame(1960.0, 100.0, 2344.0, 1120.0), second), None);
        // A screen at the left of the main one starts under 0.
        let left = frame(-1440.0, 0.0, 1440.0, 900.0);
        assert_eq!(pulled_back(frame(-500.0, 10.0, 320.0, 300.0), frame(-500.0, 10.0, 960.0, 480.0), left), Some((-960.0, 10.0)));
    }

    #[test]
    fn a_screen_unplugged_while_the_size_landed_never_takes_the_window_back() {
        // Nothing playing on the second screen; the YouTube mode opens, and the system moves the window to the main one.
        let second = frame(1512.0, 0.0, 1920.0, 1080.0);
        let before = frame(1700.0, 100.0, 320.0, 300.0);
        let pulled = |after: Frame, screens: &[Frame], now: Option<Frame>| held_to(before, Some(second), screens, now).and_then(|(before, area)| pulled_back(before, after, area));
        assert_eq!(pulled(frame(200.0, 100.0, 960.0, 480.0), &[SCREEN], Some(SCREEN)), None);
        // Put by the main one's edge, it is whole there.
        assert_eq!(pulled(frame(1100.0, 100.0, 960.0, 480.0), &[SCREEN], Some(SCREEN)), Some((552.0, 100.0)));
        // No screen left to ask about: it stays where the system put it.
        assert_eq!(pulled(frame(200.0, 100.0, 960.0, 480.0), &[], None), None);
        // Still there: held to it, even when the growth put most of the window on the next screen.
        let across = frame(2900.0, 100.0, 960.0, 480.0);
        let next = frame(3432.0, 0.0, 1920.0, 1080.0);
        assert_eq!(pulled(across, &[second, next], Some(next)), Some((2472.0, 100.0)));
    }

    #[test]
    fn a_screen_that_is_gone_has_no_area() {
        assert_eq!(real_area(frame(0.0, 0.0, 0.0, 0.0)), None);
        assert_eq!(real_area(SCREEN), Some(SCREEN));
        // Unknown before the resize: nothing holds the window.
        assert_eq!(held_to(frame(1700.0, 100.0, 320.0, 300.0), None, &[SCREEN], Some(SCREEN)), None);
    }

    #[test]
    fn a_window_goes_back_to_its_place_unless_no_screen_has_it_any_more() {
        let second = frame(1512.0, 0.0, 1920.0, 1080.0);
        let there = frame(1700.0, 100.0, 320.0, 300.0);
        assert_eq!(reached(there, &[SCREEN, second], Some(SCREEN)), there);
        assert_eq!(reached(there, &[SCREEN], Some(SCREEN)), frame(596.0, 325.0, 320.0, 300.0));
        // Left partly out by the person, it is still theirs to take.
        let out = frame(1480.0, 100.0, 320.0, 300.0);
        assert_eq!(reached(out, &[SCREEN], Some(SCREEN)), out);
        assert_eq!(reached(there, &[], None), there, "no screen to ask about");
    }

    #[test]
    fn the_window_and_its_screen_are_read_in_one_space() {
        // The same place, read from a window at 200% and from a screen at 100%, as tao gives them.
        let window = frame_in(desktop_unit(2.0), PhysicalPosition::new(3000, 200), tauri::PhysicalSize::new(1920, 960));
        let screen = frame_in(desktop_unit(1.0), PhysicalPosition::new(1512, 0), tauri::PhysicalSize::new(1920, 1080));
        if cfg!(windows) {
            assert_eq!((window.x, screen.x), (3000.0, 1512.0));
        } else {
            assert_eq!(window, frame(1500.0, 100.0, 960.0, 480.0));
            assert_eq!(screen, frame(1512.0, 0.0, 1920.0, 1080.0));
        }
    }
}
