use super::*;
use linea_core::playback::NowPlaying;
use crate::wake::{spawn_reader, Found, Look, ReaderHandle, Wake};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
        rate_permille: None,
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
fn an_answer_is_a_read_with_or_without_a_track_and_never_a_failure() {
    let latest = anyones();
    assert!(!latest.answered());
    latest.update(Err("no bus".into()), 0);
    assert!(!latest.answered(), "nobody was read");
    latest.update(Ok(vec![]), 10);
    assert!(latest.answered(), "nothing is playing");
    let quit = anyones();
    quit.gone();
    assert!(quit.answered(), "the Mac's first report with no track");
}

#[test]
fn brief_empty_metadata_keeps_the_last_track() {
    let latest = anyones();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 100);
    latest.update(Ok(vec![]), 1_000);
    assert_eq!(latest.current_at(1_000).unwrap().title, "the cure", "900 ms without metadata: same track");
    latest.update(Ok(vec![]), 1_101);
    assert!(latest.current_at(1_101).is_none(), "over 1 s: the player has nothing");
}

#[test]
fn metadata_coming_back_resets_the_grace() {
    let latest = anyones();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 500);
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 600)]), 600);
    latest.update(Ok(vec![]), 1_200);
    latest.update(Ok(vec![]), 2_100);
    assert_eq!(latest.current_at(2_100).unwrap().title, "the cure");
}

#[test]
fn reader_error_clears_the_current_track() {
    let latest = anyones();
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    latest.update(Err("bus gone".into()), 100);
    assert!(latest.current().is_none());
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 200)]), 200);
    assert_eq!(latest.current().unwrap().title, "the cure", "the reader recovers by itself");
}

#[test]
fn latest_keeps_the_owner_between_reads() {
    let latest = anyones();
    latest.update(Ok(vec![np("mpris:chrome", "a", true, 100)]), 100);
    latest.update(Ok(vec![np("mpris:chrome", "a", true, 200), np("mpris:spotify", "b", true, 900)]), 900);
    assert_eq!(latest.current().unwrap().source, "mpris:chrome");
}

/// A reader of one song, and how many times it read.
fn reader(wake: &Wake, pace: fn(Look) -> Option<Duration>, latest: &Latest, changed: Option<Wake>, playing: Arc<AtomicBool>) -> (ReaderHandle, Arc<AtomicUsize>) {
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = reads.clone();
    let read = move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Found { sessions: Ok(vec![np("mpris:spotify", "the cure", playing.load(Ordering::SeqCst), 0)]), quiet: false }
    };
    (spawn_reader("test", wake.clone(), latest.clone(), changed, pace, read), reads)
}

#[test]
fn a_reader_reads_at_once_then_as_it_is_woken_and_ends_with_its_handle() {
    let (wake, changed, latest, playing) = (Wake::default(), Wake::default(), anyones(), Arc::new(AtomicBool::new(false)));
    let (handle, reads) = reader(&wake, |_| None, &latest, Some(changed.clone()), playing.clone());
    let read = |times: usize| {
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(reads.load(Ordering::SeqCst), times);
    };
    read(1);
    assert_eq!(latest.current().unwrap().title, "the cure");
    let rung = |wake: &Wake| {
        let from = Instant::now();
        wake.wait(from - Duration::from_secs(1), Some(Duration::from_millis(1_100)));
        from.elapsed() < Duration::from_millis(80)
    };
    assert!(rung(&changed), "there is a track");
    wake.ring();
    read(2);
    assert!(!rung(&changed), "the same one, as it was");
    playing.store(true, Ordering::SeqCst);
    wake.ring();
    read(3);
    assert!(rung(&changed), "it plays");
    drop(handle);
    wake.ring();
    read(3);
}

#[test]
fn a_reader_goes_at_the_pace_of_what_it_found() {
    let (wake, latest, playing) = (Wake::default(), anyones(), Arc::new(AtomicBool::new(true)));
    let pace = |look: Look| (look.plays && look.seen).then_some(Duration::from_millis(250));
    let (_handle, reads) = reader(&wake, pace, &latest, None, playing);
    let in_a_second = || {
        let before = reads.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(1_050));
        reads.load(Ordering::SeqCst) - before
    };
    assert!((3..=5).contains(&in_a_second()));
    wake.watched(false);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(in_a_second(), 0, "nobody sees it");
    wake.watched(true);
    assert!((3..=5).contains(&in_a_second()));
}

