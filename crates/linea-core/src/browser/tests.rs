use std::sync::Arc;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::enrich::{Ahead, AHEAD_MS, LEFT_MS};
use super::*;
use crate::playback::{FakeSource, NowPlaying, NowPlayingSource, PlaybackAction, SourceRouter};

const NOW: u64 = 1_800_000_000_000;
const ONE: &str = "lineaext001";
const TWO: &str = "lineaext002";

/// What the system shows of the tab: "the cure", at 60 s.
fn system() -> NowPlaying {
    NowPlaying {
        source: "mpris:chromium".into(),
        title: "the cure".into(),
        artist: "OliviaRodrigoVEVO".into(),
        album: None,
        duration_ms: Some(214_000),
        position_ms: 60_000,
        position_at_ms: NOW,
        playing: true,
        video_id: None,
        rate_permille: None,
    }
}

fn report(tab_id: u32) -> BrowserReport {
    BrowserReport {
        v: 1,
        tab_id,
        provider: Provider::Youtube,
        video_id: ONE.into(),
        session_title: Some("the cure".into()),
        session_artist: Some("OliviaRodrigoVEVO".into()),
        video_title: Some("the cure".into()),
        video_artist: Some("OliviaRodrigoVEVO".into()),
        duration_ms: Some(214_340),
        position_ms: 60_300,
        position_at_ms: NOW,
        rate_permille: None,
        playing: true,
        ad: false,
        page_visible: true,
        window_focused: true,
        hide_captions_pref: true,
        left: false,
        geometry: None,
    }
}

/// `system()` as the reports leave it, in the order they came.
fn told(reports: Vec<BrowserReport>, now_ms: u64) -> Enriched {
    told_of(system(), reports, now_ms)
}
fn told_of(np: NowPlaying, reports: Vec<BrowserReport>, now_ms: u64) -> Enriched {
    let cell = BrowserCell::default();
    reports.into_iter().for_each(|report| cell.accept(report));
    enrich(Some(np), &cell.fresh(now_ms), None, now_ms)
}
fn untouched(enriched: Enriched) {
    assert_eq!(enriched, Enriched { now_playing: Some(system()), matched: None });
}

#[test]
fn a_report_that_matches_gives_the_id_and_the_position() {
    let Enriched { now_playing, matched } = told(vec![report(7)], NOW);
    let expected = NowPlaying { video_id: Some(ONE.into()), position_ms: 60_300, duration_ms: Some(214_340), ..system() };
    assert_eq!(now_playing, Some(expected));
    assert_eq!(matched, Some(report(7)));
}

#[test]
fn a_report_that_knows_no_length_leaves_the_systems() {
    let np = told(vec![BrowserReport { duration_ms: None, ..report(7) }], NOW).now_playing.unwrap();
    assert_eq!(np.duration_ms, Some(214_000));
}

#[test]
fn the_playback_rate_moves_the_position() {
    let np = told(vec![BrowserReport { rate_permille: Some(1_500), ..report(7) }], NOW).now_playing.unwrap();
    assert_eq!(np.rate_permille, Some(1_500));
    assert_eq!(np.position_now(NOW + 400), 60_900);
}

#[test]
fn a_report_for_another_song_does_nothing() {
    untouched(told(vec![BrowserReport { session_title: Some("drivers license".into()), ..report(7) }], NOW));
}

#[test]
fn no_system_track_no_effect() {
    let cell = BrowserCell::default();
    cell.accept(report(7));
    assert_eq!(enrich(None, &cell.fresh(NOW), None, NOW), Enriched { now_playing: None, matched: None });
}

#[test]
fn the_player_is_never_enriched() {
    let own = NowPlaying { source: "linea:youtube".into(), video_id: Some(TWO.into()), ..system() };
    assert_eq!(told_of(own.clone(), vec![report(7)], NOW), Enriched { now_playing: Some(own), matched: None });
}

#[test]
fn the_raw_session_metadata_must_match() {
    untouched(told(vec![BrowserReport { session_artist: Some("Olivia Rodrigo".into()), ..report(7) }], NOW));
    untouched(told(vec![BrowserReport { session_title: None, ..report(7) }], NOW));
    untouched(told(vec![BrowserReport { session_artist: None, ..report(7) }], NOW));
    let spaced = BrowserReport { session_title: Some(" the cure ".into()), ..report(7) };
    assert!(told(vec![spaced], NOW).matched.is_some());
}

