// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/linux_mpris.rs (mod tests), adaptado a NowPlaying
use super::*;

fn spotify_props() -> MprisPlayerProps {
    MprisPlayerProps {
        playback_status: "Playing".to_string(),
        position_us: Some(31_323_000),
        track_id: Some("/com/spotify/track/4uLU6hMCjMI75M1A2tKUQC".to_string()),
        title: Some("SHE DID IT AGAIN".to_string()),
        artists: vec!["Tyla".to_string()],
        album: Some("TYLA".to_string()),
        length_us: Some(180_000_000),
        can_control: true,
        can_seek: true,
        volume: Some(0.5),
    }
}

#[test]
fn mpris_volume_is_of_the_players_that_take_one() {
    let at = |source: &str, volume: Option<f64>| volume_of(source, &MprisPlayerProps { volume, ..spotify_props() });
    assert_eq!([0.0, 0.004, 0.255, 1.0, 1.4, -1.0].map(|volume| at("mpris:vlc", Some(volume))), [0, 0, 26, 100, 100, 0].map(Some));
    assert_eq!([at("mpris:vlc", None), at("mpris:vlc", Some(f64::NAN)), at("gsmtc:vlc.exe", Some(0.5))], [None; 3]);
    for source in ["spotify", "chromium.instance1234", "Chromium.instance1", "brave.instance7", "firefox.instance_1_42", "plasma-browser-integration", "org.webkit.app-0a1b.Sandboxed.WebProcess"] {
        assert_eq!(at(&format!("mpris:{source}"), Some(0.5)), None, "{source}");
    }
    let fixed = MprisPlayerProps { can_control: false, ..spotify_props() };
    assert_eq!(volume_of("mpris:vlc", &fixed), None);
}

#[test]
fn a_volume_just_asked_for_is_not_undone_by_a_read_that_began_before_it() {
    let volumes = Volumes::default();
    let at = |volume| MprisPlayerProps { volume: Some(volume), ..spotify_props() };
    assert!(!volumes.turn("mpris:vlc", 90, |_| panic!("one nobody read takes none")));
    volumes.read("mpris:vlc", &at(0.4), volumes.asked());
    let before = volumes.asked();
    // One that began with the change on its way is as old, and comes before or after it is done.
    let mut during = 0;
    let done = volumes.turn("mpris:vlc", 90, |percent| {
        during = volumes.asked();
        volumes.read("mpris:vlc", &at(0.4), before);
        percent == 90
    });
    assert_eq!((done, volumes.of("mpris:vlc")), (true, Some(90)));
    for began in [before, during] {
        volumes.read("mpris:vlc", &at(0.4), began);
        assert_eq!(volumes.of("mpris:vlc"), Some(90));
    }
    volumes.read("mpris:vlc", &at(0.6), volumes.asked());
    assert_eq!(volumes.of("mpris:vlc"), Some(60), "the next one is the player's word");
    // Never past full, and one that refuses stays as it was.
    assert!(volumes.turn("mpris:vlc", 200, |percent| percent == 100) && volumes.of("mpris:vlc") == Some(100));
    assert!(!volumes.turn("mpris:vlc", 10, |_| false) && volumes.of("mpris:vlc") == Some(100));
}

#[test]
fn mpris_props_become_the_track_and_its_clock() {
    let np = now_playing_from_props("org.mpris.MediaPlayer2.spotify", &spotify_props(), 5_000).unwrap();
    assert_eq!(np.source, "mpris:spotify");
    assert_eq!((np.title.as_str(), np.artist.as_str(), np.album.as_deref()), ("SHE DID IT AGAIN", "Tyla", Some("TYLA")));
    assert_eq!(np.duration_ms, Some(180_000));
    assert_eq!(np.position_ms, 31_323);
    assert!(np.playing);
}

#[test]
fn mpris_position_is_stamped_at_the_read() {
    let np = now_playing_from_props("org.mpris.MediaPlayer2.spotify", &spotify_props(), 5_000).unwrap();
    assert_eq!(np.position_at_ms, 5_000);
    assert_eq!(np.position_now(6_000), 32_323);
}

#[test]
fn mpris_missing_position_is_zero() {
    let props = MprisPlayerProps { position_us: None, ..spotify_props() };
    assert_eq!(now_playing_from_props("org.mpris.MediaPlayer2.spotify", &props, 0).unwrap().position_ms, 0);
}

#[test]
fn mpris_negative_or_zero_length_has_no_duration() {
    let props = MprisPlayerProps { length_us: Some(0), ..spotify_props() };
    assert_eq!(now_playing_from_props("org.mpris.MediaPlayer2.spotify", &props, 0).unwrap().duration_ms, None);
}

#[test]
fn mpris_without_title_and_artist_is_none() {
    let props = MprisPlayerProps { playback_status: "Stopped".to_string(), ..Default::default() };
    assert!(now_playing_from_props("org.mpris.MediaPlayer2.vlc", &props, 0).is_none());
}

#[test]
fn mpris_paused_and_stopped_are_not_playing() {
    for status in ["Paused", "Stopped", ""] {
        let props = MprisPlayerProps { playback_status: status.to_string(), ..spotify_props() };
        assert!(!now_playing_from_props("org.mpris.MediaPlayer2.spotify", &props, 0).unwrap().playing, "{status}");
    }
}

#[test]
fn mpris_artists_are_joined() {
    let props = MprisPlayerProps { artists: vec!["Artist One".into(), " ".into(), "Artist Two".into()], ..spotify_props() };
    assert_eq!(now_playing_from_props("org.mpris.MediaPlayer2.x", &props, 0).unwrap().artist, "Artist One, Artist Two");
}

#[test]
fn player_label_is_the_tail_of_the_bus_name() {
    assert_eq!(player_label_for("org.mpris.MediaPlayer2.spotify"), "spotify");
    assert_eq!(player_label_for("org.mpris.MediaPlayer2.chromium.instance123"), "chromium.instance123");
    assert_eq!(bus_name_for_source("mpris:chromium.instance123").as_deref(), Some("org.mpris.MediaPlayer2.chromium.instance123"));
    assert_eq!(bus_name_for_source("gsmtc:Spotify.exe"), None);
}