#[test]
fn a_held_track_is_no_last_word() {
    let latest = anyones();
    assert!(!latest.unsettled());
    latest.update(Ok(vec![np("mpris:spotify", "the cure", true, 0)]), 0);
    assert!(!latest.unsettled());
    latest.update(Ok(vec![]), 100);
    assert!(latest.unsettled(), "blank for a moment");
    latest.update(Ok(vec![np("mpris:spotify", "vampire", true, 200)]), 200);
    assert!(!latest.unsettled());
    latest.update(Err("no manager".into()), 300);
    assert!(latest.unsettled());
}

#[test]
fn empty_grace_expires_without_another_read() {
    // An event-driven reader (MediaRemote) sends one empty report when the player stops, then nothing.
    let latest = anyones();
    latest.update(Ok(vec![np("mediaremote:com.google.Chrome", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![]), 100);
    assert!(latest.current_at(1_000).is_some());
    assert!(latest.current_at(1_101).is_none(), "the grace ran out with no new report");
}

#[test]
fn owner_blank_with_a_paused_player_keeps_the_owner_briefly() {
    let latest = anyones();
    let paused_spotify = || np("mpris:spotify", "drivers license", false, 0);
    latest.update(Ok(vec![np("mpris:chrome", "the cure", true, 0), paused_spotify()]), 0);
    latest.update(Ok(vec![paused_spotify()]), 300);
    assert_eq!(latest.current_at(300).unwrap().source, "mpris:chrome", "the owner blanked for a track change");
    latest.update(Ok(vec![paused_spotify()]), 1_301);
    assert_eq!(latest.current_at(1_301).unwrap().source, "mpris:spotify", "the owner is gone: the paused player");
}

#[test]
fn a_player_that_starts_playing_takes_over_at_once() {
    let latest = anyones();
    latest.update(Ok(vec![np("mpris:chrome", "the cure", true, 0)]), 0);
    latest.update(Ok(vec![np("mpris:spotify", "drivers license", true, 300)]), 300);
    assert_eq!(latest.current_at(300).unwrap().source, "mpris:spotify");
}

#[test]
fn refresh_takes_a_fresher_report_of_the_same_track() {
    let latest = anyones();
    latest.update(Ok(vec![np("mediaremote:x", "the cure", true, 1_000)]), 1_000);
    let mut fresh = np("mediaremote:x", "the cure", true, 2_000);
    fresh.position_ms = 60_000;
    assert!(latest.refresh_if_newer(fresh));
    assert_eq!(latest.current_at(2_000).unwrap().position_ms, 60_000);
}

#[test]
fn refresh_never_resurrects_or_rewinds() {
    let latest = anyones();
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 2_000)), "nothing cached: stays empty");
    assert!(latest.current_at(2_000).is_none());
    latest.update(Ok(vec![np("mediaremote:x", "the cure", true, 5_000)]), 5_000);
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 4_000)), "older report");
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "vampire", true, 6_000)), "another track");
    latest.update(Err("adapter stopped".into()), 6_000);
    assert!(!latest.refresh_if_newer(np("mediaremote:x", "the cure", true, 7_000)), "cleared by an error");
    assert!(latest.current_at(7_000).is_none());
}

/// A cache that leaves nothing out.
fn anyones() -> Latest {
    Latest::with_own(crate::own::OwnIdentity::nobody())
}

mod own_session {
    use super::np;
    use crate::own::{is_own_session, Os, OwnIdentity, OWN_MARK};
    use crate::Latest;
    use linea_core::playback::NowPlaying;
    use std::path::Path;

    const EXE: &str = "/opt/linea/linea";
    /// `printf %s /opt/linea/linea | sha256sum`
    const EXE_SHA256: &str = "c209eedab73b8b9d69810607ad45be2300362b234cba1cf18d76ba8f2fceb527";
    /// `printf %s /opt/other/linea | sha256sum`
    const OTHER_SHA256: &str = "de7520c3eea209273a7ee1c3c82ef1d03fb16c19eaf00889323b61c518b37b78";
    const MAC_WEBVIEW: &str = "mediaremote:com.apple.WebKit.GPU";
    const WINDOWS_WEBVIEW: &str = "gsmtc:msedgewebview2.exe";