#[test]
fn a_stale_session_title_after_navigation_never_pairs_with_the_new_id() {
    let gone_on = |after_ms: u64, title: &str| BrowserReport { video_id: TWO.into(), session_title: Some(title.into()), position_at_ms: NOW + after_ms, ..report(7) };
    let (first, second) = (gone_on(500, "the cure"), gone_on(1_000, "the cure"));
    untouched(told(vec![report(7), first.clone()], NOW + 500));
    untouched(told(vec![report(7), first.clone(), second.clone()], NOW + 1_000));

    let next = NowPlaying { title: "drivers license".into(), ..system() };
    let np = told_of(next, vec![report(7), first, second, gone_on(1_500, "drivers license")], NOW + 1_500).now_playing.unwrap();
    assert_eq!(np.video_id.as_deref(), Some(TWO));
}

#[test]
fn a_stale_report_does_nothing() {
    assert!(told(vec![report(7)], NOW + BROWSER_FRESH_MS).matched.is_some());
    untouched(told(vec![report(7)], NOW + BROWSER_FRESH_MS + 1));
}

#[test]
fn a_far_position_does_nothing() {
    let at = |position_ms| BrowserReport { position_ms, ..report(7) };
    assert!(told(vec![at(65_000)], NOW).matched.is_some());
    untouched(told(vec![at(65_001)], NOW));
    // Each at the time it was read: the report 1 s older, and 1 s behind, is at the same place.
    assert!(told(vec![BrowserReport { position_at_ms: NOW - 1_000, ..at(64_000) }], NOW).matched.is_some());
}

#[test]
fn a_tab_that_does_not_play_as_the_system_says_does_nothing() {
    untouched(told(vec![BrowserReport { playing: false, ..report(7) }], NOW));
}

#[test]
fn only_the_matching_tab_enriches() {
    let other = BrowserReport { video_id: TWO.into(), session_title: Some("drivers license".into()), position_at_ms: NOW + 1, ..report(3) };
    assert_eq!(told(vec![report(7), other], NOW + 1).matched.map(|r| r.tab_id), Some(7));
}

/// The same video in two tabs, both playing: the system is at 60 s.
#[test]
fn of_two_tabs_with_the_video_the_nearest_to_the_systems_clock_has_it() {
    let far = BrowserReport { position_ms: 64_300, position_at_ms: NOW + 10, ..report(3) };
    assert_eq!(told(vec![report(7), far], NOW + 10).matched.map(|r| r.tab_id), Some(7), "though the other spoke last");
    assert_eq!(told(vec![report(9), report(7)], NOW).matched.map(|r| r.tab_id), Some(7), "as near as each other: the lower tab");
}

#[test]
fn two_tabs_with_the_video_never_take_turns() {
    for (apart_ms, why) in [(4_300, "far apart"), (300, "nearly together")] {
        let (mut ahead, cell) = (Ahead::default(), BrowserCell::default());
        let at = |tab_id, after_ms: u64, from_ms| BrowserReport { position_ms: from_ms + after_ms, position_at_ms: NOW + after_ms, ..report(tab_id) };
        let mut tabs = vec![];
        for turn in 0..6 {
            let after_ms = turn * 250;
            cell.accept(if turn % 2 == 0 { at(7, after_ms, 60_300) } else { at(3, after_ms, 60_000 + apart_ms) });
            tabs.push(ahead.settle(Some(system()), &cell.fresh(NOW + after_ms), NOW + after_ms).matched.map(|r| r.tab_id));
        }
        assert_eq!(tabs, [Some(7); 6], "{why}");
    }
}

#[test]
fn the_lyrics_go_to_the_other_tab_once_the_system_does() {
    let (mut ahead, cell) = (Ahead::default(), BrowserCell::default());
    [report(7), BrowserReport { position_ms: 64_300, ..report(3) }].into_iter().for_each(|report| cell.accept(report));
    let mut on = |np| ahead.settle(Some(np), &cell.fresh(NOW + 800), NOW + 800).matched.map(|r| r.tab_id);
    assert_eq!(on(system()), Some(7));
    // Neither tab has a word newer than the change, for as long as one is waited for.
    let other = NowPlaying { position_ms: 64_000, ..system() };
    on(other.clone());
    [7, 3].map(|tab| BrowserReport { position_ms: if tab == 7 { 61_200 } else { 65_200 }, position_at_ms: NOW + 900, ..report(tab) }).into_iter().for_each(|report| cell.accept(report));
    assert_eq!(ahead.settle(Some(other), &cell.fresh(NOW + 900), NOW + 900).matched.map(|r| r.tab_id), Some(3));
}

#[test]
fn an_older_report_from_the_same_tab_is_ignored() {
    let newer = BrowserReport { position_ms: 61_000, position_at_ms: NOW + 700, ..report(7) };
    assert_eq!(told(vec![newer.clone(), report(7)], NOW + 700).matched, Some(newer));
}

