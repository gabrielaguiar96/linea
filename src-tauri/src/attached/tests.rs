use linea_core::browser::{AttachBlocked, BrowserReport, Geometry, Provider, VideoRect, REPORT_VERSION};
use linea_core::playback::LyricsStatus;

use super::geometry::{screen_scale, strip_frame, visible_ratio};
use super::policy::{decide, Attach, Input};
use super::{Act, Held, Stage, GIVES_BACK_WITHIN_MS};
use crate::window_size::Frame;

/// A browser at 100, 50 with 8 px of border and 80 px over the page, and a 1280 × 720 video 24, 56 into it.
fn geometry() -> Geometry {
    Geometry {
        screen_x: 100.0,
        screen_y: 50.0,
        outer_width: 1416.0,
        outer_height: 988.0,
        inner_width: 1400.0,
        inner_height: 900.0,
        device_pixel_ratio: 1.0,
        zoom: 1.0,
        video: VideoRect { x: 24.0, y: 56.0, width: 1280.0, height: 720.0 },
        controls_visible: false,
        fullscreen: false,
    }
}

fn report() -> BrowserReport {
    BrowserReport {
        v: REPORT_VERSION,
        tab_id: 7,
        provider: Provider::Youtube,
        video_id: "lineaext001".into(),
        session_title: Some("One".into()),
        session_artist: Some("Linea".into()),
        video_title: None,
        video_artist: None,
        duration_ms: None,
        position_ms: 1_000,
        position_at_ms: 1_000,
        rate_permille: None,
        playing: true,
        ad: false,
        page_visible: true,
        window_focused: true,
        hide_captions_pref: true,
        geometry: Some(geometry()),
    }
}

fn frame(x: f64, y: f64, width: f64, height: f64) -> Frame {
    Frame { x, y, width, height }
}

const ON: Attach = Attach { on: true, blocked: None, bad_since: None, settles_at: None };

fn input(report: &BrowserReport) -> Input<'_> {
    Input { matched: Some(report), own: Some(report), lyrics: LyricsStatus::Found, timed: true, players: false, window_hidden: false, at_home: false, wanted: true, supported: true }
}

/// What the rule says of `change` made to a report and to the app, with the strip on the video for long or not yet.
fn said(before: Attach, change: impl FnOnce(&mut BrowserReport)) -> Attach {
    let mut report = report();
    change(&mut report);
    decide(input(&report), before, 10_000)
}
fn geometry_of(report: &mut BrowserReport) -> &mut Geometry {
    report.geometry.as_mut().unwrap()
}

// --- Where ---

#[test]
fn the_strip_is_at_the_left_of_the_videos_foot() {
    // 100 + 8 + 24, and 50 + 80 + 56 + 720 − 72.
    assert_eq!(strip_frame(&geometry(), 1.0), Some(frame(132.0, 834.0, 320.0, 72.0)));
    assert_eq!(strip_frame(&geometry(), 1.5), Some(frame(198.0, 1251.0, 480.0, 108.0)), "on a desktop in real pixels");
}

#[test]
fn the_strip_sits_above_the_controls() {
    assert_eq!(strip_frame(&Geometry { controls_visible: true, ..geometry() }, 1.0).unwrap().y, 754.0);
    let video = VideoRect { x: 24.0, y: 56.0, width: 480.0, height: 200.0 };
    assert_eq!(strip_frame(&Geometry { controls_visible: true, video, ..geometry() }, 1.0).unwrap().y, 50.0 + 80.0 + 56.0 + 200.0 - 60.0 - 72.0, "30 % of a small one");
}

