//! Windows alone: from the browser's coordinates to the desktop's real pixels, with screens of more than one scale.
//!
//! The Mac's points are one space for every screen, and so are X11's pixels. On Windows Chrome and Edge make a space of their
//! own: each screen is its real pixels over its own scale, put against the one it touches, from the main screen on
//! (Chromium, `ui/display/win/screen_win.cc` and `scaling_util.cc`). So a place is its screen's start and what is past it
//! times the screen's scale, and one number for the whole desktop is wrong on all but the main one.
use linea_core::browser::Area;

use crate::window_size::Frame;

/// A screen of the desktop, in real pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub whole: Frame,
    pub work: Frame,
    pub scale: f64,
}

/// What a place of the browser's, times `scale` (its window's), lacks to be the desktop's. `browsers` is the work area of the
/// window's screen as the page has it; an extension from before it was told says none. `None` when no screen is that one: they
/// changed a moment ago.
pub fn shift(browsers: Option<&Area>, scale: f64, screens: &[Screen]) -> Option<(f64, f64)> {
    if screens.windows(2).all(|two| near(two[0].scale, two[1].scale)) {
        return Some((0.0, 0.0));
    }
    let browsers = browsers?;
    // The browser rounds outwards, to its own whole units.
    let same = |theirs: f64, real: f64| (theirs * scale - real).abs() <= 2.0 * scale;
    let far = |(at, screen): &(Option<(f64, f64)>, &Screen)| {
        let (x, y) = at.unwrap_or((f64::INFINITY, 0.0));
        let (x, y) = (x + (screen.work.x - screen.whole.x) / scale, y + (screen.work.y - screen.whole.y) / scale);
        (x - browsers.x).hypot(y - browsers.y)
    };
    let laid = laid_out(screens);
    let (_, screen) = laid
        .into_iter()
        .zip(screens)
        .filter(|(_, screen)| near(screen.scale, scale) && same(browsers.width, screen.work.width) && same(browsers.height, screen.work.height))
        // Two screens may be alike in all but their place.
        .min_by(|a, b| far(a).total_cmp(&far(b)))?;
    Some((screen.work.x - browsers.x * scale, screen.work.y - browsers.y * scale))
}

/// One scale: the browser's comes from a division.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// One side of a screen: where it starts, how long it is, and the screen's scale.
type Side = (f64, f64, f64);

/// Where each screen starts in the browser's space; `None` for one that touches no other. It only tells two alike screens
/// apart, so what Chromium does when two of them come to overlap is left out.
fn laid_out(screens: &[Screen]) -> Vec<Option<(f64, f64)>> {
    let mut at: Vec<Option<(f64, f64)>> = screens.iter().map(|screen| (screen.whole.x == 0.0 && screen.whole.y == 0.0).then_some((0.0, 0.0))).collect();
    let mut parents: Vec<usize> = (0..screens.len()).filter(|i| at[*i].is_some()).collect();
    while let Some(parent) = parents.pop() {
        for child in 0..screens.len() {
            let by = beside(&screens[parent], &screens[child]).filter(|_| at[child].is_none());
            if let (Some((x, y)), Some((by_x, by_y))) = (at[parent], by) {
                at[child] = Some((x + by_x, y + by_y));
                parents.push(child);
            }
        }
    }
    at
}

/// How far `child` starts from `parent` in the browser's space, when the two touch.
fn beside(parent: &Screen, child: &Screen) -> Option<(f64, f64)> {
    let across = |screen: &Screen| -> Side { (screen.whole.x, screen.whole.width, screen.scale) };
    let down = |screen: &Screen| -> Side { (screen.whole.y, screen.whole.height, screen.scale) };
    let (px, py, cx, cy) = (across(parent), down(parent), across(child), down(child));
    if let Some(y) = next_to(py, cy).filter(|_| overlap(px, cx)) {
        return Some((along(px, cx), y));
    }
    next_to(px, cx).filter(|_| overlap(py, cy)).map(|x| (x, along(py, cy)))
}

fn overlap(a: Side, b: Side) -> bool {
    a.0 < b.0 + b.1 && b.0 < a.0 + a.1
}

fn next_to(parent: Side, child: Side) -> Option<f64> {
    if child.0 == parent.0 + parent.1 {
        Some(parent.1 / parent.2)
    } else {
        (child.0 + child.1 == parent.0).then_some(-child.1 / child.2)
    }
}

/// Along the edge they share, the child starts, or ends, as far down the parent as in real pixels.
fn along(parent: Side, child: Side) -> f64 {
    let (starts, ends) = (child.0 - parent.0, child.0 + child.1 - parent.0);
    let inside = |at: f64| (0.0..=parent.1).contains(&at);
    if inside(starts) && (ends != parent.1 || starts == 0.0) {
        starts / parent.2
    } else if inside(ends) {
        ends / parent.2 - child.1 / child.2
    } else {
        starts / child.2
    }
}