#[test]
fn an_ad_freezes_the_position() {
    let ad = BrowserReport { ad: true, position_ms: 3_000, duration_ms: None, position_at_ms: NOW + 500, ..report(7) };
    let np = told(vec![report(7), ad.clone()], NOW + 500).now_playing.unwrap();
    assert!(!np.playing);
    assert_eq!((np.position_ms, np.position_now(NOW + 1_000)), (60_800, 60_800), "it played until the ad");
    assert_eq!(np.duration_ms, None, "the system's may be the ad's");
    // Before any content there is none to freeze.
    assert_eq!(told(vec![ad], NOW + 500).now_playing.unwrap().position_ms, 0);
}

#[test]
fn an_ad_never_takes_the_position_back() {
    // The system tells first that the video stopped, and where; the tab's last word of it is of half a second before.
    let cell = BrowserCell::default();
    let mut ahead = Ahead::default();
    cell.accept(report(7));
    ahead.settle(Some(system()), &cell.fresh(NOW), NOW);
    let stopped = NowPlaying { playing: false, position_ms: 60_750, position_at_ms: NOW + 450, ..system() };
    assert_eq!(ahead.settle(Some(stopped.clone()), &cell.fresh(NOW + 460), NOW + 460).now_playing.unwrap().position_ms, 60_750);
    [ad_report(500), ad_report(1_000)].into_iter().for_each(|ad| cell.accept(ad));
    waits_at(&ahead.settle(Some(stopped), &cell.fresh(NOW + 1_000), NOW + 1_000).now_playing.unwrap(), 60_800);
}

/// An ad takes the video's own player: the system may tell its place, and that it stopped, before its names.
#[test]
fn the_ads_place_told_before_the_ad_never_moves_the_song() {
    let (mut ahead, seen) = agreed();
    let stopped = NowPlaying { playing: false, position_ms: 0, position_at_ms: NOW + 100, ..system() };
    for after_ms in [100, 180] {
        waits_at(&ahead.settle(Some(stopped.clone()), &seen, NOW + after_ms).now_playing.unwrap(), 60_400);
    }
    let cell = BrowserCell::default();
    [report(7), ad_report(200)].into_iter().for_each(|report| cell.accept(report));
    waits_at(&ahead.settle(Some(stopped), &cell.fresh(NOW + 200), NOW + 200).now_playing.unwrap(), 60_500);
}

#[test]
fn an_ad_moves_only_a_video_that_played_and_no_more_than_a_tab_may_be_silent() {
    let paused = BrowserReport { playing: false, ..report(7) };
    waits_at(&told_of(system_in_ad(), vec![paused, ad_report(500)], NOW + 500).now_playing.unwrap(), 60_300);
    let twice = BrowserReport { rate_permille: Some(2_000), ..report(7) };
    waits_at(&told_of(system_in_ad(), vec![twice, ad_report(500)], NOW + 500).now_playing.unwrap(), 61_300);
    waits_at(&told_of(system_in_ad(), vec![report(7), ad_report(60_000)], NOW + 60_000).now_playing.unwrap(), 60_300 + BROWSER_FRESH_MS);
}

#[test]
fn a_mid_roll_ad_still_matches() {
    let at_90 = BrowserReport { position_ms: 90_000, ..report(7) };
    let ad = BrowserReport { ad: true, position_ms: 3_000, position_at_ms: NOW + 500, ..report(7) };
    let paused = NowPlaying { playing: false, position_ms: 200, ..system() };
    let np = told_of(paused, vec![at_90, ad], NOW + 500).now_playing.unwrap();
    assert_eq!((np.playing, np.position_ms, np.video_id.as_deref()), (false, 90_500, Some(ONE)));
}

#[test]
fn an_ads_place_is_of_its_own_video() {
    let next = BrowserReport { video_id: TWO.into(), video_title: Some("drivers license".into()), ..ad_report(500) };
    let np = told_of(system_in_ad(), vec![report(7), next], NOW + 500).now_playing.unwrap();
    assert_eq!((np.position_ms, np.title.as_str()), (0, "drivers license"));
}

/// What the system shows of an ad: its names, its length, its clock, and that it plays (measured, docs/spikes/extension-gate.md).
fn system_in_ad() -> NowPlaying {
    NowPlaying { title: "Buy this".into(), artist: "A shop".into(), duration_ms: Some(15_000), position_ms: 1_000, ..system() }
}
fn ad_report(after_ms: u64) -> BrowserReport {
    BrowserReport { ad: true, session_title: Some("Buy this".into()), session_artist: Some("A shop".into()), position_ms: 3_000, position_at_ms: NOW + after_ms, ..report(7) }
}

/// The track as an ad leaves it, whatever the system calls it.
fn waits_at(np: &NowPlaying, position_ms: u64) {
    assert_eq!((np.title.as_str(), np.artist.as_str(), np.video_id.as_deref()), ("the cure", "OliviaRodrigoVEVO", Some(ONE)));
    assert_eq!((np.playing, np.position_now(NOW + 9_000), np.duration_ms), (false, position_ms, Some(214_340)));
}