    /// What the page tells the system: the artist, marked.
    fn marked(source: &str, artist: &str, playing: bool, at_ms: u64) -> NowPlaying {
        session(source, &format!("{artist}{OWN_MARK}"), playing, at_ms)
    }

    fn session(source: &str, artist: &str, playing: bool, at_ms: u64) -> NowPlaying {
        NowPlaying { artist: artist.into(), ..np(source, "Ed Sheeran - A Sua Forma", playing, at_ms) }
    }

    fn linux() -> OwnIdentity {
        OwnIdentity::for_os(Os::Linux, Path::new(EXE))
    }

    #[test]
    fn lineas_own_session_is_never_a_candidate() {
        let own_source = format!("mpris:org.webkit.app-{EXE_SHA256}.Sandboxed.instance-1");
        let latest = Latest::with_own(linux());
        latest.update(Ok(vec![session(&own_source, "Ed Sheeran", true, 900), session("mpris:spotify", "Olivia Rodrigo", false, 100)]), 900);
        assert_eq!(latest.current_at(900).unwrap().source, "mpris:spotify", "a paused app beats Linea's own playing session");
        let mut fresh = session(&own_source, "Ed Sheeran", true, 1_000);
        assert!(!latest.refresh_if_newer(fresh.clone()));
        fresh.source = "mpris:spotify".into();
        fresh.artist = "Olivia Rodrigo".into();
        assert!(latest.refresh_if_newer(fresh), "another app's report still refreshes");

        for (os, source) in [(Os::Mac, MAC_WEBVIEW), (Os::Windows, WINDOWS_WEBVIEW)] {
            let latest = Latest::with_own(OwnIdentity::for_os(os, Path::new(EXE)));
            latest.update(Ok(vec![marked(source, "Ed Sheeran", true, 900)]), 900);
            assert!(latest.current_at(900).is_none(), "{os:?}");
            latest.update(Ok(vec![marked(source, "Ed Sheeran", true, 1_000), session("gsmtc:Spotify.exe", "Olivia Rodrigo", false, 0)]), 1_000);
            assert_eq!(latest.current_at(1_000).unwrap().source, "gsmtc:Spotify.exe", "{os:?}");
        }
    }

    /// The page ends the artist of all it publishes with the mark, whoever's name is on it: an ad's advertiser is known
    /// from the first time the system shows it, with nothing told to anybody before.
    #[test]
    fn what_the_page_marks_is_own_from_the_first_sight() {
        for (os, source) in [(Os::Mac, MAC_WEBVIEW), (Os::Windows, WINDOWS_WEBVIEW)] {
            let own = OwnIdentity::for_os(os, Path::new(EXE));
            for artist in ["Advertiser", "Olivia Rodrigo", ""] {
                assert!(is_own_session(&marked(source, artist, true, 0), &own), "{os:?}: {artist}");
            }
            assert!(!is_own_session(&session(source, "Olivia Rodrigo", true, 0), &own), "{os:?}: another app's webview");
            // A play as the ad comes on pauses no other player: there is none.
            let latest = Latest::with_own(own);
            latest.update(Ok(vec![marked(source, "Advertiser", true, 0)]), 0);
            assert!(latest.current_at(0).is_none(), "{os:?}");
        }
    }

    #[test]
    fn linux_own_session_is_the_exact_exe_hash() {
        let own = linux();
        let is_own = |source: &str| is_own_session(&session(source, "Ed Sheeran", true, 0), &own);
        assert!(is_own(&format!("mpris:org.webkit.app-{EXE_SHA256}.Sandboxed.instance-3")));
        assert!(is_own(&format!("mpris:org.webkit.app-{EXE_SHA256}")));
        assert!(!is_own(&format!("mpris:org.webkit.app-{OTHER_SHA256}.Sandboxed.instance-3")), "another app's path");
        assert!(!is_own(&format!("mpris:org.webkit.app-{}.Sandboxed.instance-3", &EXE_SHA256[..32])), "a prefix of the hash");
        assert!(!is_own(&format!("mpris:org.webkit.app-{EXE_SHA256}0")), "a longer hash");
        assert!(!is_own("mpris:spotify"));
        let mac = OwnIdentity::for_os(Os::Mac, Path::new(EXE));
        assert!(!is_own_session(&marked(&format!("mpris:org.webkit.app-{EXE_SHA256}"), "Ed Sheeran", true, 0), &mac));
    }