#[test]
fn the_pages_zoom_moves_nothing_but_the_video() {
    // The same window and the same video on the screen, with the page at 125 %.
    let zoomed = Geometry {
        inner_width: 1120.0,
        inner_height: 720.0,
        device_pixel_ratio: 2.5,
        zoom: 1.25,
        video: VideoRect { x: 19.2, y: 44.8, width: 1024.0, height: 576.0 },
        ..geometry()
    };
    assert_eq!(screen_scale(&zoomed), 2.0);
    let (a, b) = (strip_frame(&zoomed, 1.0).unwrap(), strip_frame(&geometry(), 1.0).unwrap());
    assert!((a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && a.width == b.width, "{a:?} {b:?}");
}

#[test]
fn of_a_video_half_out_of_the_page_the_strip_is_on_the_half_there_is() {
    // Scrolled: its foot is 156 px under the page's.
    let low = Geometry { video: VideoRect { x: 24.0, y: 336.0, width: 1280.0, height: 720.0 }, controls_visible: true, ..geometry() };
    assert_eq!(strip_frame(&low, 1.0).unwrap().y, 50.0 + 80.0 + 900.0 - 72.0);
    assert!((visible_ratio(&low) - 564.0 / 720.0).abs() < 1e-9);
    assert_eq!(visible_ratio(&Geometry { video: VideoRect { y: 2_000.0, ..geometry().video }, ..geometry() }), 0.0);
}

#[test]
fn beside_a_panel_of_the_browsers_or_over_its_tools_no_place_is_known() {
    assert_eq!(strip_frame(&Geometry { inner_width: 1040.0, ..geometry() }, 1.0), None);
    assert_eq!(strip_frame(&Geometry { inner_height: 600.0, ..geometry() }, 1.0), None);
    assert_eq!(strip_frame(&Geometry { outer_width: 900.0, ..geometry() }, 1.0), None, "a page wider than its window");
    // Maximized, or on a Mac: no border at all.
    assert!(strip_frame(&Geometry { outer_width: 1400.0, outer_height: 980.0, ..geometry() }, 1.0).is_some());
    assert_eq!(strip_frame(&Geometry { screen_x: 1e12, ..geometry() }, 1.0), None);
}

// --- Whether ---

#[test]
fn it_goes_on_a_video_the_person_looks_at_with_its_lyrics_found() {
    assert_eq!(said(Attach::default(), |_| {}), ON);
}

#[test]
fn each_reason_keeps_it_away_by_its_name() {
    let away = |change: fn(&mut BrowserReport)| {
        let attach = said(Attach::default(), change);
        assert!(!attach.on);
        attach.blocked
    };
    assert_eq!(away(|r| r.window_focused = false), Some(AttachBlocked::Unfocused));
    assert_eq!(away(|r| r.page_visible = false), Some(AttachBlocked::Hidden));
    assert_eq!(away(|r| r.ad = true), Some(AttachBlocked::Ad));
    assert_eq!(away(|r| geometry_of(r).fullscreen = true), Some(AttachBlocked::Fullscreen));
    assert_eq!(away(|r| geometry_of(r).video.width = 479.0), Some(AttachBlocked::Small));
    assert_eq!(away(|r| geometry_of(r).inner_width = 1_000.0), Some(AttachBlocked::Place));
    assert_eq!(away(|r| r.geometry = None), Some(AttachBlocked::Small));

    let report = report();
    let app = |change: fn(&mut Input)| {
        let mut input = input(&report);
        change(&mut input);
        let now = decide(input, Attach::default(), 10_000);
        assert!(!now.on);
        // And none of the app's own reasons waits.
        (now.blocked, decide(input, ON, 10_000).on)
    };
    assert_eq!(app(|i| i.wanted = false), (Some(AttachBlocked::Off), false));
    assert_eq!(app(|i| i.supported = false), (Some(AttachBlocked::Platform), false));
    assert_eq!(app(|i| i.players = true), (Some(AttachBlocked::Player), false));
    assert_eq!(app(|i| i.window_hidden = true), (Some(AttachBlocked::WindowHidden), false));
    assert_eq!(app(|i| i.at_home = true), (Some(AttachBlocked::Home), false));
    assert_eq!(app(|i| i.lyrics = LyricsStatus::NotFound), (Some(AttachBlocked::NoLyrics), true));
    assert_eq!(app(|i| i.timed = false), (Some(AttachBlocked::NoLyrics), true));
    assert_eq!(app(|i| (i.matched, i.own) = (None, None)), (None, true));
}

#[test]
fn lyrics_with_no_times_wait_for_them() {
    let report = report();
    let plain = Input { timed: false, ..input(&report) };
    let away = decide(plain, Attach::default(), 10_000);
    assert_eq!((away.on, away.blocked), (false, Some(AttachBlocked::NoLyrics)));
    // The audio's, or another source's, whenever they come.
    assert_eq!(decide(input(&report), away, 40_000), ON);
    // And the next video's have none: the strip goes.
    let attach = decide(plain, ON, 50_000);
    assert!(attach.on && !decide(plain, attach, 50_300).on);
}

#[test]
fn an_ad_and_the_full_screen_have_the_video_at_once() {
    assert!(!said(ON, |r| r.ad = true).on);
    assert!(!said(ON, |r| geometry_of(r).fullscreen = true).on);
}

#[test]
fn out_of_the_full_screen_it_waits_for_the_browsers_window_to_settle() {
    let (mut full, there) = (report(), report());
    geometry_of(&mut full).fullscreen = true;
    let mut away = report();
    away.window_focused = false;
    let left = decide(input(&full), ON, 10_000);
    // However long it lasted, the wait is from the first word without it.
    let first = decide(input(&there), decide(input(&full), left, 60_000), 60_100);
    assert_eq!((first.on, first.blocked), (false, Some(AttachBlocked::Fullscreen)));
    let then = decide(input(&there), first, 61_099);
    assert_eq!((then.on, then.blocked), (false, Some(AttachBlocked::Fullscreen)));
    assert_eq!(decide(input(&there), then, 61_100), ON);
    // Another reason meanwhile neither ends the wait nor starts it again.
    let other = decide(input(&away), first, 60_500);
    assert_eq!(other.blocked, Some(AttachBlocked::Unfocused));
    assert!(!decide(input(&there), other, 61_099).on && decide(input(&there), other, 61_100).on);
    // Full again: from the start.
    let again = decide(input(&there), decide(input(&full), then, 61_099), 61_200);
    assert!(!decide(input(&there), again, 62_199).on && decide(input(&there), again, 62_200).on);
}

#[test]
fn a_page_zoomed_out_does_not_make_a_big_video_small() {
    // 960 × 540 on the screen, 480 × 270 in a page at 200 %.
    let at_200 = |r: &mut BrowserReport| {
        r.geometry = Some(Geometry { inner_width: 700.0, inner_height: 450.0, zoom: 2.0, device_pixel_ratio: 2.0, video: VideoRect { x: 10.0, y: 30.0, width: 300.0, height: 169.0 }, ..geometry() });
    };
    assert!(said(Attach::default(), at_200).on);
}

#[test]
fn enter_and_exit_ratios_have_hysteresis() {
    // 0.45 of it in the page.
    let half = |r: &mut BrowserReport| geometry_of(r).video.y = 900.0 - 720.0 * 0.45;
    assert_eq!(said(Attach::default(), half).blocked, Some(AttachBlocked::Hidden));
    assert_eq!(said(ON, half), ON);
}

#[test]
fn a_glitch_is_let_go_by_whatever_the_pace_of_the_reports() {
    let (good, mut bad) = (report(), report());
    bad.window_focused = false;
    let mut attach = ON;
    // Eight in 130 ms, as in a burst.
    for at in (0..=130).step_by(16) {
        attach = decide(input(&bad), attach, 10_000 + at);
        assert!(attach.on, "{at}");
    }
    attach = decide(input(&good), attach, 10_140);
    assert_eq!(attach, ON);
    attach = decide(input(&bad), attach, 10_200);
    assert!(attach.on && decide(input(&bad), attach, 10_499).on);
    assert_eq!(decide(input(&bad), attach, 10_500), Attach { blocked: Some(AttachBlocked::Unfocused), ..Attach::default() });
}

#[test]
fn the_next_video_never_sends_the_window_away_and_back() {
    let report = report();
    // Its lyrics are asked for: the strip waits with them, and does not go on a video that has none yet.
    let loading = Input { lyrics: LyricsStatus::Loading, timed: false, ..input(&report) };
    assert_eq!(decide(loading, ON, 10_000), ON);
    assert_eq!(decide(loading, Attach::default(), 10_000).blocked, Some(AttachBlocked::NoLyrics));
    // The page's names and the system's are not the same for a moment, whatever the lyrics are then.
    let between = Input { matched: None, lyrics: LyricsStatus::NotFound, ..input(&report) };
    let attach = decide(between, ON, 10_000);
    assert!(attach.on && decide(between, attach, 12_999).on);
    assert!(!decide(between, attach, 13_000).on, "it is another player's track");
    // But a tab the person left holds nothing.
    let mut left = report.clone();
    left.page_visible = false;
    let gone = Input { matched: None, own: Some(&left), ..input(&report) };
    assert!(!decide(gone, decide(gone, ON, 10_000), 10_300).on);
}

#[test]
fn a_page_that_goes_takes_the_strip_with_it() {
    let on = Attach { on: true, ..Attach::default() };
    let gone = BrowserReport { page_visible: false, window_focused: false, geometry: None, ..report() };
    let first = decide(input(&gone), on, 1_000);
    assert!(first.on);
    let then = decide(input(&gone), first, 1_300);
    assert_eq!((then.on, then.blocked), (false, Some(AttachBlocked::Hidden)));
}

#[test]
fn a_tab_that_fell_silent_holds_nothing() {
    let report = report();
    let silent = Input { matched: None, own: None, ..input(&report) };
    let attach = decide(silent, ON, 10_000);
    assert!(attach.on && !decide(silent, attach, 10_300).on);
}

// --- The window handed over and back ---

const HOME: Frame = Frame { x: 900.0, y: 80.0, width: 360.0, height: 600.0 };
const THERE: Frame = Frame { x: 132.0, y: 834.0, width: 320.0, height: 72.0 };

fn told(held: &mut Held, on: bool, now_ms: u64) -> Option<Act> {
    let report = report();
    held.decided(Attach { on, ..Attach::default() }, on.then_some(&report), on.then_some(THERE), now_ms)
}

#[test]
fn the_window_goes_only_when_the_page_hands_it_and_comes_back_where_it_was() {
    let mut held = Held::default();
    assert_eq!(told(&mut held, false, 0), None);
    assert_eq!(told(&mut held, true, 100), Some(Act::Tell(true)));
    assert_eq!(told(&mut held, true, 200), None, "told once");
    assert!(!held.is_on(), "the page still has it");
    assert_eq!(held.enter(HOME), Some(THERE));
    assert!(held.is_on());
    assert_eq!(told(&mut held, true, 300), Some(Act::Place));
    assert_eq!(told(&mut held, false, 400), Some(Act::Tell(false)));
    assert!(!held.is_on(), "the tab is told at once that its captions may come back");
    assert_eq!(told(&mut held, false, 500), None);
    assert_eq!((held.leave(), held.stage), (Some(HOME), Stage::Away));
    assert_eq!(told(&mut held, true, 600), Some(Act::Tell(true)));
}

#[test]
fn a_page_late_to_hand_it_keeps_it() {
    let mut held = Held::default();
    told(&mut held, true, 0);
    assert_eq!(told(&mut held, false, 100), Some(Act::Tell(false)));
    assert_eq!(held.enter(HOME), None);
    assert_eq!(held.leave(), None, "nothing to give back");
    // Wanted again before the page got to it: one hand over, one window.
    told(&mut held, true, 200);
    assert_eq!(held.enter(HOME), Some(THERE));
    assert_eq!(held.enter(THERE), None, "never its own place as the one to go back to");
}

#[test]
fn a_page_that_never_gives_it_back_loses_it_once() {
    let mut held = Held::default();
    told(&mut held, true, 0);
    held.enter(HOME);
    told(&mut held, false, 1_000);
    assert_eq!(told(&mut held, false, 1_000 + GIVES_BACK_WITHIN_MS - 1), None);
    assert_eq!(told(&mut held, false, 1_000 + GIVES_BACK_WITHIN_MS), Some(Act::TakeBack));
    assert_eq!((held.leave(), held.leave()), (Some(HOME), None), "the page's own word after it changes nothing");
}

#[test]
fn wanted_again_on_its_way_back_it_goes_home_first() {
    let mut held = Held::default();
    told(&mut held, true, 0);
    held.enter(HOME);
    told(&mut held, false, 100);
    assert_eq!(told(&mut held, true, 200), None);
    assert_eq!(held.leave(), Some(HOME));
    assert_eq!(told(&mut held, true, 300), Some(Act::Tell(true)));
}

#[test]
fn what_the_page_was_told_before_it_could_hear_is_told_again() {
    let mut held = Held::default();
    assert_eq!(told(&mut held, true, 0), Some(Act::Tell(true)));
    held.heard(false);
    assert_eq!(told(&mut held, true, 100), Some(Act::Tell(true)));
    held.enter(HOME);
    held.heard(false);
    assert_eq!(told(&mut held, true, 200), Some(Act::Place), "it has the window already");
}
