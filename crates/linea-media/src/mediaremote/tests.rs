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

    /// One rule, for the blank report and for each re-check: the app behind the blank (its owner, or
    /// with none known the app MediaRemote names) still runs.
    #[test]
    fn a_blank_is_a_blink_while_its_app_runs() {
        assert_eq!(blank(Some(7), None, |pid| pid == 7), Blank::Blink, "the owner still runs");
        assert_eq!(blank(Some(7), None, |_| false), Blank::Quit, "the owner quit");
        assert_eq!(blank(Some(7), Some(42), |pid| pid == 42), Blank::Quit, "the owner quit, another app is named");
        assert_eq!(blank(None, Some(42), |pid| pid == 42), Blank::Blink, "no owner known: the named app runs");
        assert_eq!(blank(None, Some(42), |_| false), Blank::Quit, "no owner known: the named app is gone");
        assert_eq!(blank(None, None, |_| true), Blank::Quit, "no owner known, no app named");
    }

    /// `kill(pid, 0)`: this process runs; pid 1 (launchd, init) runs as another user and answers
    /// `EPERM`, which is running too; a child that exited and was reaped is gone; pid 0 is no app.
    #[cfg(unix)]
    #[test]
    fn a_process_runs_until_it_exits_even_as_another_user() {
        use super::super::process_runs;
        assert!(process_runs(std::process::id()));
        // SAFETY: plain reads of this process's ids and a signal 0, which sends nothing.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(unsafe { libc::kill(1, 0) }, -1);
            assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::EPERM), "pid 1 is another user's");
        }
        assert!(process_runs(1), "EPERM: running");
        let mut child = std::process::Command::new("/bin/sh").args(["-c", "exit 0"]).spawn().expect("sh");
        let pid = child.id();
        child.wait().expect("reaped");
        assert!(!process_runs(pid), "exited and reaped");
        assert!(!process_runs(0));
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

    /// A report of Linea's own webview while another app's blink is held is not that app's: the
    /// blink is still held, and still re-checked, so the app quitting later drops its track at the
    /// next check.
    #[test]
    fn lineas_own_report_keeps_a_held_blinks_recheck() {
        use super::super::BLINK_RECHECK_MS;
        use linea_core::playback::NowPlaying;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        /// `printf %s /x/linea | shasum -a 256`: Linea's own session under the Linux rule.
        const OWN: &str = "mpris:org.webkit.app-9c4e05720764a308b53150d54fed17c15b33f9610b29daefb07f24cd7b8b130c";
        let alive = Arc::new(AtomicBool::new(true));
        let a = alive.clone();
        let own = OwnIdentity::for_os(Os::Linux, std::path::Path::new("/x/linea"), OwnCell::default());
        let feed = Feed::new(Latest::event_driven(own), Box::new(move |pid| pid == 7 && a.load(Ordering::SeqCst)));
        let music = json!({"processIdentifier": 7, "bundleIdentifier": "com.apple.Music", "title": "Song", "playing": true});
        feed.report(&music, now_playing_from_payload(&music, 1_000), 1_000);
        feed.report(&json!({}), None, 2_000);
        let linea = NowPlaying { source: OWN.into(), ..now_playing_from_payload(&music, 2_100).unwrap() };
        feed.report(&json!({"processIdentifier": 99}), Some(linea), 2_100);
        assert_eq!(feed.current(2_100).map(|np| np.source), Some("mediaremote:com.apple.Music".to_string()), "still the held blink");
        alive.store(false, Ordering::SeqCst);
        assert!(feed.current(2_000 + BLINK_RECHECK_MS).is_none(), "Music quit: gone at the next check");
    }

    /// A report of Linea's own webview while another app's track is shown (no blink held) hides
    /// that app from MediaRemote: its track is held by the rule of a blank report, so it is
    /// re-checked, and the app quitting later drops its track at the next check, not 30 s later. An
    /// app that already quit drops it at once.
    #[test]
    fn lineas_own_report_over_another_apps_track_is_rechecked() {
        use super::super::BLINK_RECHECK_MS;
        use linea_core::playback::NowPlaying;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        /// `printf %s /x/linea | shasum -a 256`: Linea's own session under the Linux rule.
        const OWN: &str = "mpris:org.webkit.app-9c4e05720764a308b53150d54fed17c15b33f9610b29daefb07f24cd7b8b130c";
        const MUSIC: &str = "mediaremote:com.apple.Music";
        let music = json!({"processIdentifier": 7, "bundleIdentifier": "com.apple.Music", "title": "Song", "playing": true});
        let linea = |at| NowPlaying { source: OWN.into(), ..now_playing_from_payload(&music, at).unwrap() };
        let feed_with = |alive: Arc<AtomicBool>, checks: Arc<AtomicUsize>| {
            let own = OwnIdentity::for_os(Os::Linux, std::path::Path::new("/x/linea"), OwnCell::default());
            Feed::new(
                Latest::event_driven(own),
                Box::new(move |pid| {
                    checks.fetch_add(1, Ordering::SeqCst);
                    pid == 7 && alive.load(Ordering::SeqCst)
                }),
            )
        };

        let (alive, checks) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicUsize::new(0)));
        let feed = feed_with(alive.clone(), checks.clone());
        feed.report(&music, now_playing_from_payload(&music, 1_000), 1_000);
        feed.report(&json!({"processIdentifier": 99}), Some(linea(2_000)), 2_000);
        assert_eq!(feed.current(2_000).map(|np| np.source), Some(MUSIC.to_string()), "Music runs: held");
        // Linea's player reports again and again: the re-check keeps its own pace.
        feed.report(&json!({"processIdentifier": 99}), Some(linea(2_100)), 2_100);
        feed.report(&json!({"processIdentifier": 99}), Some(linea(2_200)), 2_200);
        let before = checks.load(Ordering::SeqCst);
        assert!(feed.current(2_000 + BLINK_RECHECK_MS).is_some(), "checked again: still running");
        assert_eq!(checks.load(Ordering::SeqCst), before + 1);
        alive.store(false, Ordering::SeqCst);
        assert!(feed.current(2_000 + 2 * BLINK_RECHECK_MS).is_none(), "Music quit: gone at the next check");

        let feed = feed_with(Arc::new(AtomicBool::new(true)), Arc::default());
        feed.report(&music, now_playing_from_payload(&music, 1_000), 1_000);
        let quit = Arc::new(AtomicBool::new(false));
        let feed_quit = feed_with(quit, Arc::default());
        feed_quit.report(&music, now_playing_from_payload(&music, 1_000), 1_000);
        feed_quit.report(&json!({"processIdentifier": 99}), Some(linea(2_000)), 2_000);
        assert!(feed_quit.current(2_000).is_none(), "Music already quit: gone at once");
        // The same track of Music coming back ends the hold: it plays on, with nothing to re-check.
        feed.report(&json!({"processIdentifier": 99}), Some(linea(2_000)), 2_000);
        feed.report(&music, now_playing_from_payload(&music, 3_000), 3_000);
        assert!(feed.current(3_000 + BLINK_RECHECK_MS).is_some_and(|np| np.playing));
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