    #[test]
    fn a_webview_session_of_another_app_is_kept() {
        for (os, source) in [(Os::Mac, MAC_WEBVIEW), (Os::Windows, WINDOWS_WEBVIEW)] {
            let own = OwnIdentity::for_os(os, Path::new(EXE));
            assert!(!is_own_session(&marked("mediaremote:com.spotify.client", "Ed Sheeran", true, 0), &own), "{os:?}: another source");
            assert!(!is_own_session(&session(source, "", true, 0), &own), "{os:?}: no artist, no mark");
            let latest = Latest::with_own(own);
            latest.update(Ok(vec![session(source, "Olivia Rodrigo", true, 0)]), 0);
            assert!(latest.current_at(0).is_some(), "{os:?}");
        }
    }
}

/// A source that stops answering, by reader: the polled ones (MPRIS, GSMTC) by the system's listing
/// (`presence.rs`), the Mac's MediaRemote by its cache (`Latest::event_driven`). One limit for all,
/// `QUIET_LIMIT_MS`.
mod quiet_sources {
    use super::np;
    use crate::own::{Os, OwnIdentity};
    use crate::presence::Presence;
    use crate::{Latest, QUIET_LIMIT_MS};
    use linea_core::playback::NowPlaying;

    const CHROME: &str = "mpris:chromium.instance1";
    const NO_ANSWER: Result<Option<NowPlaying>, &str> = Err("Did not receive a reply");

    fn linux() -> OwnIdentity {
        OwnIdentity::for_os(Os::Linux, std::path::Path::new("/x/linea"))
    }

    /// Chrome playing "Song" at 10 s, read at 1 s.
    fn song() -> NowPlaying {
        NowPlaying { position_ms: 10_000, ..np(CHROME, "Song", true, 1_000) }
    }

    /// One poll of a polled reader: the listing, then each listed player's read.
    fn poll(presence: &mut Presence, latest: &Latest, reads: Vec<(&str, Result<Option<NowPlaying>, &str>)>, at: u64) -> Option<NowPlaying> {
        presence.listed(&reads.iter().map(|(name, _)| name.to_string()).collect::<Vec<_>>());
        let players = reads.into_iter().filter_map(|(name, outcome)| presence.answered(name, outcome, at)).collect();
        latest.update(Ok(players), at);
        latest.current_at(at)
    }

    /// A player the system still lists but that misses its reads (Chrome under load) is still there,
    /// at its last answer, its clock running, for `QUIET_LIMIT_MS`: no blank, so nothing gives the
    /// track up. Past the limit it reads as paused where its clock was at the limit, and stays while
    /// listed; answering again, it plays on. Leaving the list takes it away; an answer with no track
    /// is a blank (`Latest`'s grace).
    #[test]
    fn a_listed_player_that_does_not_answer_is_its_last_answer_then_paused_past_the_limit() {
        let mut presence = Presence::new("mpris player");
        let latest = Latest::with_own(linux());
        poll(&mut presence, &latest, vec![(CHROME, Ok(Some(song())))], 1_000).expect("the track");
        // A read every 250 ms that gets no answer: the same track, its clock running, up to the limit.
        let mut at = 1_000;
        while at < 1_250 + QUIET_LIMIT_MS {
            at += 250;
            let held = poll(&mut presence, &latest, vec![(CHROME, NO_ANSWER)], at).expect("never blank while listed");
            assert_eq!((held.title.as_str(), held.playing, held.position_at_ms), ("Song", true, 1_000), "at {at}");
            assert_eq!(held.position_now(at), 10_000 + (at - 1_000));
        }
        // Past the limit (the first miss was at 1 250 ms): paused at the clock of the limit, still there.
        let stopped = 1_250 + QUIET_LIMIT_MS;
        for at in [stopped + 250, stopped + 60_000] {
            let held = poll(&mut presence, &latest, vec![(CHROME, NO_ANSWER)], at).expect("still listed");
            assert_eq!((held.title.as_str(), held.playing, held.position_ms), ("Song", false, 10_000 + (stopped - 1_000)), "at {at}");
        }
        let back = poll(&mut presence, &latest, vec![(CHROME, Ok(Some(NowPlaying { position_ms: 100_000, ..np(CHROME, "Song", true, stopped + 60_250) })))], stopped + 60_250);
        assert_eq!(back.map(|np| (np.playing, np.position_ms)), Some((true, 100_000)), "it answers again");
        // An answer with no track is a blank, and a later miss keeps that blank.
        assert!(presence.answered(CHROME, Ok::<_, &str>(None), stopped + 60_500).is_none());
        assert!(presence.answered(CHROME, NO_ANSWER, stopped + 60_750).is_none());
        // Off the list, it is gone: a miss after that is nothing.
        presence.answered(CHROME, Ok::<_, &str>(Some(song())), stopped + 61_000);
        presence.listed(&[]);
        assert!(presence.answered(CHROME, NO_ANSWER, stopped + 61_250).is_none());
    }

