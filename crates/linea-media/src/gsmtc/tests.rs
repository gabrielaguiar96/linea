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

/// Sessions for `read_sessions` and `poll`: an app id (or none) and a read (or no answer).
mod presence {
    use super::super::{poll, read_sessions, SessionRead};
    use crate::presence::Presence;
    use crate::Latest;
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

    fn silent(id: &'static str) -> Fake {
        Fake { id: Some(id), read: Err("RPC_E_DISCONNECTED") }
    }

    fn titles(tracks: &[NowPlaying]) -> Vec<&str> {
        tracks.iter().map(|np| np.title.as_str()).collect()
    }

    /// The sessions under one app id (a browser's tabs) answer together: when one of them fails, the
    /// app id's last full answer stands (under the limit), so a failed tab is never read as its
    /// sibling's track; when all of them fail, the same. A unique app id is its own last answer.
    #[test]
    fn the_sessions_under_one_app_id_are_held_together() {
        let mut presence = Presence::new("gsmtc session");
        let first = vec![answers("Spotify.exe", "Spotify song", true), answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)];
        assert_eq!(titles(&read_sessions(&first, &mut presence, || 1_000)), ["Spotify song", "Tab A", "Tab B"]);
        let second = vec![silent("Spotify.exe"), silent("chrome"), answers("chrome", "Tab B", false)];
        assert_eq!(titles(&read_sessions(&second, &mut presence, || 1_250)), ["Spotify song", "Tab A", "Tab B"], "one tab failed: the app id's last answer");
        let third = vec![answers("Spotify.exe", "Spotify song", true), silent("chrome"), silent("chrome")];
        assert_eq!(titles(&read_sessions(&third, &mut presence, || 1_500)), ["Spotify song", "Tab A", "Tab B"], "every tab failed: the same");
        let fourth = vec![answers("Spotify.exe", "Spotify song", true), answers("chrome", "Tab B", false)];
        assert_eq!(titles(&read_sessions(&fourth, &mut presence, || 1_750)), ["Spotify song", "Tab B"], "all answered: Tab A closed");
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
        let latest = Latest::default();
        let tick = |presence: &mut Presence, sessions: Vec<Fake>, at: u64| {
            latest.update(Ok(read_sessions(&sessions, presence, || at)), at);
            latest.current_at(at).map(|np| (np.title, np.playing, np.position_at_ms))
        };
        let a = Some(("Tab A".to_string(), true, 1_000));
        assert_eq!(tick(&mut presence, vec![answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)], 1_000), a);
        assert_eq!(tick(&mut presence, vec![silent("chrome"), answers("chrome", "Tab B", false)], 1_250), a, "A's read failed");
        assert_eq!(tick(&mut presence, vec![answers("chrome", "Tab A", true), answers("chrome", "Tab B", false)], 1_500), a, "A answers again");
    }

    /// The poll: a listing with no answer, and then a manager that does not come, both read the
    /// last listing's sessions as their last answers (the next poll asks for a fresh manager);
    /// before any listing, a manager that does not come is an error (nothing to hold).
    #[test]
    fn a_listing_or_a_manager_with_no_answer_after_a_listing_keeps_the_last_list() {
        let mut presence = Presence::new("gsmtc session");
        let mut cached: Option<()> = None;
        let listing = |list: Result<Vec<Fake>, &'static str>| move |_: &()| list;
        let read = poll(&mut cached, || Ok::<_, &str>(()), listing(Ok(vec![answers("Spotify.exe", "Song", true)])), &mut presence, || 1_000);
        assert_eq!(titles(&read.unwrap()), ["Song"]);
        let read = poll(&mut cached, || Ok::<_, &str>(()), listing(Err("RPC_E_DISCONNECTED")), &mut presence, || 1_250);
        assert_eq!(titles(&read.unwrap()), ["Song"], "the listing with no answer");
        assert!(cached.is_none(), "a fresh manager next time");
        let read = poll(&mut cached, || Err::<(), _>("no manager"), listing(Ok(Vec::new())), &mut presence, || 1_500);
        assert_eq!(titles(&read.unwrap()), ["Song"], "the manager that does not come, after a listing");
        let read = poll(&mut None::<()>, || Err::<(), _>("no manager"), listing(Ok(Vec::new())), &mut Presence::new("gsmtc session"), || 1_500);
        assert_eq!(read.unwrap_err(), "no manager", "before any listing: an error");
    }
}