#[test]
fn an_ad_before_the_video_shows_the_video_waiting_at_its_start() {
    waits_at(&told_of(system_in_ad(), vec![ad_report(0)], NOW).now_playing.unwrap(), 0);
}

#[test]
fn an_ad_amid_the_video_keeps_the_names_its_session_had() {
    // The page's player has the original title where the session has the translated one.
    let original = |report| BrowserReport { video_title: Some("la cura".into()), ..report };
    waits_at(&told_of(system_in_ad(), vec![original(report(7)), original(ad_report(500))], NOW + 500).now_playing.unwrap(), 60_800);
}

#[test]
fn the_system_a_step_behind_an_ad_still_shows_the_video() {
    // As it starts, the system still has the video's names; as it ends, still the ad's.
    waits_at(&told_of(system(), vec![report(7), ad_report(500)], NOW + 500).now_playing.unwrap(), 60_800);
    let back = BrowserReport { position_ms: 60_400, position_at_ms: NOW + 1_000, ..report(7) };
    let np = told_of(system_in_ad(), vec![report(7), ad_report(500), back], NOW + 1_000).now_playing.unwrap();
    assert_eq!((np.title.as_str(), np.playing, np.position_ms, np.duration_ms), ("the cure", true, 60_400, Some(214_340)));
}

#[test]
fn an_ad_whose_video_has_no_name_yet_does_nothing() {
    let unnamed = BrowserReport { video_title: None, ..ad_report(0) };
    assert_eq!(told_of(system_in_ad(), vec![unnamed], NOW), Enriched { now_playing: Some(system_in_ad()), matched: None });
}

#[test]
fn an_ad_of_another_video_does_nothing() {
    let next = BrowserReport { video_id: TWO.into(), session_title: Some("drivers license".into()), video_title: Some("drivers license".into()), position_at_ms: NOW + 1_000, ..report(7) };
    assert_eq!(told_of(system_in_ad(), vec![ad_report(500), next], NOW + 1_000).matched, None);
}

fn source(np: Option<NowPlaying>) -> (EnrichedSource, Arc<FakeSource>, BrowserCell) {
    let (fake, cell) = (Arc::new(FakeSource::default()), BrowserCell::default());
    fake.set(np);
    let router = SourceRouter::new(Some(fake.clone()), None, None);
    (EnrichedSource::new(Arc::new(router), cell.clone()), fake, cell)
}

#[test]
fn the_fake_source_is_enriched_like_the_system() {
    let at = crate::playback::now_ms();
    let (enriched, fake, cell) = source(Some(NowPlaying { source: "fake".into(), position_at_ms: at, ..system() }));
    cell.accept(BrowserReport { position_at_ms: at, ..report(7) });
    assert_eq!(enriched.current().unwrap().video_id.as_deref(), Some(ONE));
    assert_eq!(cell.matched().map(|r| r.tab_id), Some(7));
    // The player it acts on is the owner's.
    assert!(enriched.act(PlaybackAction::Pause, at));
    assert!(!fake.current().unwrap().playing);
    fake.set(None);
    assert_eq!(enriched.current(), None);
    assert_eq!(cell.matched(), None);
}

/// The system told of an ad (a signal) before the tab did (its next report): `ahead` as `EnrichedSource` holds it, from the
/// moment `NOW` when the two agreed.
fn agreed() -> (Ahead, Vec<Seen>) {
    let (mut ahead, cell) = (Ahead::default(), BrowserCell::default());
    cell.accept(report(7));
    let seen = cell.fresh(NOW);
    let now = ahead.settle(Some(system()), &seen, NOW);
    assert_eq!(now.now_playing.unwrap().video_id.as_deref(), Some(ONE));
    (ahead, seen)
}

#[test]
fn the_system_a_step_ahead_of_the_tab_waits_for_its_word() {
    let (mut ahead, seen) = agreed();
    let now = ahead.settle(Some(system_in_ad()), &seen, NOW + 100);
    let np = now.now_playing.unwrap();
    assert_eq!((np.title.as_str(), np.video_id.as_deref(), np.position_now(NOW + 100)), ("the cure", Some(ONE), 60_400));
    assert_eq!(now.matched.map(|report| report.tab_id), Some(7), "the lyrics stay on its video");
    // The word: an ad.
    let cell = BrowserCell::default();
    [report(7), ad_report(300)].into_iter().for_each(|report| cell.accept(report));
    waits_at(&ahead.settle(Some(system_in_ad()), &cell.fresh(NOW + 300), NOW + 300).now_playing.unwrap(), 60_600);
}