    /// The held clock never runs past the track's length, and the limit hands the clock over: a hung
    /// player keeps it from another that plays (the owner keeps the clock between equals) only until
    /// the limit, then it is paused and the other one plays.
    #[test]
    fn a_hung_player_keeps_the_clock_only_until_the_limit_and_never_past_its_length() {
        let mut presence = Presence::new("mpris player");
        let latest = Latest::with_own(linux());
        const SPOTIFY: &str = "mpris:spotify";
        let short = NowPlaying { duration_ms: Some(20_000), ..song() };
        poll(&mut presence, &latest, vec![(CHROME, Ok(Some(short)))], 1_000);
        poll(&mut presence, &latest, vec![(CHROME, NO_ANSWER)], 1_250);
        let spotify = |at| Ok(Some(np(SPOTIFY, "Other", true, at)));
        let before = poll(&mut presence, &latest, vec![(CHROME, NO_ANSWER), (SPOTIFY, spotify(1_250 + QUIET_LIMIT_MS))], 1_250 + QUIET_LIMIT_MS).unwrap();
        assert_eq!(before.source, CHROME, "within the limit the hung owner keeps the clock");
        assert_eq!(before.position_now(1_250 + QUIET_LIMIT_MS), 20_000, "never past its length");
        let after = poll(&mut presence, &latest, vec![(CHROME, NO_ANSWER), (SPOTIFY, spotify(1_500 + QUIET_LIMIT_MS))], 1_500 + QUIET_LIMIT_MS).unwrap();
        assert_eq!(after.source, SPOTIFY, "past the limit the one that plays takes the clock");
        let held = presence.answered(CHROME, NO_ANSWER, 1_750 + QUIET_LIMIT_MS).unwrap();
        assert_eq!((held.playing, held.position_ms), (false, 20_000), "paused at its length");
    }

    /// The listing itself gets no answer (D-Bus `ListNames` or GSMTC `GetSessions` past its
    /// timeout): every player of the last listing is read as unanswered, under the same limit.
    #[test]
    fn a_listing_that_does_not_answer_keeps_the_last_list() {
        let mut presence = Presence::new("mpris player");
        let latest = Latest::with_own(linux());
        poll(&mut presence, &latest, vec![(CHROME, Ok(Some(song()))), ("mpris:vlc", Ok(None))], 1_000);
        let read = |presence: &mut Presence, at| {
            let players = presence.unlisted("Did not receive a reply", at);
            latest.update(Ok(players), at);
            latest.current_at(at)
        };
        let held = read(&mut presence, 5_000).expect("the last list stands");
        assert_eq!((held.title.as_str(), held.playing, held.position_now(5_000)), ("Song", true, 14_000));
        assert!(read(&mut presence, 5_000 + QUIET_LIMIT_MS).is_some_and(|np| np.playing), "up to the limit");
        // A listing that has not answered past the limit is no listing: its players are gone.
        assert!(presence.unlisted("Did not receive a reply", 5_001 + QUIET_LIMIT_MS).is_empty(), "gone past the limit");
        assert!(!presence.has_players());
        // A listing that answers again starts over, and so does its silence.
        presence.listed(&[CHROME.to_string()]);
        presence.answered(CHROME, Ok::<_, &str>(Some(song())), 40_000);
        assert_eq!(presence.unlisted("Did not receive a reply", 40_250).len(), 1, "a new silence, a new limit");
    }

