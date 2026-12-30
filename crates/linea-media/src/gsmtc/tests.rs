use super::*;

const UNIX_EPOCH_UNIVERSAL: i64 = 116_444_736_000_000_000;

/// A GSMTC session as read at unix ms `now`, last updated `age_ms` before.
fn fields(status: GsmtcStatus, position_ms: i64, now: u64, age_ms: u64) -> GsmtcFields {
    GsmtcFields {
        app_id: "Spotify.exe".into(),
        title: "the cure".into(),
        artist: "Olivia Rodrigo".into(),
        album: Some("GUTS".into()),
        status,
        position_ticks: position_ms * 10_000,
        end_ticks: 214_000 * 10_000,
        last_updated_universal: UNIX_EPOCH_UNIVERSAL + (now - age_ms) as i64 * 10_000,
    }
}

#[test]
fn universal_time_epoch_is_zero() {
    assert_eq!(universal_time_to_unix_ms(UNIX_EPOCH_UNIVERSAL), 0);
    assert_eq!(universal_time_to_unix_ms(UNIX_EPOCH_UNIVERSAL + 15_000), 1, "100 ns units");
}

#[test]
fn gsmtc_position_runs_from_last_updated_time() {
    let now = 1_765_000_000_000;
    let np = now_playing_from_fields(&fields(GsmtcStatus::Playing, 60_000, now, 5_000), now).unwrap();
    assert_eq!(np.position_at_ms, now - 5_000);
    assert_eq!(np.position_now(now), 65_000, "GSMTC only updates on events: the clock runs from LastUpdatedTime");
}

#[test]
fn gsmtc_paused_position_does_not_run() {
    let now = 1_765_000_000_000;
    let np = now_playing_from_fields(&fields(GsmtcStatus::Paused, 60_000, now, 300_000), now).unwrap();
    assert!(!np.playing);
    assert_eq!(np.position_now(now), 60_000);
}

#[test]
fn gsmtc_unknown_or_future_last_updated_uses_the_read_time() {
    let now = 1_765_000_000_000;
    let mut unknown = fields(GsmtcStatus::Playing, 60_000, now, 0);
    unknown.last_updated_universal = 0;
    assert_eq!(now_playing_from_fields(&unknown, now).unwrap().position_at_ms, now);
    let mut future = fields(GsmtcStatus::Playing, 60_000, now, 0);
    future.last_updated_universal += 60_000 * 10_000;
    assert_eq!(now_playing_from_fields(&future, now).unwrap().position_at_ms, now);
}

#[test]
fn gsmtc_maps_the_track() {
    let now = 1_765_000_000_000;
    let np = now_playing_from_fields(&fields(GsmtcStatus::Playing, 60_000, now, 0), now).unwrap();
    assert_eq!(np.source, "gsmtc:Spotify.exe");
    assert_eq!((np.title.as_str(), np.artist.as_str(), np.album.as_deref()), ("the cure", "Olivia Rodrigo", Some("GUTS")));
    assert_eq!(np.duration_ms, Some(214_000));
    assert_eq!(np.position_ms, 60_000);
}

#[test]
fn gsmtc_without_title_and_artist_is_none() {
    let mut empty = fields(GsmtcStatus::Playing, 0, 1_000, 0);
    empty.title = " ".into();
    empty.artist = String::new();
    assert!(now_playing_from_fields(&empty, 1_000).is_none());
}

#[test]
fn gsmtc_zero_end_time_has_no_duration() {
    let mut live = fields(GsmtcStatus::Playing, 0, 1_000, 0);
    live.end_ticks = 0;
    assert_eq!(now_playing_from_fields(&live, 1_000).unwrap().duration_ms, None);
}

#[test]
fn gsmtc_negative_position_is_zero() {
    let np = now_playing_from_fields(&fields(GsmtcStatus::Playing, -500, 1_000, 0), 1_000).unwrap();
    assert_eq!(np.position_ms, 0);
}

#[test]
fn gsmtc_app_id_round_trips_through_the_source() {
    assert_eq!(app_id_for_source("gsmtc:Spotify.exe"), Some("Spotify.exe"));
    assert_eq!(app_id_for_source("mpris:spotify"), None);
}