#[test]
fn a_tab_that_knows_nothing_of_the_new_track_lets_it_go() {
    let other = NowPlaying { title: "drivers license".into(), ..system() };
    let (mut ahead, seen) = agreed();
    assert_eq!(ahead.settle(Some(other.clone()), &seen, NOW + 100).now_playing.unwrap().title, "the cure");
    // It spoke after the change, and still of the old one: the new track is of something else in the same browser.
    let cell = BrowserCell::default();
    cell.accept(BrowserReport { position_ms: 60_600, position_at_ms: NOW + 300, ..report(7) });
    assert_eq!(ahead.settle(Some(other.clone()), &cell.fresh(NOW + 300), NOW + 300), Enriched { now_playing: Some(other), matched: None });
}

#[test]
fn a_tab_with_no_more_word_holds_the_new_track_for_a_moment_at_most() {
    let other = NowPlaying { title: "drivers license".into(), ..system() };
    let (mut ahead, seen) = agreed();
    assert_eq!(ahead.settle(Some(other.clone()), &seen, NOW + 100).now_playing.unwrap().title, "the cure");
    assert_eq!(ahead.settle(Some(other.clone()), &seen, NOW + 100 + AHEAD_MS).now_playing.unwrap().title, "drivers license");
}

/// The browser may tell the system that its page went before the page's last word comes, which is of a moment earlier: no other
/// comes after it, and the lyrics are not to stay on a video that is not there.
#[test]
fn a_page_that_went_is_not_waited_for() {
    let blank = NowPlaying { playing: false, position_ms: 60_100, position_at_ms: NOW + 100, ..system() };
    let other = NowPlaying { title: "drivers license".into(), ..system() };
    for np in [blank, other] {
        let (mut ahead, seen) = agreed();
        let has_left = |now: &Enriched| now.matched.as_ref().map(|report| (report.tab_id, report.left));
        assert_eq!(has_left(&ahead.settle(Some(np.clone()), &seen, NOW + 100)), Some((7, false)), "it may yet speak");
        let cell = BrowserCell::default();
        [report(7), BrowserReport { left: true, position_at_ms: NOW + 60, ..report(7) }].into_iter().for_each(|report| cell.accept(report));
        let now = ahead.settle(Some(np), &cell.fresh(NOW + 150), NOW + 150);
        assert_eq!(has_left(&now), Some((7, true)));
        // Its song is only held meanwhile, as at any blank.
        assert_eq!(now.now_playing.unwrap().video_id.as_deref(), Some(ONE));
    }
}

#[test]
fn only_another_name_from_the_same_player_waits() {
    let at = |np: Option<NowPlaying>| {
        let (mut ahead, seen) = agreed();
        ahead.settle(np, &seen, NOW + 100).now_playing
    };
    assert_eq!(at(None), None, "it closed");
    let spotify = NowPlaying { source: "mpris:spotify".into(), title: "drivers license".into(), ..system() };
    assert_eq!(at(Some(spotify.clone())), Some(spotify));
}

#[test]
fn a_seek_or_a_pause_the_system_tells_first_is_never_undone_by_the_tab() {
    // A short seek, a long one, a pause: the system's clock, on the tab's video, until the tab speaks of it.
    let seeks = [63_100, 200_000].map(|position_ms| NowPlaying { position_ms, position_at_ms: NOW + 100, ..system() });
    for moved in seeks.into_iter().chain([NowPlaying { position_ms: 60_100, position_at_ms: NOW + 100, playing: false, ..system() }]) {
        let (mut ahead, seen) = agreed();
        for after_ms in [100, 300, 90 + AHEAD_MS] {
            let now = ahead.settle(Some(moved.clone()), &seen, NOW + after_ms);
            let np = now.now_playing.unwrap();
            assert_eq!((np.position_now(NOW + 1_000), np.playing), (moved.position_now(NOW + 1_000), moved.playing), "{after_ms}");
            assert_eq!((np.video_id.as_deref(), now.matched.map(|report| report.tab_id)), (Some(ONE), Some(7)));
        }
        let cell = BrowserCell::default();
        let position_ms = moved.position_now(NOW + 400) + 40;
        cell.accept(BrowserReport { position_ms, position_at_ms: NOW + 400, playing: moved.playing, ..report(7) });
        assert_eq!(ahead.settle(Some(moved), &cell.fresh(NOW + 400), NOW + 400).now_playing.unwrap().position_ms, position_ms);
    }
}

#[test]
fn a_seek_the_tab_tells_first_is_the_tabs() {
    let (mut ahead, _) = agreed();
    let cell = BrowserCell::default();
    cell.accept(BrowserReport { position_ms: 63_400, position_at_ms: NOW + 100, ..report(7) });
    assert_eq!(ahead.settle(Some(system()), &cell.fresh(NOW + 100), NOW + 100).now_playing.unwrap().position_ms, 63_400);
}