    /// The source not answering during a hold is no news: the paused player that replaces the owner
    /// after the 1 s of `owner_blanked` still does, not nothing.
    #[test]
    fn an_unanswered_source_keeps_the_held_replacement() {
        let latest = Latest::event_driven(linux());
        latest.update(Ok(vec![np("mediaremote:com.apple.Music", "Song", true, 1_000)]), 1_000);
        latest.update(Ok(vec![np("mediaremote:com.spotify.client", "Other", false, 2_000)]), 2_000);
        latest.unanswered(2_500);
        assert_eq!(latest.current_at(2_500).unwrap().title, "Song", "within the second: still the owner");
        assert_eq!(latest.current_at(3_001).map(|np| np.title), Some("Other".to_string()), "after it: the paused player");
    }

    /// A report of Linea's own session is no news of the other apps either (the cache leaves it
    /// out, so the read is empty): during the 1 s of `owner_blanked` the paused player that replaces
    /// the owner still does. A report with no track at all is news: nothing replaces the owner.
    #[test]
    fn an_own_report_keeps_the_held_replacement() {
        /// `printf %s /x/linea | shasum -a 256`: Linea's own session under the Linux rule.
        const OWN: &str = "mpris:org.webkit.app-9c4e05720764a308b53150d54fed17c15b33f9610b29daefb07f24cd7b8b130c";
        for (report, after) in [(vec![np(OWN, "Video", true, 2_500)], Some("Other".to_string())), (Vec::new(), None)] {
            let latest = Latest::event_driven(linux());
            latest.update(Ok(vec![np("mediaremote:com.apple.Music", "Song", true, 1_000)]), 1_000);
            latest.update(Ok(vec![np("mediaremote:com.spotify.client", "Other", false, 2_000)]), 2_000);
            latest.update(Ok(report), 2_500);
            assert_eq!(latest.current_at(2_500).unwrap().title, "Song", "within the second: still the owner");
            assert_eq!(latest.current_at(3_001).map(|np| np.title), after, "after it");
        }
    }

    /// Two holds at once: the shorter wins. The Mac's adapter stops (a 30 s hold of a playing track)
    /// and the restarted one names a paused app instead: the old track goes after the 1 s of
    /// `owner_blanked`, counted from the start of the hold, not after 30 s.
    #[test]
    fn a_long_hold_ends_after_the_owner_blanked_second_when_another_app_is_named() {
        let latest = Latest::event_driven(linux());
        latest.update(Ok(vec![np("mediaremote:com.apple.Music", "Song", true, 1_000)]), 1_000);
        latest.unanswered(2_000);
        latest.update(Ok(vec![np("mediaremote:com.spotify.client", "Other", false, 2_500)]), 2_500);
        assert_eq!(latest.current_at(2_500).unwrap().title, "Song", "within the second: still the owner");
        assert_eq!(latest.current_at(3_001).unwrap().title, "Other", "after it: the named app, not 30 s later");
    }

    /// The Mac: MediaRemote reports one track, only when it changes. An empty report holds the track
    /// paused where its clock was for the limit: the same track coming back keeps it (no new epoch),
    /// another track replaces it at once, and past the limit it is given up.
    #[test]
    fn a_mediaremote_blank_holds_the_track_paused_for_the_limit() {
        const MUSIC: &str = "mediaremote:com.apple.Music";
        let latest = Latest::event_driven(linux());
        let track = |at| NowPlaying { position_ms: 10_000, ..np(MUSIC, "Song", true, at) };
        latest.update(Ok(vec![track(1_000)]), 1_000);
        latest.update(Ok(vec![]), 3_000);
        for at in [3_000, 3_000 + QUIET_LIMIT_MS] {
            let held = latest.current_at(at).expect("held through the limit");
            assert_eq!((held.title.as_str(), held.playing, held.position_now(at)), ("Song", false, 12_000), "at {at}");
        }
        assert!(latest.current_at(3_001 + QUIET_LIMIT_MS).is_none(), "past the limit: given up");
        // Back within the limit: the same track; another track instead replaces it at once.
        latest.update(Ok(vec![track(40_000)]), 40_000);
        latest.update(Ok(vec![]), 41_000);
        latest.update(Ok(vec![track(50_000)]), 50_000);
        assert_eq!(latest.current_at(50_000).map(|np| (np.title, np.playing)), Some(("Song".to_string(), true)));
        latest.update(Ok(vec![]), 51_000);
        latest.update(Ok(vec![np(MUSIC, "Next", true, 51_200)]), 51_200);
        assert_eq!(latest.current_at(51_200).unwrap().title, "Next");
    }