#[test]
fn act_targets_the_session_playing_the_current_track() {
    let now = 1_765_000_000_000;
    let mut paused = fields(GsmtcStatus::Paused, 10_000, now, 0);
    paused.app_id = "Chrome".into();
    paused.title = "vampire".into();
    let mut playing = fields(GsmtcStatus::Playing, 60_000, now, 0);
    playing.app_id = "Chrome".into();
    let mut other_app = fields(GsmtcStatus::Playing, 0, now, 0);
    other_app.app_id = "Spotify.exe".into();
    let current = now_playing_from_fields(&playing, now).unwrap();
    assert_eq!(pick_session(&[other_app.clone(), paused.clone(), playing.clone()], &current), Some(2));
    assert_eq!(pick_session(&[paused.clone()], &current), Some(0), "same app, no better match");
    assert_eq!(pick_session(&[other_app], &current), None);
}

/// Windows tells that a song stopped, or goes on, and only then (or never) where it was.
#[test]
fn a_change_told_before_its_place_leaves_the_song_where_it_was() {
    let read = |playing, position_ms, position_at_ms| NowPlaying { position_ms, position_at_ms, ..now_playing_from_fields(&fields(if playing { GsmtcStatus::Playing } else { GsmtcStatus::Paused }, 0, 1_000, 0), 1_000).unwrap() };
    let mut clocks = super::clocks::Clocks::default();
    let mut at = |np: NowPlaying, now_ms: u64| {
        let np = clocks.go_on(vec![np], now_ms).remove(0);
        (np.playing, np.position_now(now_ms), np.position_now(now_ms + 1_000))
    };
    assert_eq!(at(read(true, 20, 1_000), 1_000), (true, 20, 1_020));
    assert_eq!(at(read(false, 20, 1_000), 2_600), (false, 1_620, 1_620), "it stops where it is, not where it last said");
    assert_eq!(at(read(false, 20, 1_000), 9_000), (false, 1_620, 1_620), "and stays there with no other word");
    assert_eq!(at(read(false, 1_606, 2_590), 9_100), (false, 1_606, 1_606), "its own word is the one that counts");
    assert_eq!(at(read(true, 1_606, 2_590), 62_590), (true, 1_606, 2_606), "a minute stopped is no minute played");
    assert_eq!(at(read(true, 1_606, 2_590), 63_590), (true, 2_606, 3_606));
    assert_eq!(at(read(true, 90_000, 64_000), 64_100), (true, 90_100, 91_100), "a seek");
    assert_eq!(at(read(true, 0, 65_000), 65_000), (true, 0, 1_000));
}

#[test]
fn each_session_of_an_app_has_its_own_clock() {
    let read = |playing, position_ms| NowPlaying { position_ms, position_at_ms: 1_000, ..now_playing_from_fields(&fields(if playing { GsmtcStatus::Playing } else { GsmtcStatus::Paused }, 0, 1_000, 0), 1_000).unwrap() };
    let mut clocks = super::clocks::Clocks::default();
    clocks.go_on(vec![read(true, 0), read(true, 50_000)], 1_000);
    let now = clocks.go_on(vec![read(false, 0), read(true, 50_000)], 3_000);
    assert_eq!(now.iter().map(|np| np.position_now(3_000)).collect::<Vec<_>>(), [2_000, 52_000]);
    // One of them went: which is left is not known by its place, and its own word is what there is.
    assert_eq!(clocks.go_on(vec![read(true, 50_000)], 4_000)[0].position_now(4_000), 53_000);
}

/// Sessions for `read_sessions` and `poll`: an app id (or none) and a read (or no answer).
mod presence {
    use super::super::{poll, read_sessions, Held, SessionRead, RENEW_MS};
    use crate::presence::Presence;
    use crate::{Latest, EMPTY_GRACE_MS, QUIET_LIMIT_MS};
    use linea_core::playback::NowPlaying;

    #[derive(Clone)]
    struct Fake {
        id: Option<&'static str>,
        read: Result<Option<NowPlaying>, &'static str>,
    }

