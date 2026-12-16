use super::*;
use serde_json::json;

/// A `stream --no-diff --micros --no-artwork` payload, last updated at `at_ms`.
fn payload(playing: bool, elapsed_ms: u64, at_ms: u64) -> serde_json::Value {
    json!({
        "bundleIdentifier": "com.google.Chrome",
        "title": "the cure",
        "artist": "Olivia Rodrigo",
        "album": "GUTS",
        "playing": playing,
        "durationMicros": 214_000_000u64,
        "elapsedTimeMicros": elapsed_ms * 1_000,
        "timestampEpochMicros": at_ms * 1_000,
    })
}

#[test]
fn payload_maps_title_artist_and_clock() {
    let np = now_playing_from_payload(&payload(true, 60_000, 1_765_000_000_000), 1_765_000_005_000).unwrap();
    assert_eq!(np.source, "mediaremote:com.google.Chrome");
    assert_eq!((np.title.as_str(), np.artist.as_str(), np.album.as_deref()), ("the cure", "Olivia Rodrigo", Some("GUTS")));
    assert_eq!(np.duration_ms, Some(214_000));
    assert_eq!(np.position_at_ms, 1_765_000_000_000, "the clock is the adapter's timestamp, not the read");
    assert_eq!(np.position_now(1_765_000_005_000), 65_000);
}

#[test]
fn the_playback_date_wins_over_the_timestamp() {
    let mut p = payload(true, 60_000, 1_765_000_000_400);
    p.as_object_mut().unwrap().insert("playbackDateEpochMicros".into(), json!(1_765_000_000_000_000u64));
    let np = now_playing_from_payload(&p, 1_765_000_005_000).unwrap();
    assert_eq!(np.position_at_ms, 1_765_000_000_000, "elapsed was valid at the player's date, not when it arrived");
    assert_eq!(np.position_now(1_765_000_005_000), 65_000);
}

#[test]
fn without_a_playback_date_the_timestamp_is_the_clock() {
    let np = now_playing_from_payload(&payload(true, 60_000, 1_765_000_000_400), 1_765_000_005_000).unwrap();
    assert_eq!(np.position_at_ms, 1_765_000_000_400);
}

#[test]
fn adapter_paused_position_does_not_run() {
    let np = now_playing_from_payload(&payload(false, 60_000, 1_000), 301_000).unwrap();
    assert_eq!(np.position_now(301_000), 60_000);
}

#[test]
fn missing_timestamp_uses_the_read_time() {
    let mut p = payload(true, 60_000, 0);
    p.as_object_mut().unwrap().remove("timestampEpochMicros");
    assert_eq!(now_playing_from_payload(&p, 9_000).unwrap().position_at_ms, 9_000);
}

#[test]
fn empty_payload_is_none() {
    assert!(now_playing_from_payload(&json!({}), 0).is_none());
    assert!(now_playing_from_payload(&serde_json::Value::Null, 0).is_none());
    assert!(now_playing_from_payload(&json!({"bundleIdentifier": "x", "title": " ", "playing": true}), 0).is_none());
}

#[test]
fn advertisement_is_none() {
    let mut p = payload(true, 0, 0);
    p["isAdvertisement"] = json!(true);
    assert!(now_playing_from_payload(&p, 0).is_none());
}

#[test]
fn stream_line_yields_its_payload() {
    let line = r#"{"type":"data","diff":false,"payload":{"title":"the cure","bundleIdentifier":"com.google.Chrome","playing":true}}"#;
    assert_eq!(payload_from_stream_line(line).unwrap()["title"], "the cure");
    assert!(payload_from_stream_line("perl: warning: something").is_none());
    assert!(payload_from_stream_line("").is_none());
}

#[test]
fn seek_jump_needs_recheck() {
    let before = now_playing_from_payload(&payload(true, 60_000, 10_000), 10_000).unwrap();
    let jumped = now_playing_from_payload(&payload(true, 90_000, 12_000), 12_000).unwrap();
    assert!(needs_recheck(Some(&before), &jumped));
}

#[test]
fn steady_playback_does_not_need_recheck() {
    let before = now_playing_from_payload(&payload(true, 60_000, 10_000), 10_000).unwrap();
    let later = now_playing_from_payload(&payload(true, 62_300, 12_000), 12_000).unwrap();
    assert!(!needs_recheck(Some(&before), &later), "300 ms of drift is not a seek");
    let paused = now_playing_from_payload(&payload(false, 62_000, 12_000), 12_000).unwrap();
    assert!(!needs_recheck(Some(&before), &paused));
    assert!(!needs_recheck(None, &later), "a first payload has nothing to compare with");
}

#[test]
fn another_track_does_not_need_recheck() {
    let before = now_playing_from_payload(&payload(true, 60_000, 10_000), 10_000).unwrap();
    let mut other = payload(true, 0, 12_000);
    other["title"] = json!("vampire");
    assert!(!needs_recheck(Some(&before), &now_playing_from_payload(&other, 12_000).unwrap()));
}

#[test]
fn adapter_restart_backs_off() {
    let secs: Vec<u64> = (0..7).map(|attempt| restart_delay(attempt).as_secs()).collect();
    assert_eq!(secs, vec![1, 2, 4, 8, 30, 30, 30]);
}