#[test]
fn an_ad_waits_whatever_the_systems_clock_does() {
    let mut ahead = Ahead::default();
    let cell = BrowserCell::default();
    [report(7), ad_report(300)].into_iter().for_each(|report| cell.accept(report));
    let seen = cell.fresh(NOW + 300);
    waits_at(&ahead.settle(Some(system_in_ad()), &seen, NOW + 300).now_playing.unwrap(), 60_600);
    let again = NowPlaying { position_ms: 0, position_at_ms: NOW + 400, playing: false, ..system_in_ad() };
    waits_at(&ahead.settle(Some(again), &seen, NOW + 400).now_playing.unwrap(), 60_600);
}

/// A press on the page is known here before the system is read again (Windows, every 250 ms): the track is the tab's all along,
/// and goes, or stops, as the tab says.
#[test]
fn a_tab_that_says_first_that_it_plays_or_stopped_keeps_the_track() {
    for playing in [true, false] {
        let (mut ahead, cell) = (Ahead::default(), BrowserCell::default());
        let as_it_was = NowPlaying { playing: !playing, position_ms: 60_300, ..system() };
        cell.accept(BrowserReport { playing: !playing, ..report(7) });
        assert!(ahead.settle(Some(as_it_was.clone()), &cell.fresh(NOW), NOW).matched.is_some());
        cell.accept(BrowserReport { playing, position_ms: 60_350, position_at_ms: NOW + 100, ..report(7) });
        for after_ms in [100, 300, 99 + AHEAD_MS] {
            let now = ahead.settle(Some(as_it_was.clone()), &cell.fresh(NOW + after_ms), NOW + after_ms);
            let np = now.now_playing.unwrap();
            assert_eq!((now.matched.map(|report| report.tab_id), np.playing, np.position_ms), (Some(7), playing, 60_350), "{after_ms}");
        }
        // The system follows, with a clock of its own: the tab, which said it first, is still the finer one.
        let followed = NowPlaying { playing, position_ms: 60_900, position_at_ms: NOW + 400, ..system() };
        let now = ahead.settle(Some(followed), &cell.fresh(NOW + 400), NOW + 400).now_playing.unwrap();
        assert_eq!((now.playing, now.position_ms, now.position_at_ms), (playing, 60_350, NOW + 100));
    }
}

#[test]
fn a_tab_the_system_does_not_follow_loses_the_track() {
    let stopped = || NowPlaying { playing: false, position_ms: 60_300, ..system() };
    let begun = || {
        let (mut ahead, cell) = (Ahead::default(), BrowserCell::default());
        cell.accept(BrowserReport { playing: false, ..report(7) });
        ahead.settle(Some(stopped()), &cell.fresh(NOW), NOW);
        cell.accept(BrowserReport { position_at_ms: NOW + 100, ..report(7) });
        (ahead, cell)
    };
    let (mut ahead, cell) = begun();
    let on = |ahead: &mut Ahead, cell: &BrowserCell, after_ms| ahead.settle(Some(stopped()), &cell.fresh(NOW + after_ms), NOW + after_ms).matched.map(|report| report.tab_id);
    assert_eq!([100, 99 + AHEAD_MS, 100 + AHEAD_MS, 200 + AHEAD_MS].map(|after_ms| on(&mut ahead, &cell, after_ms)), [Some(7), Some(7), None, None]);
    // Nor for a moment, with another tab that says what the system does.
    let (mut ahead, cell) = begun();
    cell.accept(BrowserReport { playing: false, position_at_ms: NOW + 100, ..report(8) });
    assert_eq!(on(&mut ahead, &cell, 100), Some(8));
}

/// A system that says what `names` has and, once `blank`, holds it for as long as it is not released.
#[derive(Default)]
struct Holding {
    track: Mutex<Option<NowPlaying>>,
    blank: AtomicBool,
}
impl NowPlayingSource for Holding {
    fn name(&self) -> &'static str {
        "holding"
    }
    fn current(&self) -> Option<NowPlaying> {
        self.track.lock().unwrap().clone()
    }
    fn release(&self) -> bool {
        self.blank.load(Ordering::SeqCst) && self.track.lock().unwrap().take().is_some()
    }
}

/// Its track as the tab 7 had it and said its last word of, `ago_ms` before now.
fn after(last: impl Fn(BrowserReport) -> BrowserReport, blank: bool, ago_ms: u64) -> (EnrichedSource, Arc<Holding>, BrowserCell, u64) {
    let (at, holding, cell) = (crate::playback::now_ms() - ago_ms, Arc::new(Holding::default()), BrowserCell::default());
    let source = EnrichedSource::new(Arc::new(SourceRouter::new(None, None, Some(holding.clone()))), cell.clone());
    *holding.track.lock().unwrap() = Some(NowPlaying { position_at_ms: at, ..system() });
    cell.accept(BrowserReport { position_at_ms: at, ..report(7) });
    assert!(source.current().unwrap().video_id.is_some());
    cell.accept(last(BrowserReport { position_at_ms: at, page_visible: false, window_focused: false, ..report(7) }));
    holding.blank.store(blank, Ordering::SeqCst);
    (source, holding, cell, at)
}