    /// The Mac's adapter stops and is restarted (1, 2, 4, 8 s apart): the source does not answer,
    /// so its track is held as it was, its clock running, for the limit; the restarted adapter's
    /// first report of the same track keeps it, and with no report the track is given up at the limit.
    #[test]
    fn a_stopped_mediaremote_adapter_holds_the_track_running_for_the_limit() {
        const MUSIC: &str = "mediaremote:com.apple.Music";
        let latest = Latest::event_driven(linux());
        let track = NowPlaying { position_ms: 10_000, ..np(MUSIC, "Song", true, 1_000) };
        latest.update(Ok(vec![track.clone()]), 1_000);
        latest.unanswered(2_000);
        let held = latest.current_at(17_000).expect("held while the adapter restarts");
        assert_eq!((held.playing, held.position_now(17_000)), (true, 26_000));
        latest.update(Ok(vec![NowPlaying { position_ms: 27_000, position_at_ms: 18_000, ..track.clone() }]), 18_000);
        assert_eq!(latest.current_at(18_000).map(|np| np.position_ms), Some(27_000), "the restarted adapter's report settles it");
        latest.unanswered(20_000);
        assert!(latest.current_at(20_000 + QUIET_LIMIT_MS).is_some());
        assert!(latest.current_at(20_001 + QUIET_LIMIT_MS).is_none(), "no report within the limit: given up");
    }

    /// The page that had the track is gone (the browser's extension said so): the hold ends, if it is one of a track the system
    /// does not name any more.
    #[test]
    fn a_track_whose_page_is_gone_is_released_only_once_the_system_names_none() {
        let begun = || {
            let latest = Latest::event_driven(linux());
            latest.update(Ok(vec![np("mediaremote:com.google.Chrome", "Song", true, 1_000)]), 1_000);
            latest
        };
        let latest = begun();
        assert!(!latest.release() && latest.current_at(1_100).is_some(), "the system names it");
        latest.unanswered(2_000);
        assert!(!latest.release() && latest.current_at(2_100).is_some(), "the system does not answer");
        let own = "mpris:org.webkit.app-9c4e05720764a308b53150d54fed17c15b33f9610b29daefb07f24cd7b8b130c";
        latest.update(Ok(vec![np(own, "Video", true, 2_200)]), 2_200);
        assert!(!latest.release(), "nor is Linea's own session news of the others");
        latest.update(Ok(vec![]), 2_500);
        assert!(latest.release() && latest.current_at(2_600).is_none());
        assert!(!latest.release(), "there is nothing left to go");
        // The paused player the system named meanwhile is what is left.
        let latest = begun();
        latest.update(Ok(vec![np("mediaremote:com.spotify.client", "Other", false, 2_000)]), 2_000);
        assert!(latest.release());
        assert_eq!(latest.current_at(2_100).unwrap().title, "Other");
        // One that came back is nobody's to release.
        let latest = begun();
        latest.update(Ok(vec![]), 2_000);
        latest.update(Ok(vec![np("mediaremote:com.google.Chrome", "Song", true, 2_500)]), 2_500);
        latest.unanswered(3_000);
        assert!(!latest.release());
    }

    /// The polled readers keep the 1 s grace for a blank: their listing owns presence.
    #[test]
    fn a_polled_reader_still_gives_a_blank_up_after_the_grace() {
        let latest = Latest::with_own(linux());
        latest.update(Ok(vec![song()]), 1_000);
        latest.update(Ok(vec![]), 2_000);
        assert!(latest.current_at(3_001).is_none());
    }
}