#[test]
fn actions_map_to_adapter_commands() {
    assert_eq!(adapter_args(PlaybackAction::Play), vec!["send", "0"]);
    assert_eq!(adapter_args(PlaybackAction::Pause), vec!["send", "1"]);
    assert_eq!(adapter_args(PlaybackAction::Next), vec!["send", "4"]);
    assert_eq!(adapter_args(PlaybackAction::Previous), vec!["send", "5"]);
    assert_eq!(adapter_args(PlaybackAction::Seek(60_000)), vec!["seek", "60000000"], "microseconds");
}

#[test]
fn a_new_recheck_supersedes_the_previous_one() {
    let gate = RecheckGate::default();
    let first = gate.begin();
    assert!(gate.is_current(first));
    let second = gate.begin();
    assert!(!gate.is_current(first), "the older recheck stops");
    assert!(gate.is_current(second));
}

/// A report with no track: a blink (held) or a quit (gone at once), by one rule.
mod blanks {
    use super::super::{blank, now_playing_from_payload, Blank, Feed};
    use crate::latest::Latest;
    use crate::own::{Os, OwnIdentity};
    use linea_core::player::OwnCell;
    use serde_json::json;

    fn cache() -> Latest {
        Latest::event_driven(OwnIdentity::for_os(Os::Mac, std::path::Path::new("/x/linea"), OwnCell::default()))
    }

    #[test]
    fn a_blank_is_a_blink_while_its_owner_runs() {
        assert_eq!(blank(&json!({}), Some(7), |pid| pid == 7), Blank::Blink, "the owner still runs");
        assert_eq!(blank(&json!({}), Some(7), |_| false), Blank::Quit, "the owner quit");
        assert_eq!(blank(&json!({"processIdentifier": 42}), Some(7), |pid| pid == 42), Blank::Quit, "the owner quit, another app is named");
        assert_eq!(blank(&json!({"processIdentifier": 42}), None, |_| false), Blank::Blink, "no owner known: MediaRemote still names an app");
        assert_eq!(blank(&json!({}), None, |_| true), Blank::Quit, "no owner known, no app named");
        assert_eq!(blank(&json!({"processIdentifier": 0}), None, |_| true), Blank::Quit, "pid 0 names no app");
    }

    /// Quitting Music drops its track at once; a blink while Music runs holds it paused, and the same
    /// track coming back keeps it.
    #[test]
    fn quitting_the_player_drops_its_track_at_once_and_a_blink_holds_it() {
        let playing = json!({"processIdentifier": 7, "bundleIdentifier": "com.apple.Music", "title": "Song", "artist": "Artist", "playing": true});
        for (running, held) in [(false, false), (true, true)] {
            let feed = Feed::new(cache(), Box::new(move |_| running));
            feed.report(&playing, now_playing_from_payload(&playing, 1_000), 1_000);
            feed.report(&json!({}), None, 2_000);
            assert_eq!(feed.current(2_000).is_some(), held, "owner running: {running}");
            if held {
                assert!(!feed.current(2_000).unwrap().playing, "a blink holds it paused");
                feed.report(&playing, now_playing_from_payload(&playing, 3_000), 3_000);
                assert!(feed.current(3_000).unwrap().playing, "back: the same track");
            }
        }
    }

    /// An app that clears its now-playing info a moment before its process exits reads as a blink
    /// at first; MediaRemote sends nothing after that, so the held blink checks its app again every
    /// `BLINK_RECHECK_MS`, and the track goes at the first check after the app is gone, not 30 s
    /// later.
    #[test]
    fn a_held_blink_goes_once_its_app_stops_running() {
        use super::super::BLINK_RECHECK_MS;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        let alive = Arc::new(AtomicBool::new(true));
        let checks = Arc::new(AtomicUsize::new(0));
        let (a, c) = (alive.clone(), checks.clone());
        let feed = Feed::new(
            cache(),
            Box::new(move |pid| {
                c.fetch_add(1, Ordering::SeqCst);
                pid == 7 && a.load(Ordering::SeqCst)
            }),
        );
        let playing = json!({"processIdentifier": 7, "bundleIdentifier": "com.spotify.client", "title": "Song", "playing": true});
        feed.report(&playing, now_playing_from_payload(&playing, 1_000), 1_000);
        feed.report(&json!({}), None, 2_000);
        assert!(feed.current(2_000).is_some(), "still running: a blink");
        assert!(feed.current(2_000 + BLINK_RECHECK_MS).is_some(), "checked again: still running");
        let after_two = checks.load(Ordering::SeqCst);
        assert!(feed.current(2_100 + BLINK_RECHECK_MS).is_some(), "not checked again before its time");
        assert_eq!(checks.load(Ordering::SeqCst), after_two);
        alive.store(false, Ordering::SeqCst);
        assert!(feed.current(2_000 + 2 * BLINK_RECHECK_MS).is_none(), "its app quit: gone at the next check");
        assert!(feed.current(2_000 + 3 * BLINK_RECHECK_MS).is_none());
        assert_eq!(checks.load(Ordering::SeqCst), after_two + 1, "nothing left to check");
    }

    /// The adapter stopping holds the track as it was, its clock running.
    #[test]
    fn the_adapter_stopping_holds_the_track_running() {
        let playing = json!({"processIdentifier": 7, "bundleIdentifier": "com.apple.Music", "title": "Song", "playing": true});
        let feed = Feed::new(cache(), Box::new(|_| false));
        feed.report(&playing, now_playing_from_payload(&playing, 1_000), 1_000);
        feed.stopped(2_000);
        assert!(feed.current(10_000).is_some_and(|np| np.playing));
    }
}