#[test]
fn a_held_track_goes_a_second_after_its_page() {
    let left = |report| BrowserReport { left: true, ..report };
    assert_eq!(after(left, true, LEFT_MS).0.current(), None);
    assert!(after(left, true, LEFT_MS - 300).0.current().is_some(), "it may only be loading again");
    // The system is who says what plays.
    assert!(after(left, false, LEFT_MS + 200).0.current().is_some(), "it still names the track");
}

/// The consent taken back is a last word too, of a page that is still there.
#[test]
fn a_page_that_only_fell_silent_ends_nothing() {
    for blank in [true, false] {
        let (source, _, cell, _) = after(|report| report, blank, 1_200);
        assert!(source.current().is_some(), "{blank}");
        assert_eq!(cell.state(crate::playback::now_ms()).matched_tab, Some(7));
    }
}

#[test]
fn a_page_that_speaks_of_the_track_again_keeps_it() {
    let left = |report| BrowserReport { left: true, ..report };
    // The same tab, loaded again, and another one with the same song, wherever in it.
    for tab in [report(7), BrowserReport { playing: false, position_ms: 9_000, ..report(8) }] {
        let (source, _, cell, at) = after(left, true, LEFT_MS + 100);
        cell.accept(BrowserReport { position_at_ms: at + 900, ..tab });
        assert!(source.current().is_some());
    }
    // A track the page never had is not its to end.
    let (source, holding, _, at) = after(left, true, LEFT_MS + 100);
    *holding.track.lock().unwrap() = Some(NowPlaying { title: "drivers license".into(), position_at_ms: at, ..system() });
    assert!(source.current().is_some());
}

#[test]
fn only_the_tab_of_the_track_has_the_lyrics_on_it() {
    let at = crate::playback::now_ms();
    let (enriched, _fake, cell) = source(Some(NowPlaying { position_at_ms: at, ..system() }));
    cell.accept(BrowserReport { position_at_ms: at, ..report(7) });
    cell.set_attach(true, None, true);
    assert!(!cell.attached_to(7), "no track read yet");
    enriched.current();
    assert_eq!((cell.attached_to(7), cell.attached_to(8)), (true, false));
    assert_eq!((cell.timed_on(7), cell.timed_on(8)), (true, false));
    cell.set_attach(true, None, false);
    assert!(cell.attached_to(7) && !cell.timed_on(7), "lyrics with no time leave the captions be");
    cell.set_attach(false, Some(AttachBlocked::Hidden), true);
    assert!(!cell.attached_to(7));
}

#[test]
fn the_enriched_source_answers_when_the_system_does() {
    struct Unread;
    impl NowPlayingSource for Unread {
        fn name(&self) -> &'static str {
            "unread"
        }
        fn current(&self) -> Option<NowPlaying> {
            None
        }
        fn answered(&self) -> bool {
            false
        }
    }
    assert!(!EnrichedSource::new(Arc::new(Unread), BrowserCell::default()).answered());
    assert!(source(None).0.answered());
}

fn geometry() -> Geometry {
    Geometry {
        screen_x: -1_200.0,
        screen_y: 40.0,
        outer_width: 1_400.0,
        outer_height: 900.0,
        screen: Some(Area { x: -1_440.0, y: 0.0, width: 1_440.0, height: 900.0 }),
        inner_width: 1_400.0,
        inner_height: 780.0,
        device_pixel_ratio: 2.0,
        zoom: 1.0,
        video: Area { x: 24.0, y: -300.5, width: 640.0, height: 360.0 },
        controls_visible: false,
        fullscreen: false,
        page_at: Some(Point { x: 8.0, y: 80.0 }),
    }
}

#[test]
fn validation_refuses_bad_reports() {
    assert_eq!(validate(&BrowserReport { geometry: Some(geometry()), ..report(7) }), Ok(()), "a second screen, and a page scrolled");
    assert_eq!(validate(&BrowserReport { v: 2, ..report(7) }), Err(ReportError::Version));
    for id in ["abc", "../x", "OA2YUsJyQI0x", ""] {
        assert_eq!(validate(&BrowserReport { video_id: id.into(), ..report(7) }), Err(ReportError::VideoId), "{id}");
    }
    assert_eq!(validate(&BrowserReport { position_at_ms: 0, ..report(7) }), Err(ReportError::Numbers));
    assert_eq!(validate(&BrowserReport { rate_permille: Some(0), ..report(7) }), Err(ReportError::Numbers));
    let spoiled: [fn(&mut Geometry); 5] = [
        |g| g.device_pixel_ratio = 0.0,
        |g| g.device_pixel_ratio = f64::NAN,
        |g| g.screen_x = f64::INFINITY,
        |g| g.video.y = f64::NAN,
        |g| g.outer_width = -1.0,
    ];
    for (i, spoil) in spoiled.iter().enumerate() {
        let mut geometry = geometry();
        spoil(&mut geometry);
        assert_eq!(validate(&BrowserReport { geometry: Some(geometry), ..report(7) }), Err(ReportError::Numbers), "case {i}");
    }
}

