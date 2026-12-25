// Origem: lyric-overlay-plus 88cc64d6:src-tauri/src/overlay/shared_attached.rs (video_frame) e
// 88cc64d6:src-tauri/src/overlay/shell_kind_core.rs (ATTACHED_W, ATTACHED_H)
//! From the browser's raw numbers to where the lyrics go on the screen: the one place that does the sum.
use linea_core::browser::Geometry;

use crate::window_size::Frame;

/// The strip, in the units the page's own pixels have with no zoom.
pub const STRIP_W: f64 = 320.0;
pub const STRIP_H: f64 = 72.0;
/// YouTube's own controls over the video's foot: this much of it, up to so many pixels.
const CONTROLS_SHARE: f64 = 0.30;
const CONTROLS_MOST: f64 = 80.0;
/// A browser's own border at each side is thinner than this. More is something of its own beside the page (a panel, tabs, its
/// tools), and then the sizes do not say where the page starts.
const BORDER_MOST: f64 = 16.0;
/// Its tabs, address, bookmarks and notices are not taller than this. More is its tools under the page.
const TOP_MOST: f64 = 220.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Rect {
    fn area(self) -> f64 {
        (self.right - self.left).max(0.0) * (self.bottom - self.top).max(0.0)
    }
}

/// The video and the part of it in the page's view, from the view's top left corner, with no zoom.
fn video(g: &Geometry) -> (Rect, Rect) {
    let v = &g.video;
    let whole = Rect { left: v.x * g.zoom, top: v.y * g.zoom, right: (v.x + v.width) * g.zoom, bottom: (v.y + v.height) * g.zoom };
    let seen = Rect {
        left: whole.left.max(0.0),
        top: whole.top.max(0.0),
        right: whole.right.min(g.inner_width * g.zoom),
        bottom: whole.bottom.min(g.inner_height * g.zoom),
    };
    (whole, seen)
}

/// How much of the video is in the page's view.
pub fn visible_ratio(g: &Geometry) -> f64 {
    let (whole, seen) = video(g);
    if whole.area() > 0.0 { seen.area() / whole.area() } else { 0.0 }
}

/// Where the page's view starts in the browser's window: by the two sizes when the page is all there is under the browser's
/// top, and otherwise by the pointer, once it has moved over the page.
fn view(g: &Geometry) -> Option<(f64, f64)> {
    by_sizes(g).or_else(|| by_pointer(g))
}

/// The browser says how big the two are, not where one is in the other: its foot has a border as wide as each side's (exact
/// on the three systems, `docs/spikes/extension-gate.md`).
fn by_sizes(g: &Geometry) -> Option<(f64, f64)> {
    let border = (g.outer_width - g.inner_width * g.zoom) / 2.0;
    let top = g.outer_height - g.inner_height * g.zoom - border;
    // A pixel under: the page's size is rounded in its own, zoomed, pixels.
    let least = -g.zoom.max(1.0);
    ((least..=BORDER_MOST).contains(&border) && (least..=TOP_MOST).contains(&top)).then_some((border.max(0.0), top.max(0.0)))
}

/// Exact too, whatever is beside the page and at whichever side (the same document).
fn by_pointer(g: &Geometry) -> Option<(f64, f64)> {
    let at = g.page_at?;
    let holds = |start: f64, page: f64, window: f64| start >= -1.0 && start + page * g.zoom <= window + g.zoom.max(1.0);
    (holds(at.x, g.inner_width, g.outer_width) && holds(at.y, g.inner_height, g.outer_height)).then_some((at.x, at.y))
}

/// The scale the browser's window is drawn at: the page's own, without its zoom.
pub fn screen_scale(g: &Geometry) -> f64 {
    g.device_pixel_ratio / g.zoom
}

/// Where the strip goes, on a desktop with `unit` of its units to one of the browser's: at the left of the video's foot, over
/// YouTube's controls while they are there, and never out of what the page shows of the video.
pub fn strip_frame(g: &Geometry, unit: f64) -> Option<Frame> {
    let (x, y) = view(g)?;
    let (whole, seen) = video(g);
    let controls = if g.controls_visible { ((whole.bottom - whole.top) * CONTROLS_SHARE).min(CONTROLS_MOST) } else { 0.0 };
    let foot = (whole.bottom - controls).min(seen.bottom);
    let frame = Frame { x: (g.screen_x + x + seen.left) * unit, y: (g.screen_y + y + foot - STRIP_H) * unit, width: STRIP_W * unit, height: STRIP_H * unit };
    let possible = |n: f64| (-100_000.0..=100_000.0).contains(&n);
    [frame.x, frame.y, frame.width, frame.height].into_iter().all(possible).then_some(frame)
}
