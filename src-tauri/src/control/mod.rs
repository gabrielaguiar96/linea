//! Control CLI endpoint (spec 7.4). Compiled only with the `control` feature.
pub mod local_audio;
pub mod server;

#[cfg(test)]
mod tests {
    use super::server::{action_response, route, ControlRequest, RouteError};
    use linea_core::playback::PlaybackAction;

    #[test]
    fn routes_state_and_dom() {
        assert_eq!(route("GET", "/__linea_control/state", ""), Ok(ControlRequest::State));
        assert_eq!(route("GET", "/__linea_control/dom", ""), Ok(ControlRequest::Dom));
    }

    #[test]
    fn routes_fake_source_set_and_clear() {
        let body = r#"{"title":"the cure","artist":"Olivia Rodrigo","durationMs":214000,"positionMs":60000,"playing":true}"#;
        let Ok(ControlRequest::SetFake(Some(track))) = route("POST", "/__linea_control/fake-source", body) else {
            panic!("expected a fake track");
        };
        assert_eq!((track.title.as_str(), track.duration_ms, track.position_ms, track.playing), ("the cure", 214_000, 60_000, true));
        assert_eq!(route("POST", "/__linea_control/fake-source", "null"), Ok(ControlRequest::SetFake(None)));
    }

    /// `fake --audio PATH`: the sync's audio comes with the track; without it there is none.
    #[test]
    fn routes_the_fake_tracks_audio() {
        let with = r#"{"title":"t","artist":"a","durationMs":44000,"positionMs":0,"playing":false,"audio":"/fixtures/sync-fixture.m4a"}"#;
        let Ok(ControlRequest::SetFake(Some(track))) = route("POST", "/__linea_control/fake-source", with) else {
            panic!("expected a fake track");
        };
        assert_eq!(track.audio, Some(std::path::PathBuf::from("/fixtures/sync-fixture.m4a")));
        let without = r#"{"title":"t","artist":"a","durationMs":44000,"positionMs":0,"playing":false}"#;
        let Ok(ControlRequest::SetFake(Some(track))) = route("POST", "/__linea_control/fake-source", without) else {
            panic!("expected a fake track");
        };
        assert_eq!(track.audio, None);
    }

    /// The slot follows the fake track: its audio, or nothing (no `--audio`, or `fake --clear`), so
    /// a later track never gets an earlier track's audio.
    #[test]
    fn the_sync_audio_follows_the_fake_track() {
        use super::local_audio::GivenAudio;
        use super::server::{sync_audio_of, FakeTrack};
        let track = |audio: Option<&str>| FakeTrack {
            title: "t".into(),
            artist: "a".into(),
            album: None,
            duration_ms: 44_000,
            position_ms: 0,
            playing: false,
            audio: audio.map(std::path::PathBuf::from),
        };
        let fake_audio = GivenAudio { file: std::path::PathBuf::from("/f.m4a"), video_id: None };
        assert_eq!(sync_audio_of(Some(&track(Some("/f.m4a")))), Some(fake_audio), "`fake --audio` names no video");
        assert_eq!(sync_audio_of(Some(&track(None))), None);
        assert_eq!(sync_audio_of(None), None);
    }

    #[test]
    fn routes_actions() {
        assert_eq!(route("POST", "/__linea_control/action", r#"{"action":"pause"}"#), Ok(ControlRequest::Action(PlaybackAction::Pause)));
        assert_eq!(
            route("POST", "/__linea_control/action", r#"{"action":"seek","positionMs":5000}"#),
            Ok(ControlRequest::Action(PlaybackAction::Seek(5_000)))
        );
    }

    #[test]
    fn action_not_applied_is_a_conflict() {
        assert_eq!(action_response(true), (204, String::new()));
        assert_eq!(action_response(false), (409, r#"{"error":"not applied"}"#.to_string()));
    }

    #[test]
    fn routes_skips() {
        assert_eq!(route("POST", "/__linea_control/action", r#"{"action":"next"}"#), Ok(ControlRequest::Action(PlaybackAction::Next)));
        assert_eq!(route("POST", "/__linea_control/action", r#"{"action":"previous"}"#), Ok(ControlRequest::Action(PlaybackAction::Previous)));
    }

    #[test]
    fn routes_window_and_click() {
        assert_eq!(route("GET", "/__linea_control/window", ""), Ok(ControlRequest::WindowGet));
        assert_eq!(
            route("POST", "/__linea_control/window", r#"{"width":420,"height":640}"#),
            Ok(ControlRequest::WindowSet { width: 420, height: 640 })
        );
        assert_eq!(
            route("POST", "/__linea_control/click", r#"{"selector":"[data-action=playPause]"}"#),
            Ok(ControlRequest::Click("[data-action=playPause]".into()))
        );
        assert!(matches!(route("POST", "/__linea_control/window", r#"{"width":420}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/click", "{}"), Err(RouteError::BadRequest(_))));
        assert_eq!(
            route("POST", "/__linea_control/eval", r#"{"expression":"window.innerWidth"}"#),
            Ok(ControlRequest::Eval("window.innerWidth".into()))
        );
    }

    #[test]
    fn click_script_quotes_the_selector() {
        let script = super::server::click_expression(r#"a[title="x'y"]"#);
        assert!(script.contains(r#"document.querySelector("a[title=\"x'y\"]")"#), "{script}");
    }

    #[test]
    fn unknown_route_is_not_found() {
        assert_eq!(route("GET", "/__linea_control/nope", ""), Err(RouteError::NotFound));
        assert_eq!(route("DELETE", "/__linea_control/state", ""), Err(RouteError::NotFound));
    }

    #[test]
    fn invalid_body_is_bad_request() {
        assert!(matches!(route("POST", "/__linea_control/action", r#"{"action":"dance"}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/action", r#"{"action":"seek"}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/fake-source", "{not json"), Err(RouteError::BadRequest(_))));
    }
}
