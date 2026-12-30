//! What WebKitGTK needs to put one webview over another in the same window (docs/spikes/ytmusic/results.md).
use gtk::cairo::{Context, Format, ImageSurface};
use gtk::glib::translate::{from_glib_none, IntoGlib, ToGlibPtr};
use gtk::glib::{gobject_ffi, Propagation};
use gtk::prelude::{Cast, ContainerExt, StaticType, WidgetExt};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Position, Size, Webview, WebviewBuilder, Window, Wry};
use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};

/// The page's `navigator.onLine` is GLib's, which asks NetworkManager where it runs: on a machine whose network it does not
/// manage that is "offline" for good (measured), and Linea would give up a song that only buffers. The kernel's
/// routes know. Before anything else runs: WebKit's processes get it from this one.
pub fn ask_the_kernel_for_the_network() {
    const CHOICE: &str = "GIO_USE_NETWORK_MONITOR";
    if std::env::var_os(CHOICE).is_none() {
        std::env::set_var(CHOICE, "netlink");
    }
}

/// `Window::add_child` of a webview that draws without acceleration, alone among the app's: with it, WebKitGTK 2.52 shows a
/// frame of the song before as the page comes into the window, and the video up to 27 px low while the window changes
/// size (both measured).
///
/// It has to be born so. WebKit's process makes the page with the settings of its first load, and a page made
/// accelerated leaves that mode at its next change of size, in the middle of the very update that it is drawing for that
/// size: the process dies (`ThreadedCompositor::setSize` of a compositor that is gone, 20 of 20 at the first opening of
/// the app). wry gives the webview its first address as it builds it, so the setting is changed in between, as the
/// webview is put in the window.
pub fn add_soft(window: &Window, builder: WebviewBuilder<Wry>, position: impl Into<Position>, size: impl Into<Size>) -> tauri::Result<Webview> {
    let (into, position, size) = (window.clone(), position.into(), size.into());
    super::on_main(window, move || {
        let _softened = Softened::new();
        into.add_child(builder, position, size)
    })
}

/// While it lives, on GTK's thread, every webview put in a container draws without acceleration from then on.
struct Softened {
    signal: u32,
    hook: std::ffi::c_ulong,
}

impl Softened {
    fn new() -> Self {
        // SAFETY: GtkWidget's class is there, since a window is, and with it its signal; the hook has no data.
        unsafe {
            let signal = gobject_ffi::g_signal_lookup(c"parent-set".as_ptr(), gtk::Widget::static_type().into_glib());
            Softened { signal, hook: gobject_ffi::g_signal_add_emission_hook(signal, 0, Some(soften), std::ptr::null_mut(), None) }
        }
    }
}

impl Drop for Softened {
    fn drop(&mut self) {
        // SAFETY: the hook that `new` added, removed once.
        unsafe { gobject_ffi::g_signal_remove_emission_hook(self.signal, self.hook) }
    }
}

/// # Safety
/// GObject calls it, as a hook of `parent-set`: the first of `values` is the widget.
unsafe extern "C" fn soften(_: *mut gobject_ffi::GSignalInvocationHint, _: u32, values: *const gobject_ffi::GValue, _: gtk::glib::ffi::gpointer) -> gtk::glib::ffi::gboolean {
    let widget: gtk::glib::Value = from_glib_none(values);
    if let Some(settings) = widget.get::<webkit2gtk::WebView>().ok().and_then(|webview| WebViewExt::settings(&webview)) {
        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
    }
    gtk::glib::ffi::GTRUE
}

/// The radii of a webview's corners, from the top left one and clockwise, which its owner may change.
pub type Corners = Arc<[AtomicU32; 4]>;

/// The window's top goes up by `by` for an ad (down, under 0, as it ends), and with it the corner Linea's page is drawn from: what it
/// showed is drawn as much lower, where it was on the screen, until WebKit has a picture of the page as it is then. From the moment
/// the window is asked to go, as the clip is: GTK may draw once more before it hears that the window went, and what it draws is then on
/// the one that did (measured, 2 of 40 ways, when it waited for the page's new size). It is over by itself in the time a picture may take
/// ([`Settled::WITHIN`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lowered {
    by: i32,
    /// How tall what the page shows is, with an ad and without: in the window with the room of one it begins `by` px down.
    rest: i32,
    since: Instant,
}

