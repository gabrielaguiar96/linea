//! Control CLI endpoint (spec 7.4). Compiled only with the `control` feature.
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
