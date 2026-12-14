use super::*;
use linea_core::playback::NowPlaying;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn np(source: &str, title: &str, playing: bool, at_ms: u64) -> NowPlaying {
    NowPlaying {
        source: source.into(),
        title: title.into(),
        artist: "Olivia Rodrigo".into(),
        album: None,
        duration_ms: Some(214_000),
        position_ms: 1_000,
        position_at_ms: at_ms,
        playing,
        video_id: None,
    }
}

#[test]
fn playing_beats_paused() {
    let chosen = choose(vec![np("mpris:vlc", "a", false, 900), np("mpris:spotify", "b", true, 100)], None);
    assert_eq!(chosen.unwrap().source, "mpris:spotify");
}

#[test]
fn paused_with_track_beats_nothing() {
    assert_eq!(choose(vec![np("mpris:vlc", "a", false, 0)], None).unwrap().source, "mpris:vlc");
    assert!(choose(vec![], None).is_none());
}

#[test]
fn two_playing_sessions_keep_the_current_owner() {
    let sessions = || vec![np("mpris:chrome", "a", true, 500), np("mpris:spotify", "b", true, 900)];
    assert_eq!(choose(sessions(), Some("mpris:chrome")).unwrap().source, "mpris:chrome");
    assert_eq!(choose(sessions(), Some("mpris:spotify")).unwrap().source, "mpris:spotify");
    assert_eq!(choose(sessions(), None).unwrap().source, "mpris:spotify", "without an owner, the freshest");
}

#[test]
fn owner_that_paused_loses_to_one_playing() {
    let sessions = vec![np("mpris:chrome", "a", false, 900), np("mpris:spotify", "b", true, 100)];
    assert_eq!(choose(sessions, Some("mpris:chrome")).unwrap().source, "mpris:spotify");
}

#[test]
fn equal_sessions_break_ties_by_name() {
    let sessions = vec![np("mpris:b", "a", true, 100), np("mpris:a", "b", true, 100)];
    assert_eq!(choose(sessions, None).unwrap().source, "mpris:a");
}

#[test]
fn brief_empty_metadata_keeps_the_last_track() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 100);
    latest.update(Ok(vec![]), 1_000);
    assert_eq!(latest.current_at(1_000).unwrap().title, "the cure", "900 ms without metadata: same track");
    latest.update(Ok(vec![]), 1_101);
    assert!(latest.current_at(1_101).is_none(), "over 1 s: the player has nothing");
}

#[test]
fn metadata_coming_back_resets_the_grace() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 500);
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 600)]), 600);
    latest.update(Ok(vec![]), 1_200);
    latest.update(Ok(vec![]), 2_100);
    assert_eq!(latest.current_at(2_100).unwrap().title, "the cure");
}

#[test]
fn reader_error_clears_the_current_track() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Err("bus gone".into()), 100);
    assert!(latest.current().is_none());
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 200)]), 200);
    assert_eq!(latest.current().unwrap().title, "the cure", "the reader recovers by itself");
}

#[test]
fn latest_keeps_the_owner_between_reads() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mpris:chrome", "a", true, 100)]), 100);
    latest.update(Ok(vec![np("mpris:chrome", "a", true, 200), np("mpris:spotify", "b", true, 900)]), 900);
    assert_eq!(latest.current().unwrap().source, "mpris:chrome");
}

#[test]
fn poller_stops_when_the_handle_drops() {
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = reads.clone();
    let latest = Latest::default();
    let handle = spawn_poller("test", Duration::from_millis(5), latest.clone(), move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(vec![np("mpris:spotify", "the cure", true, 0)])
    });
    std::thread::sleep(Duration::from_millis(100));
    assert!(reads.load(Ordering::SeqCst) > 2);
    assert_eq!(latest.current().unwrap().title, "the cure");
    drop(handle);
    std::thread::sleep(Duration::from_millis(50));
    let after_drop = reads.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(reads.load(Ordering::SeqCst), after_drop);
}

#[test]
fn empty_grace_expires_without_another_read() {
    // An event-driven reader (MediaRemote) sends one empty report when the player stops, then nothing.
    let latest = Latest::default();
    latest.update(Ok(vec![np("mediaremote:com.google.Chrome", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 100);
    assert!(latest.current_at(1_000).is_some());
    assert!(latest.current_at(1_101).is_none(), "the grace ran out with no new report");
}

#[test]
fn owner_blank_with_a_paused_player_keeps_the_owner_briefly() {
    let latest = Latest::default();
    let paused_spotify = || np("mpris:spotify", "drivers license", false, 0);
    latest.update(Ok(vec![np("mpris:chrome", "the cure", true, 0), paused_spotify()]), 0);
    latest.update(Ok(vec![paused_spotify()]), 300);
    assert_eq!(latest.current_at(300).unwrap().source, "mpris:chrome", "the owner blanked for a track change");
    latest.update(Ok(vec![paused_spotify()]), 1_301);
    assert_eq!(latest.current_at(1_301).unwrap().source, "mpris:spotify", "the owner is gone: the paused player");
}

#[test]
fn a_player_that_starts_playing_takes_over_at_once() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mpris:chrome", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![np("mpris:spotify", "drivers license", true, 300)]), 300);
    assert_eq!(latest.current_at(300).unwrap().source, "mpris:spotify");
}

#[test]
fn refresh_takes_a_fresher_report_of_the_same_track() {
    let latest = Latest::default();
    latest.update(Ok(vec![np("mediaremote:x", "the cure", true, 1_000)]), 1_000);
    let mut fresh = np("mediaremote:x", "the cure", true, 2_000);
    fresh.position_ms = 60_000;
    assert!(latest.refresh_if_newer(fresh));
    assert_eq!(latest.current_at(2_000).unwrap().position_ms, 60_000);
}

#[test]
fn refresh_never_resurrects_or_rewinds() {
    let latest = Latest::default();
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 2_000)), "nothing cached: stays empty");
    assert!(latest.current_at(2_000).is_none());
    latest.update(Ok(vec![np("mediaremote:x", "the cure", true, 5_000)]), 5_000);
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 4_000)), "older report");
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "vampire", true, 6_000)), "another track");
    latest.update(Err("adapter stopped".into()), 6_000);
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 7_000)), "cleared by an error");
    assert!(latest.current_at(7_000).is_none());
}