impl Lowered {
    /// Whether a picture whose last painted row is the `foot`th is still the one from before: what the page shows begins at its top there as
    /// the ad comes, and `by` px down as it ends.
    fn is_late(&self, foot: i32) -> bool {
        (foot <= self.rest) == (self.by > 0)
    }

    /// Where the last row is while nothing moved on the screen, whichever picture it is of.
    #[cfg(any(test, feature = "control"))]
    fn foot(&self) -> i32 {
        self.rest + self.by.max(0)
    }
}

thread_local! {
    /// Of Linea's own page, on GTK's thread.
    static LOWERED: Cell<Option<Lowered>> = const { Cell::new(None) };
}

/// Linea's page, which shows what is `rest` px tall, has its last picture `by` px lower (higher, under 0) until there is one of the size
/// it is about to take.
pub fn lowers(by: f64, rest: f64) {
    LOWERED.set(Some(Lowered { by: by.round() as i32, rest: rest.round() as i32, since: Instant::now() }));
}

/// It is drawn from its corner again.
pub fn lowers_no_more() {
    LOWERED.set(None);
}

/// WebKitGTK clears a transparent webview's place before it draws: the desktop would show there, not the webview under
/// it, whichever of the two that is. So it draws on a surface of its own, painted over what is there (a cairo group is not enough: accelerated, it draws
/// that one 50 px off). `corners` rounds them, from the top left one and clockwise: a CSS `clip-path` stops an accelerated video.
///
/// The surface is the processor's: an accelerated webview brings its whole picture back from the graphics card for it, at
/// every frame. Linea's own page is that one, and it is only drawn so while another webview has a place in common with it, over it
/// or under it ([`shares`]), and while a picture of it may be cut ([`Settled`]): not as the window grows for a change of form,
/// whose every frame it was.
pub fn draw_apart(webview: &Webview, corners: Corners) -> tauri::Result<()> {
    webview.with_webview(move |webview| {
        let settled = Rc::new(Cell::new(None));
        let at_size = settled.clone();
        // Every size the page is given counts, drawn at or not: WebKit makes a picture of any of them.
        webview.inner().connect_size_allocate(move |_, place| at_size.set(Some(Settled::next(at_size.get(), (place.width(), place.height()), Instant::now()))));
        // GTK undoes after each handler what it did to the context, so all of it is done in this one, and the widget's own
        // drawing does not run again.
        webview.inner().connect_draw(move |view, context| {
            let now = Settled::next(settled.get(), (view.allocated_width(), view.allocated_height()), Instant::now());
            settled.set(Some(now));
            let cut = now.cut(Instant::now());
            let lowered = LOWERED.get().filter(|lowered| is_linea(view) && lowered.since.elapsed() < Settled::WITHIN);
            if is_linea(view) && cut.is_none() && lowered.is_none() && !shares(view) {
                return Propagation::Proceed;
            }
            let height = cut.unwrap_or(view.allocated_height());
            let radii = [0, 1, 2, 3].map(|corner| f64::from(corners[corner].load(Ordering::Relaxed)));
            if draw(view, context, radii, height, lowered).is_ok() { Propagation::Stop } else { Propagation::Proceed }
        });
        webview.inner().queue_draw();
    })
}

/// The window's webviews are drawn from the lowest up, by the order of their own windows, which is what `order::raise` changes and the
/// pointer goes by. GTK draws a container's children in the order they were put there, whatever their windows' (measured: the
/// pointer was Linea's, and the video hid its controls). Once, for the container `linea` is in.
pub fn draws_in_order(linea: &Webview) -> tauri::Result<()> {
    linea.with_webview(|webview| {
        let Some(container) = webview.inner().parent().and_then(|parent| parent.downcast::<gtk::Container>().ok()) else {
            return tracing::warn!("the window's webviews have no container: the video would hide what is over it");
        };
        container.connect_draw(|container, context| {
            let children = container.children();
            let own = |child: &gtk::Widget| child.window().filter(|_| child.has_window());
            let Some(parent) = children.iter().find_map(own).and_then(|own| own.parent()) else { return Propagation::Proceed };
            // `gdk_window_get_children`: from the top one down.
            let order = parent.children();
            let place = |child: &gtk::Widget| own(child).and_then(|own| order.iter().position(|one| one == &own));
            let mut children: Vec<_> = children.into_iter().map(|child| (place(&child), child)).collect();
            // One with no window of its own is part of the container's, under them all.
            children.sort_by_key(|(place, _)| std::cmp::Reverse(place.unwrap_or(usize::MAX)));
            for (_, child) in &children {
                container.propagate_draw(child, context);
            }
            Propagation::Stop
        });
    })
}

