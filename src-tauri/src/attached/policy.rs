// Origem: lyric-overlay-plus 88cc64d6:src-tauri/src/overlay/shell_kind_core.rs (overlay_shell_kind_from_parts) e
// 88cc64d6:src-tauri/src/overlay/card_frame.rs (AttachedExitDebounce, aqui por tempo)
//! Whether the lyrics go on the browser's video: one rule, with nothing of the window in it.
use linea_core::browser::{AttachBlocked, BrowserReport, Geometry};
use linea_core::playback::LyricsStatus;

use super::geometry::visible_ratio;

const VIDEO_LEAST: (f64, f64) = (480.0, 270.0);
/// How much of the video the page has to show for the strip to go on it, and to stay.
const ENTER_RATIO: f64 = 0.50;
const STAY_RATIO: f64 = 0.40;

/// How long a reason not to be there is let go by, for one that may be a glitch. By time and not by readings: the extension
/// may say eight things in 130 ms, or one in 500.
const GLITCH_MS: u64 = 300;
/// From one video to the next the page is a little ahead of the system's word for it, or behind (up to 2 s, measured).
const BETWEEN_VIDEOS_MS: u64 = 3_000;
/// Out of the full screen the browser's window is not in its place at once. In Chrome on macOS the first report still has the
/// full screen's frame, and the video is drawn on its way back for up to 1 s (measured): the strip would be there before it.
const SETTLES_MS: u64 = 1_000;

#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// The report of the tab whose video is the track.
    pub matched: Option<&'a BrowserReport>,
    /// What the tab the strip is on says now, its video the track or not.
    pub own: Option<&'a BrowserReport>,
    /// It is known where on the screen the strip would be.
    pub placed: bool,
    pub lyrics: LyricsStatus,
    /// They have times. Ones that have none are not for the strip, which shows one line at a time, until they do.
    pub timed: bool,
    /// Linea's own player has the clock.
    pub players: bool,
    pub window_hidden: bool,
    pub at_home: bool,
    /// The person's preference.
    pub wanted: bool,
    /// The system lets a window say where it is.
    pub supported: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attach {
    pub on: bool,
    /// Why not; `None` too when no tab has the track.
    pub blocked: Option<AttachBlocked>,
    /// There is a reason to leave since then.
    pub(super) bad_since: Option<u64>,
    /// The full screen was left: not on the video before then.
    pub(super) settles_at: Option<u64>,
}

/// A reason, and how long it is let go by.
type Reason = (Option<AttachBlocked>, u64);

pub fn decide(input: Input, before: Attach, now_ms: u64) -> Attach {
    let reason = reason(input, before.on);
    let is_full = matches!(reason, Some((Some(AttachBlocked::Fullscreen), _)));
    let was_full = before.blocked == Some(AttachBlocked::Fullscreen);
    let settles_at = before.settles_at.or(was_full.then_some(now_ms + SETTLES_MS)).filter(|_| !is_full);
    let Some((blocked, patience)) = reason else {
        return match settles_at {
            Some(at) if now_ms < at => Attach { blocked: Some(AttachBlocked::Fullscreen), settles_at, ..Attach::default() },
            _ => Attach { on: true, ..Attach::default() },
        };
    };
    let since = before.bad_since.filter(|_| before.on).unwrap_or(now_ms);
    if before.on && now_ms.saturating_sub(since) < patience {
        return Attach { bad_since: Some(since), ..before };
    }
    Attach { blocked, settles_at, ..Attach::default() }
}

fn reason(input: Input, on: bool) -> Option<Reason> {
    let app = [
        (!input.wanted, AttachBlocked::Off),
        (!input.supported, AttachBlocked::Platform),
        (input.players, AttachBlocked::Player),
        (input.window_hidden, AttachBlocked::WindowHidden),
        (input.at_home, AttachBlocked::Home),
    ];
    if let Some((_, blocked)) = app.into_iter().find(|(is, _)| *is) {
        return Some((Some(blocked), 0));
    }
    let Some(report) = input.matched.or(input.own.filter(|_| on)) else { return Some((None, GLITCH_MS)) };
    let Some(geometry) = &report.geometry else {
        // A page's last word as it goes has none either.
        return Some((Some(if report.page_visible { AttachBlocked::Small } else { AttachBlocked::Hidden }), GLITCH_MS));
    };
    if geometry.fullscreen {
        return Some((Some(AttachBlocked::Fullscreen), 0));
    }
    if report.ad {
        return Some((Some(AttachBlocked::Ad), 0));
    }
    let lyrics = (input.lyrics == LyricsStatus::Found && input.timed) || (on && input.lyrics == LyricsStatus::Loading);
    let tab = [
        (!report.page_visible, AttachBlocked::Hidden),
        (!report.window_focused, AttachBlocked::Unfocused),
        (is_small(geometry), AttachBlocked::Small),
        (visible_ratio(geometry) < if on { STAY_RATIO } else { ENTER_RATIO }, AttachBlocked::Hidden),
        (!input.placed, AttachBlocked::Place),
        (input.matched.is_some() && !lyrics, AttachBlocked::NoLyrics),
    ];
    if let Some((_, blocked)) = tab.into_iter().find(|(is, _)| *is) {
        return Some((Some(blocked), GLITCH_MS));
    }
    input.matched.is_none().then_some((None, BETWEEN_VIDEOS_MS))
}

/// As the page draws it: its zoom counts.
fn is_small(g: &Geometry) -> bool {
    g.video.width * g.zoom < VIDEO_LEAST.0 || g.video.height * g.zoom < VIDEO_LEAST.1
}
