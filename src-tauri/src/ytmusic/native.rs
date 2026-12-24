//! What WebKitGTK needs to put one webview over another in the same window (docs/spikes/ytmusic/results.md).
use gtk::cairo::{Context, Format, ImageSurface};
use gtk::glib::translate::ToGlibPtr;
use gtk::glib::Propagation;
use gtk::prelude::{Cast, WidgetExt};
use tauri::Webview;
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

/// Only this webview draws without acceleration: with it, WebKitGTK 2.52 shows a frame of the song before as the page
/// comes into the window, and the video up to 27 px low while the window changes size (both measured).
pub fn soft(webview: &Webview) -> tauri::Result<()> {
    webview.with_webview(|webview| {
        if let Some(settings) = WebViewExt::settings(&webview.inner()) {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    })
}

/// WebKitGTK clears a transparent webview's place before it draws: the desktop would show there, not the webview under
/// it. So it draws on a surface of its own, painted over what is there (a cairo group is not enough: accelerated, it draws
/// that one 50 px off). `radius` rounds its corners: a CSS `clip-path` stops an accelerated video.
pub fn draw_apart(webview: &Webview, radius: f64) -> tauri::Result<()> {
    webview.with_webview(move |webview| {
        // GTK undoes after each handler what it did to the context, so all of it is done in this one, and the widget's own
        // drawing does not run again.
        webview.inner().connect_draw(move |view, context| if draw(view, context, radius).is_ok() { Propagation::Stop } else { Propagation::Proceed });
        webview.inner().queue_draw();
    })
}

fn draw(view: &webkit2gtk::WebView, context: &Context, radius: f64) -> Result<(), gtk::cairo::Error> {
    let (width, height, scale) = (view.allocated_width(), view.allocated_height(), view.scale_factor());
    let surface = ImageSurface::create(Format::ARgb32, width * scale, height * scale)?;
    surface.set_device_scale(f64::from(scale), f64::from(scale));
    let own = Context::new(&surface)?;
    let widget: &gtk::Widget = view.upcast_ref();
    let widget: *mut gtk::ffi::GtkWidget = widget.to_glib_none().0;
    // SAFETY: a live GtkWidget's class is a GtkWidgetClass, and its `draw` is what GTK itself calls after the handlers.
    unsafe {
        let class = (*widget.cast::<gtk::glib::gobject_ffi::GTypeInstance>()).g_class.cast::<gtk::ffi::GtkWidgetClass>();
        if let Some(draw) = (*class).draw {
            draw(widget, own.to_raw_none());
        }
    }
    drop(own);
    surface.flush();
    if radius > 0.0 {
        round(context, f64::from(width), f64::from(height), radius);
    }
    context.set_source_surface(&surface, 0.0, 0.0)?;
    context.paint()
}

/// Nothing is drawn past the corners.
fn round(context: &Context, width: f64, height: f64, radius: f64) {
    let quarter = std::f64::consts::FRAC_PI_2;
    context.new_path();
    context.arc(width - radius, radius, radius, -quarter, 0.0);
    context.arc(width - radius, height - radius, radius, 0.0, quarter);
    context.arc(radius, height - radius, radius, quarter, 2.0 * quarter);
    context.arc(radius, radius, radius, 2.0 * quarter, 3.0 * quarter);
    context.close_path();
    context.clip();
}