/// The size a webview has, since when it changed to it, and the tallest of those it had on the way there. Until WebKit has a
/// picture of the new size it draws the last one, and an accelerated page's it draws upside down, cut by the place to draw as if that
/// were upside down too (`AcceleratedBackingStore::Buffer::paint`, WebKitGTK 2.52.6): of a picture taller than the place, the
/// top is left out by all that it is taller, and the desktop shows there (measured: at every shrink, 300 px of 800 to 500). On a
/// surface as tall as the picture nothing is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Settled {
    size: (i32, i32),
    changed: Option<Instant>,
    tallest: i32,
}

impl Settled {
    /// More than the frames of a new size take to come, on a busy computer too.
    const WITHIN: Duration = Duration::from_secs(1);

    /// The first size it is seen at is no change.
    fn next(was: Option<Settled>, size: (i32, i32), now: Instant) -> Settled {
        match was {
            Some(was) if was.size == size => was,
            Some(was) => Settled { size, changed: Some(now), tallest: size.1.max(if was.changes(now) { was.tallest } else { was.size.1 }) },
            None => Settled { size, changed: None, tallest: size.1 },
        }
    }

    fn changes(&self, now: Instant) -> bool {
        self.changed.is_some_and(|changed| now.duration_since(changed) < Self::WITHIN)
    }

    /// The height of the surface that cuts nothing, while there may be a picture taller than the view.
    fn cut(&self, now: Instant) -> Option<i32> {
        (self.changes(now) && self.tallest > self.size.1).then_some(self.tallest)
    }
}

/// Linea's own page: the first webview its window had.
fn is_linea(view: &webkit2gtk::WebView) -> bool {
    view.parent().and_then(|parent| parent.downcast::<gtk::Container>().ok()).and_then(|parent| parent.children().into_iter().next()).is_some_and(|first| &first == view.upcast_ref::<gtk::Widget>())
}

/// Whether another webview is seen where `view` is, by where GTK has them as it draws: one out of the window is not.
fn shares(view: &webkit2gtk::WebView) -> bool {
    let Some(parent) = view.parent().and_then(|parent| parent.downcast::<gtk::Container>().ok()) else { return false };
    let here = view.allocation();
    parent.children().iter().any(|other| other != view.upcast_ref::<gtk::Widget>() && other.is_mapped() && here.intersect(&other.allocation()).is_some())
}

/// How many rows of the picture there are down to the last one painted, by the middle of each: Linea's background goes from edge to edge.
fn foot(surface: &ImageSurface) -> i32 {
    let (stride, middle, mut rows) = (surface.stride() as usize, surface.width() as usize / 2 * 4, 0);
    let read = surface.with_data(|data| {
        let painted = |row: &[u8]| row.get(middle..middle + 4).is_some_and(|pixel| u32::from_ne_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]) >> 24 > 0);
        rows = data.chunks(stride).rposition(painted).map_or(0, |last| last as i32 + 1);
    });
    if read.is_ok() { rows } else { 0 }
}

/// `tall` is the surface's height, the view's own or more ([`Settled`]): what is past the view is not painted.
fn draw(view: &webkit2gtk::WebView, context: &Context, radii: [f64; 4], tall: i32, lowered: Option<Lowered>) -> Result<(), gtk::cairo::Error> {
    let (width, height, scale) = (view.allocated_width(), view.allocated_height(), view.scale_factor());
    let surface = ImageSurface::create(Format::ARgb32, width * scale, tall * scale)?;
    surface.set_device_scale(f64::from(scale), f64::from(scale));
    let own = Context::new(&surface)?;
    let widget: &gtk::Widget = view.upcast_ref();
    let widget: *mut gtk::ffi::GtkWidget = widget.to_glib_none().0;
    // SAFETY: a live GtkWidget's class is a GtkWidgetClass, and its `draw` is what GTK itself calls after the handlers.
    unsafe {
        let class = (*widget.cast::<gobject_ffi::GTypeInstance>()).g_class.cast::<gtk::ffi::GtkWidgetClass>();
        if let Some(draw) = (*class).draw {
            draw(widget, own.to_raw_none());
        }
    }
    drop(own);
    surface.flush();
    let foot = lowered.map_or(0, |_| foot(&surface) / scale);
    let late = lowered.filter(|lowered| lowered.is_late(foot));
    if lowered.is_some() && late.is_none() {
        lowers_no_more();
        // All of it: WebKit may have asked only for what is new in its picture.
        view.queue_draw();
    }
    let down = late.map_or(0, |late| late.by);
    #[cfg(feature = "control")]
    if let Some(lowered) = lowered {
        crate::control::seen::note_foot((foot + down - lowered.foot()).abs() <= 1);
    }
    if radii.iter().any(|&radius| radius > 0.0) {
        round(context, f64::from(width), f64::from(height), radii);
    }
    context.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
    context.clip();
    context.set_source_surface(&surface, 0.0, f64::from(down))?;
    context.paint()
}