    impl SessionRead for Fake {
        type Error = &'static str;
        fn app_id(&self) -> Result<String, &'static str> {
            self.id.map(str::to_string).ok_or("no app id")
        }
        fn read(&self) -> Result<Option<NowPlaying>, &'static str> {
            self.read.clone()
        }
    }

    /// A track of app id `id`: its source is the app id, as `now_playing_from_fields` makes it.
    fn track(id: &str, title: &str, playing: bool) -> NowPlaying {
        NowPlaying {
            source: format!("gsmtc:{id}"),
            title: title.into(),
            artist: "Artist".into(),
            album: None,
            duration_ms: Some(200_000),
            position_ms: 1_000,
            position_at_ms: 1_000,
            playing,
            video_id: None,
            rate_permille: None,
        }
    }

    fn answers(id: &'static str, title: &str, playing: bool) -> Fake {
        Fake { id: Some(id), read: Ok(Some(track(id, title, playing))) }
    }

    /// The same, with its clock anchored at `at` (GSMTC's `LastUpdatedTime`).
    fn answers_at(id: &'static str, title: &str, playing: bool, at: u64) -> Fake {
        Fake { id: Some(id), read: Ok(Some(NowPlaying { position_at_ms: at, ..track(id, title, playing) })) }
    }

    fn silent(id: &'static str) -> Fake {
        Fake { id: Some(id), read: Err("RPC_E_DISCONNECTED") }
    }

    fn titles(tracks: &[NowPlaying]) -> Vec<&str> {
        tracks.iter().map(|np| np.title.as_str()).collect()
    }

    /// One poll through the cache: what the reader read, and the track the cache then holds.
    fn tick(presence: &mut Presence, latest: &Latest, sessions: Vec<Fake>, at: u64) -> (Vec<String>, Option<(String, bool)>) {
        let read = read_sessions(&sessions, presence, || at);
        let read_titles = read.iter().map(|np| np.title.clone()).collect();
        latest.update(Ok(read), at);
        (read_titles, latest.current_at(at).map(|np| (np.title, np.playing)))
    }

    fn shows(title: &str, playing: bool) -> Option<(String, bool)> {
        Some((title.to_string(), playing))
    }

    /// Each session is its own player, known by its app id and its place among that app id's
    /// sessions: one that fails is its own last answer (under the limit) and the ones that answered
    /// are read fresh; when all of them fail, each is its last answer. A unique app id is its own
    /// last answer. With a session fewer under the app id, the places name other sessions: nothing
    /// is carried over.
    #[test]
    fn a_session_that_fails_is_its_own_last_answer_and_its_siblings_are_read_fresh() {
        let mut presence = Presence::new("gsmtc session");
        let first = vec![answers("Spotify.exe", "Spotify song", true), answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)];
        assert_eq!(titles(&read_sessions(&first, &mut presence, || 1_000)), ["Spotify song", "Tab A", "Tab B"]);
        let second = vec![silent("Spotify.exe"), silent("chrome"), answers("chrome", "Tab B2", false)];
        assert_eq!(titles(&read_sessions(&second, &mut presence, || 1_250)), ["Spotify song", "Tab A", "Tab B2"], "one tab failed: its last answer, its sibling fresh");
        let third = vec![answers("Spotify.exe", "Spotify song", true), silent("chrome"), silent("chrome")];
        assert_eq!(titles(&read_sessions(&third, &mut presence, || 1_500)), ["Spotify song", "Tab A", "Tab B2"], "every tab failed: each one's last answer");
        let fourth = vec![answers("Spotify.exe", "Spotify song", true), answers("chrome", "Tab B2", false)];
        assert_eq!(titles(&read_sessions(&fourth, &mut presence, || 1_750)), ["Spotify song", "Tab B2"], "all answered: Tab A closed");
        // A session whose app id cannot be read has no name: read when it answers, else left out.
        let fifth = vec![Fake { id: None, read: Ok(Some(track("none", "No id", true))) }, Fake { id: None, read: Err("gone") }];
        assert_eq!(titles(&read_sessions(&fifth, &mut presence, || 2_000)), ["No id"]);
    }

    /// Through the cache: Chrome's tab A plays and owns the clock, tab B is paused, both under
    /// `gsmtc:chrome`. A's read fails for a tick: the cache keeps A, the same track (the same epoch),
    /// instead of switching to B and back.
    #[test]
    fn a_failed_tab_does_not_hand_the_clock_to_its_paused_sibling() {
        let mut presence = Presence::new("gsmtc session");
        let latest = Latest::with_own(crate::own::OwnIdentity::nobody());
        let tick = |presence: &mut Presence, sessions: Vec<Fake>, at: u64| {
            latest.update(Ok(read_sessions(&sessions, presence, || at)), at);
            latest.current_at(at).map(|np| (np.title, np.playing, np.position_at_ms))
        };
        let a = Some(("Tab A".to_string(), true, 1_000));
        assert_eq!(tick(&mut presence, vec![answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)], 1_000), a);
        assert_eq!(tick(&mut presence, vec![silent("chrome"), answers("chrome", "Tab B", false)], 1_250), a, "A's read failed");
        assert_eq!(tick(&mut presence, vec![silent("chrome"), answers("chrome", "Tab B", false)], 1_500), a, "and again");
        assert_eq!(tick(&mut presence, vec![answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)], 1_750), a, "A answers again");
    }

    /// A paused tab keeps failing: its sibling that starts playing, and then changes track, is seen
    /// at once, before the limit and after it, and the failing tab stays (listed) as its last answer.
    #[test]
    fn a_tab_that_keeps_failing_does_not_hide_its_sibling() {
        let mut presence = Presence::new("gsmtc session");
        let latest = Latest::with_own(crate::own::OwnIdentity::nobody());
        tick(&mut presence, &latest, vec![answers("chrome", "Tab A", false), answers("chrome", "Tab B", false)], 1_000);
        let (read, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Tab B", true)], 1_250);
        assert_eq!((read, current), (vec!["Tab A".to_string(), "Tab B".to_string()], shows("Tab B", true)), "B starts playing");
        let (_, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Next", true)], 1_500);
        assert_eq!(current, shows("Next", true), "B changes track");
        let past = 1_250 + QUIET_LIMIT_MS + 250;
        let (read, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Later", true)], past);
        assert_eq!((read, current), (vec!["Tab A".to_string(), "Later".to_string()], shows("Later", true)), "past the limit: the same");
    }

    /// The playing tab keeps failing and its sibling starts playing: the sibling, with the fresher
    /// clock, is seen at once (`choose`). Past the limit the failing tab reads as paused.
    #[test]
    fn a_playing_tab_that_keeps_failing_does_not_hide_a_sibling_that_starts_playing() {
        let mut presence = Presence::new("gsmtc session");
        let latest = Latest::with_own(crate::own::OwnIdentity::nobody());
        let (_, current) = tick(&mut presence, &latest, vec![answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)], 1_000);
        assert_eq!(current, shows("Tab A", true));
        let (_, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Tab B", false)], 1_250);
        assert_eq!(current, shows("Tab A", true), "A's read failed: still A");
        let (_, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers_at("chrome", "Tab B", true, 1_500)], 1_500);
        assert_eq!(current, shows("Tab B", true), "B starts playing");
        let past = 1_250 + QUIET_LIMIT_MS + 250;
        let read = read_sessions(&[silent("chrome"), answers_at("chrome", "Tab B", true, 1_500)], &mut presence, || past);
        assert_eq!(read.iter().map(|np| (np.title.as_str(), np.playing)).collect::<Vec<_>>(), [("Tab A", false), ("Tab B", true)], "past the limit: A paused");
    }

    /// A tab that fails from the first poll has no last answer: it is left out, and the healthy
    /// tab under the same app id is read.
    #[test]
    fn a_tab_that_fails_from_the_first_poll_hides_no_sibling() {
        let mut presence = Presence::new("gsmtc session");
        let latest = Latest::with_own(crate::own::OwnIdentity::nobody());
        for at in [1_000, 1_250, 1_250 + QUIET_LIMIT_MS + 250] {
            let (read, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Tab B", true)], at);
            assert_eq!((read, current), (vec!["Tab B".to_string()], shows("Tab B", true)), "at {at}");
        }
    }

    /// A tab closed while its sibling fails is gone (it is no longer listed): with a session fewer
    /// under the app id, no last answer is carried over, so the closed tab's track is a blank the
    /// cache gives up after its grace. A tab opened during a failure is read at once.
    #[test]
    fn a_tab_closed_or_opened_while_its_sibling_fails_is_seen() {
        let mut presence = Presence::new("gsmtc session");
        let latest = Latest::with_own(crate::own::OwnIdentity::nobody());
        tick(&mut presence, &latest, vec![answers("chrome", "Tab A", false), answers("chrome", "Tab B", true)], 1_000);
        let (_, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Tab B", true)], 1_250);
        assert_eq!(current, shows("Tab B", true));
        let (read, _) = tick(&mut presence, &latest, vec![silent("chrome")], 1_500);
        assert_eq!(read, Vec::<String>::new(), "B closed: not read as its last answer");
        let (_, current) = tick(&mut presence, &latest, vec![silent("chrome")], 1_500 + EMPTY_GRACE_MS + 1);
        assert_eq!(current, None, "and gone after the cache's grace");
        let (read, current) = tick(&mut presence, &latest, vec![silent("chrome"), answers("chrome", "Tab C", true)], 3_000);
        assert_eq!((read, current), (vec!["Tab C".to_string()], shows("Tab C", true)), "a new tab during the failure");
    }

    /// The poll: a listing with no answer, and then a manager that does not come, both read the
    /// last listing's sessions as their last answers (the next poll asks for a fresh manager);
    /// before any listing, a manager that does not come is an error (nothing to hold).
    #[test]
    fn a_listing_or_a_manager_with_no_answer_after_a_listing_keeps_the_last_list() {
        let mut presence = Presence::new("gsmtc session");
        let mut cached: Option<Held<()>> = None;
        let listing = |list: Result<Vec<Fake>, &'static str>| move |_: &()| list;
        let read = poll(&mut cached, || Ok::<_, &str>(()), listing(Ok(vec![answers("Spotify.exe", "Song", true)])), &mut presence, || 1_000);
        assert_eq!(titles(&read.unwrap()), ["Song"]);
        let read = poll(&mut cached, || Ok::<_, &str>(()), listing(Err("RPC_E_DISCONNECTED")), &mut presence, || 1_250);
        assert_eq!(titles(&read.unwrap()), ["Song"], "the listing with no answer");
        assert!(cached.is_none(), "a fresh manager next time");
        let read = poll(&mut cached, || Err::<(), _>("no manager"), listing(Ok(Vec::new())), &mut presence, || 1_500);
        assert_eq!(titles(&read.unwrap()), ["Song"], "the manager that does not come, after a listing");
        let read = poll(&mut None::<Held<()>>, || Err::<(), _>("no manager"), listing(Ok(Vec::new())), &mut Presence::new("gsmtc session"), || 1_500);
        assert_eq!(read.unwrap_err(), "no manager", "before any listing: an error");
    }

    /// A manager may miss a change for good: another is asked for every [`RENEW_MS`], and the one held stays until it comes.
    #[test]
    fn a_manager_that_missed_a_change_is_not_kept() {
        let mut presence = Presence::new("gsmtc session");
        let mut cached: Option<Held<bool>> = None;
        let mut playing = |manager: Result<bool, &'static str>, at: u64| {
            let read = poll(&mut cached, || manager, |playing: &bool| Ok(vec![answers("chrome", "Song", *playing)]), &mut presence, || at);
            read.unwrap()[0].playing
        };
        assert!(!playing(Ok(false), 1_000), "the first one never hears that it plays");
        assert!(!playing(Ok(true), 1_000 + RENEW_MS - 1), "held until then");
        assert!(!playing(Err("RPC_S_SERVER_UNAVAILABLE"), 1_000 + RENEW_MS), "no other one came: the one held still answers");
        assert!(playing(Ok(true), 1_250 + RENEW_MS), "asked again at the next poll");
        assert!(playing(Ok(false), 1_250 + 2 * RENEW_MS - 1), "and held from then on");
        assert!(!playing(Ok(false), 1_250 + 2 * RENEW_MS));
        assert!(playing(Ok(true), 500), "a clock put back renews it too");
    }

    /// A session that ends between two managers is over at the next poll, and the next manager does not bring it back. One the
    /// held manager never hears the end of lasts until the next manager, and no more.
    #[test]
    fn a_session_that_ended_between_two_managers_is_never_back() {
        let ended_at = 1_600;
        for (hears, over_at) in [(true, 1_750), (false, 1_000 + RENEW_MS)] {
            let mut presence = Presence::new("gsmtc session");
            // What a manager lists: the truth, or what it was when it came.
            let mut held: Option<Held<bool>> = None;
            let mut at = 1_000;
            while at < 1_000 + 4 * RENEW_MS {
                let there = at < ended_at;
                let listing = |came: &bool| Ok::<_, &str>(if (hears && there) || (!hears && *came) { vec![answers("chrome", "Song", true)] } else { vec![] });
                let read = poll(&mut held, || Ok(there), listing, &mut presence, || at).unwrap();
                assert_eq!(read.is_empty(), at >= over_at, "hears: {hears}, at {at}");
                at += 250;
            }
        }
    }
}

#[test]
fn a_missed_event_is_looked_for_only_while_somebody_sees_the_window() {
    let look = Look { plays: false, unsure: false, seen: true };
    for plays in [false, true] {
        let every = pace(Look { plays, ..look }).unwrap().as_millis() as u64;
        assert!((RENEW_MS..RENEW_MS + 100).contains(&every), "the manager held is old by then: {every}");
        assert_eq!(pace(Look { plays, seen: false, ..look }), None);
        assert_eq!(pace(Look { plays, seen: false, unsure: true }), Some(RETRY));
    }
}
