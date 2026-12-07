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