/// Nothing is drawn past the corners.
fn round(context: &Context, width: f64, height: f64, [top_left, top_right, bottom_right, bottom_left]: [f64; 4]) {
    let quarter = std::f64::consts::FRAC_PI_2;
    context.new_path();
    context.arc(width - top_right, top_right, top_right, -quarter, 0.0);
    context.arc(width - bottom_right, height - bottom_right, bottom_right, 0.0, quarter);
    context.arc(bottom_left, height - bottom_left, bottom_left, quarter, 2.0 * quarter);
    context.arc(top_left, top_left, top_left, 2.0 * quarter, 3.0 * quarter);
    context.close_path();
    context.clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_settled_at_its_first_size_and_a_while_after_each_new_one() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let first = Settled::next(None, (600, 600), start);
        assert!(!first.changes(start));
        let wide = Settled::next(Some(first), (960, 530), at(5_000));
        assert!(wide.changes(at(5_000)) && wide.changes(at(5_999)) && !wide.changes(at(6_000)));
        assert_eq!(Settled::next(Some(wide), (960, 530), at(5_500)), wide, "drawn again at one size, it settles all the same");
        assert!(Settled::next(Some(wide), (960, 531), at(5_900)).changes(at(6_500)), "a drag starts it over");
    }

    #[test]
    fn a_picture_ends_at_its_last_painted_row() {
        let surface = ImageSurface::create(Format::ARgb32, 6, 8).unwrap();
        assert_eq!(foot(&surface), 0);
        let own = Context::new(&surface).unwrap();
        own.rectangle(0.0, 2.0, 6.0, 3.0);
        own.fill().unwrap();
        drop(own);
        surface.flush();
        assert_eq!(foot(&surface), 5);
    }

    #[test]
    fn a_picture_is_late_until_what_it_shows_is_where_the_page_has_it_now() {
        let of = |by| Lowered { by, rest: 716, since: Instant::now() };
        // All the room over the window, and only some of it: the window grows down by the rest.
        for up in [48, 20] {
            let (comes, ends) = (of(up), of(-up));
            assert!(comes.is_late(716) && !comes.is_late(716 + up));
            assert!(ends.is_late(716 + up) && !ends.is_late(716));
            assert_eq!([716 + comes.by, 716 + up], [comes.foot(); 2], "as an ad comes, the picture from before and the new one");
            assert_eq!([716 + up + ends.by, 716], [ends.foot(); 2], "and as it ends");
        }
    }

    #[test]
    fn a_page_that_grows_is_drawn_as_at_rest() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let column = Settled::next(None, (600, 600), start);
        let both = Settled::next(Some(column), (960, 600), at(5_000));
        assert_eq!(both.cut(at(5_010)), None, "no picture is taller than the window that holds two forms");
        let two = Settled::next(Some(both), (960, 530), at(5_900));
        assert_eq!((two.cut(at(5_910)), two.cut(at(6_900))), (Some(600), None));
    }

    #[test]
    fn while_the_size_changes_the_surface_is_as_tall_as_any_picture_there_may_be() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let first = Settled::next(None, (700, 800), start);
        assert_eq!(first.tallest, 800);
        let short = Settled::next(Some(first), (500, 500), at(5_000));
        assert_eq!(short.tallest, 800, "the picture is still the one before");
        let shorter = Settled::next(Some(short), (500, 80), at(5_300));
        assert_eq!(shorter.tallest, 800, "it may be two sizes late");
        assert_eq!(Settled::next(Some(shorter), (500, 900), at(5_400)).tallest, 900);
        assert_eq!(Settled::next(Some(shorter), (500, 60), at(7_000)).tallest, 80, "settled, it was of the size it had");
    }
}