/// The stores and the app update each at its own pace: the first report there was, word for word, is always one.
#[test]
fn an_older_and_a_newer_extension_are_both_understood() {
    let first = r#"{"v":1,"tabId":7,"provider":"youtube","videoId":"lineaext001","sessionTitle":"the cure","sessionArtist":"OliviaRodrigoVEVO","positionMs":60300,"positionAtMs":1800000000000,
        "playing":true,"ad":false,"pageVisible":true,"windowFocused":true,"hideCaptionsPref":true,
        "geometry":{"screenX":0,"screenY":0,"outerWidth":1400,"outerHeight":900,"innerWidth":1400,"innerHeight":780,"devicePixelRatio":2,"video":{"x":24,"y":0,"width":640,"height":360},"controlsVisible":false,"fullscreen":false}}"#;
    let whole: serde_json::Value = serde_json::from_str(first).unwrap();
    let read = |report: serde_json::Value| serde_json::from_value::<BrowserReport>(report).ok().filter(|report| validate(report).is_ok());
    let old = read(whole.clone()).unwrap();
    let geometry = old.geometry.clone().unwrap();
    assert_eq!((geometry.screen, geometry.zoom, geometry.page_at, old.left), (None, 1.0, None, false));
    // Of a newer one, what this app does not know.
    let mut newer = whole.clone();
    newer["mood"] = "blue".into();
    newer["geometry"]["dpi"] = 2.into();
    newer["geometry"]["video"]["depth"] = 1.into();
    assert_eq!(read(newer), Some(old.clone()));
    let without = |path: &[&str]| {
        let mut less = whole.clone();
        let (last, to) = path.split_last().unwrap();
        to.iter().fold(&mut less, |value, key| &mut value[*key]).as_object_mut().unwrap().remove(*last).unwrap();
        read(less)
    };
    // The track goes on, with no place for the strip.
    for part in ["screenX", "outerHeight", "innerWidth", "devicePixelRatio", "video", "controlsVisible", "fullscreen"] {
        assert_eq!(without(&["geometry", part]), Some(BrowserReport { geometry: None, ..old.clone() }), "{part}");
    }
    for part in ["sessionTitle", "ad", "pageVisible", "windowFocused", "hideCaptionsPref", "geometry"] {
        assert!(without(&[part]).is_some(), "{part}");
    }
    for part in ["v", "tabId", "provider", "videoId", "positionMs", "positionAtMs", "playing"] {
        assert_eq!(without(&[part]), None, "{part}");
    }
}

/// The gate's probe (tests/extension/probe-ext/manifest.json) and the id Chrome gave it there.
#[test]
fn extension_id_from_key_matches_a_known_pair() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../../tests/extension/probe-ext/manifest.json")).unwrap();
    assert_eq!(extension_id_from_key(manifest["key"].as_str().unwrap()).as_deref(), Some("kghgacieacagaapdppjmfemmdpmigfij"));
    assert_eq!(extension_id_from_key("not a key!"), None);
}

#[test]
fn attach_blocked_serializes_in_kebab_case() {
    use AttachBlocked::*;
    let all = [Off, Platform, Fullscreen, Ad, Unfocused, Hidden, Small, Place, NoLyrics, Player, WindowHidden, Home];
    let names = ["off", "platform", "fullscreen", "ad", "unfocused", "hidden", "small", "place", "no-lyrics", "player", "window-hidden", "home"];
    assert_eq!(serde_json::to_value(all).unwrap(), serde_json::json!(names));
}

#[test]
fn the_browsers_state_counts_the_tabs_that_report_now() {
    let cell = BrowserCell::default();
    cell.accept(report(3));
    cell.accept(BrowserReport { position_at_ms: NOW + 1_000, ..report(7) });
    cell.set_bridge(BridgeStatus::PortBusy);
    cell.set_attach(false, Some(AttachBlocked::NoLyrics), false);
    assert_eq!(cell.state(NOW + 1_000).tabs, 2);
    let state = serde_json::to_value(cell.state(NOW + 2_000)).unwrap();
    assert_eq!(state, serde_json::json!({ "bridge": "port-busy", "tabs": 1, "matchedTab": null, "attached": false, "attachBlocked": "no-lyrics" }));
}
