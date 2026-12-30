//! Control CLI endpoint (spec 7.4). Compiled only with the `control` feature.
#[cfg(target_os = "macos")]
pub mod background;
pub mod hold;
pub mod local_audio;
pub mod log;
pub mod seen;
pub mod server;

#[cfg(test)]
mod tests {
    use super::server::{action_response, leaves, route, ControlRequest, Leaving, RouteError};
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
            volume: None,
            asks: None,
        };
        let fake_audio = GivenAudio::local(std::path::PathBuf::from("/f.m4a"));
        assert_eq!(sync_audio_of(Some(&track(Some("/f.m4a")))), Some(fake_audio), "`fake --audio` names no video");
        assert_eq!(sync_audio_of(Some(&track(None))), None);
        assert_eq!(sync_audio_of(None), None);
    }

    #[test]
    fn routes_the_volume() {
        assert_eq!(route("POST", "/__linea_control/volume", r#"{"percent":40}"#), Ok(ControlRequest::Volume(40)));
        assert!(route("POST", "/__linea_control/volume", r#"{"percent":-1}"#).is_err());
        assert!(route("POST", "/__linea_control/volume", "{}").is_err());
    }

    #[test]
    fn routes_what_goes_under_the_lyrics() {
        let change = |romanize| Ok(ControlRequest::Aux(crate::aux_settings::AuxChange { romanize }));
        assert_eq!(route("POST", "/__linea_control/aux", r#"{"romanize":false}"#), change(Some(false)));
        assert_eq!(route("POST", "/__linea_control/aux", "{}"), change(None));
        assert!(route("POST", "/__linea_control/aux", r#"{"romanize":"no"}"#).is_err());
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
    fn routes_the_hold_on_a_resize() {
        use super::hold::At;
        assert_eq!(route("GET", "/__linea_control/hold", ""), Ok(ControlRequest::HoldGet));
        assert_eq!(route("POST", "/__linea_control/hold", r#""before""#), Ok(ControlRequest::HoldSet(Some(At::Before))));
        assert_eq!(route("POST", "/__linea_control/hold", r#""after""#), Ok(ControlRequest::HoldSet(Some(At::After))));
        assert_eq!(route("POST", "/__linea_control/hold", "null"), Ok(ControlRequest::HoldSet(None)));
        assert!(matches!(route("POST", "/__linea_control/hold", r#""during""#), Err(RouteError::BadRequest(_))));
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
        // `window --drag`: a resize with the button held; a drag with no size is refused, never a plain resize.
        assert_eq!(
            route("POST", "/__linea_control/window", r#"{"drag":{"width":1100,"height":480}}"#),
            Ok(ControlRequest::WindowDrag { width: 1100, height: 480 })
        );
        assert!(matches!(route("POST", "/__linea_control/window", r#"{"drag":{"width":1100}}"#), Err(RouteError::BadRequest(_))));
        // `window --at`: moves it, and never resizes; a negative corner is a screen at the left of the main one.
        assert_eq!(route("POST", "/__linea_control/window", r#"{"at":{"x":-40,"y":500}}"#), Ok(ControlRequest::WindowMove { x: -40, y: 500 }));
        assert!(matches!(route("POST", "/__linea_control/window", r#"{"at":{"x":1}}"#), Err(RouteError::BadRequest(_))));
        // `window --under`: only asks.
        assert_eq!(route("POST", "/__linea_control/window", r#"{"under":{"x":400,"y":20}}"#), Ok(ControlRequest::WindowUnder { x: 400, y: 20 }));
        // `window --hide` and `--show`: the tray's paths.
        assert_eq!(route("POST", "/__linea_control/window", r#"{"hide":true}"#), Ok(ControlRequest::WindowHide));
        assert_eq!(route("POST", "/__linea_control/window", r#"{"hide":false}"#), Ok(ControlRequest::WindowShow));
        // `window --minimize`: what the person's minimize does; the ticker sees it, as any OS change.
        assert_eq!(route("POST", "/__linea_control/window", r#"{"minimize":true}"#), Ok(ControlRequest::WindowMinimize));
        assert!(matches!(route("POST", "/__linea_control/window", r#"{"minimize":false}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/window", "{}"), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/click", "{}"), Err(RouteError::BadRequest(_))));
        assert_eq!(
            route("POST", "/__linea_control/eval", r#"{"expression":"window.innerWidth"}"#),
            Ok(ControlRequest::Eval("window.innerWidth".into()))
        );
    }

    #[test]
    fn routes_the_player() {
        use linea_core::player::QueueOp;
        assert_eq!(route("POST", "/__linea_control/player/search", r#"{"query":"linea player"}"#), Ok(ControlRequest::PlayerSearch("linea player".into())));
        assert_eq!(route("POST", "/__linea_control/player/queue", r#"{"op":"play","index":2}"#), Ok(ControlRequest::PlayerQueue(QueueOp::Play { index: 2 })));
        assert_eq!(route("POST", "/__linea_control/player/queue", r#"{"op":"move","from":0,"to":1}"#), Ok(ControlRequest::PlayerQueue(QueueOp::Move { from: 0, to: 1 })));
        assert_eq!(route("POST", "/__linea_control/player/queue", r#"{"op":"clear"}"#), Ok(ControlRequest::PlayerQueue(QueueOp::Clear)));
        assert_eq!(route("POST", "/__linea_control/player/mode", r#"{"open":true}"#), Ok(ControlRequest::PlayerMode(true)));
        assert_eq!(route("POST", "/__linea_control/player/mode", r#"{"open":false}"#), Ok(ControlRequest::PlayerMode(false)));
        assert_eq!(route("POST", "/__linea_control/player/key", r#"{"key":"k"}"#), Err(RouteError::NotFound), "the key option is gone");
        assert_eq!(
            route("POST", "/__linea_control/player/audio", r#"{"videoId":"lineasyncfx","file":"/fixtures/sync-fixture.m4a"}"#),
            Ok(ControlRequest::PlayerAudio { video_id: "lineasyncfx".into(), file: std::path::PathBuf::from("/fixtures/sync-fixture.m4a") })
        );
        assert_eq!(
            route("POST", "/__linea_control/captions", r#"{"videoId":"lineaextcc1","lang":"en","file":"/x.json3"}"#),
            Ok(ControlRequest::Captions { video_id: "lineaextcc1".into(), lang: "en".into(), file: std::path::PathBuf::from("/x.json3") })
        );
        assert!(matches!(route("POST", "/__linea_control/captions", r#"{"videoId":"lineaextcc1","file":"/x.json3"}"#), Err(RouteError::BadRequest(_))));
        assert_eq!(route("POST", "/__linea_control/player/crash", ""), Ok(ControlRequest::PlayerCrash));
        assert_eq!(route("POST", "/__linea_control/player/autoplay", r#"{"on":false}"#), Ok(ControlRequest::PlayerAutoplay(false)));
        assert_eq!(
            route("POST", "/__linea_control/player/rate", r#"{"videoId":"lineaplay01","button":"dislike"}"#),
            Ok(ControlRequest::PlayerRate { video_id: "lineaplay01".into(), button: linea_core::player::RatingButton::Dislike })
        );
        assert_eq!(route("POST", "/__linea_control/player/page", r#"{"expression":"1 + 1"}"#), Ok(ControlRequest::PlayerPage("1 + 1".into())));
        for bad in [("search", "{}"), ("page", "{}"), ("queue", r#"{"op":"dance"}"#), ("mode", "{}"), ("rate", r#"{"videoId":"x","button":"love"}"#), ("audio", r#"{"videoId":"x"}"#)] {
            assert!(matches!(route("POST", &format!("/__linea_control/player/{}", bad.0), bad.1), Err(RouteError::BadRequest(_))), "{bad:?}");
        }
    }

    /// `player add` sends a search result, as the page does: only `SearchResult::into_item` (through
    /// `player_add`'s own path) makes it a queue item, and nothing adds a hand-built item.
    #[test]
    fn player_add_takes_a_search_result_and_no_queue_item() {
        use linea_core::youtube::{ResultKind, SearchResult};
        let body = r#"{"result":{"videoId":"lineaplay01","title":"Linea player one","channel":"Linea E2E","durationMs":20000,"thumbnailUrl":null,"kind":"song"},"next":true,"play":false}"#;
        let result = SearchResult {
            video_id: "lineaplay01".into(),
            title: "Linea player one".into(),
            channel: "Linea E2E".into(),
            duration_ms: 20_000,
            thumbnail_url: None,
            kind: ResultKind::Song,
            pair: None,
        };
        assert_eq!(route("POST", "/__linea_control/player/add", body), Ok(ControlRequest::PlayerAdd { result, next: true, play: false }));
        // A queue item (no title, channel nor duration) is not a result.
        let item = r#"{"result":{"videoId":"lineaplay01","from":"innertube","unplayable":null},"next":false,"play":false}"#;
        assert!(matches!(route("POST", "/__linea_control/player/add", item), Err(RouteError::BadRequest(_))));
        // The queue takes no adds at all: adding is `player/add`'s.
        let add = r#"{"op":"add","items":[],"next":false}"#;
        assert!(matches!(route("POST", "/__linea_control/player/queue", add), Err(RouteError::BadRequest(_))));
    }

    /// `player choose` sends a search result as the regular window's search does (`player_choose`).
    #[test]
    fn player_choose_takes_a_search_result() {
        use linea_core::youtube::{ResultKind, SearchResult};
        // The CLI sends no kind: a video.
        let body = r#"{"result":{"videoId":"lineaplay02","title":"Linea player two","channel":"Linea E2E","durationMs":20000,"thumbnailUrl":null}}"#;
        let result = SearchResult {
            video_id: "lineaplay02".into(),
            title: "Linea player two".into(),
            channel: "Linea E2E".into(),
            duration_ms: 20_000,
            thumbnail_url: None,
            kind: ResultKind::Video,
            pair: None,
        };
        assert_eq!(route("POST", "/__linea_control/player/choose", body), Ok(ControlRequest::PlayerChoose(result)));
        assert!(matches!(route("POST", "/__linea_control/player/choose", "{}"), Err(RouteError::BadRequest(_))));
    }

    /// `player/audio` gives the sync the audio of one player video, and only a YouTube video id can
    /// name it.
    #[test]
    fn player_audio_is_given_for_a_video_id_only() {
        use super::server::player_audio;
        let file = std::path::PathBuf::from("/fixtures/sync-fixture.m4a");
        assert_eq!(player_audio("lineasyncfx", file.clone()), super::local_audio::GivenAudio::for_video(file.clone(), "lineasyncfx"));
        assert!(player_audio("lineasyncfx", file.clone()).is_some());
        assert_eq!(player_audio("../../etc", file), None);
    }

    /// `GET state` is the app's state plus what only the control build sees: the links the frame
    /// asked to open (never opened) and how many windows the app has.
    #[test]
    fn the_state_carries_the_control_view() {
        use super::server::{control_state, ControlView};
        let app = serde_json::json!({ "nowPlaying": null, "positionMs": null });
        let view = ControlView { opened_urls: vec!["https://www.youtube.com/watch?v=lineaplay01".into()], windows: 1, pid: 4242 };
        let state = control_state(app, view);
        assert_eq!(state["nowPlaying"], serde_json::Value::Null);
        assert_eq!(state["control"], serde_json::json!({ "openedUrls": ["https://www.youtube.com/watch?v=lineaplay01"], "windows": 1, "pid": 4242 }));
        // The app answering is this process: scripts/run-app.ts checks it is its own child.
        assert_eq!(ControlView::of_process(vec![], 1).pid, std::process::id());
    }

    #[test]
    fn click_script_quotes_the_selector() {
        let script = super::server::click_expression(r#"a[title="x'y"]"#);
        assert!(script.contains(r#"document.querySelector("a[title=\"x'y\"]")"#), "{script}");
    }

    #[test]
    fn a_taken_port_is_an_error_that_names_it() {
        let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let Err(error) = super::server::listen_on(port) else { panic!("listened on a taken port") };
        assert!(error.to_string().starts_with(&format!("the control server cannot listen on 127.0.0.1:{port}: ")), "{error}");
    }

    /// The answer goes first: the route only says how the app leaves, and the server does it after.
    #[test]
    fn quit_responds_before_exiting() {
        for (path, leaving) in [
            ("quit", Leaving::Quit),
            ("update/restart", Leaving::Restart),
            #[cfg(target_os = "macos")]
            ("quit?as=system", Leaving::System),
        ] {
            let asked = route("POST", &format!("/__linea_control/{path}"), "");
            assert_eq!((&asked, leaves(&asked)), (&Ok(ControlRequest::Leave(leaving)), Some(leaving)));
        }
        for (method, path, request) in [("GET", "update", ControlRequest::Update), ("POST", "update/check", ControlRequest::UpdateCheck), ("POST", "update/open", ControlRequest::UpdateOpen)] {
            let asked = route(method, &format!("/__linea_control/{path}"), "");
            assert_eq!((&asked, leaves(&asked)), (&Ok(request), None));
        }
    }

    #[test]
    fn unknown_route_is_not_found() {
        assert_eq!(route("GET", "/__linea_control/nope", ""), Err(RouteError::NotFound));
        assert_eq!(route("DELETE", "/__linea_control/state", ""), Err(RouteError::NotFound));
    }

    /// The CLI's report is the bridge's: the same body, and the same `take_report` with it.
    #[test]
    fn routes_a_report_of_the_extension() {
        let body = r#"{"v":1,"tabId":7,"provider":"youtube","videoId":"lineaext001","sessionTitle":"t","sessionArtist":"a","positionMs":0,"positionAtMs":1,"playing":true,"ad":false,"pageVisible":true,"windowFocused":true,"hideCaptionsPref":true}"#;
        let Ok(ControlRequest::ExtensionReport(report)) = route("POST", "/__linea_control/extension/report", body) else {
            panic!("expected a report");
        };
        assert_eq!((report.tab_id, report.video_id.as_str()), (7, "lineaext001"));
        assert!(matches!(route("POST", "/__linea_control/extension/report", "{}"), Err(RouteError::BadRequest(_))));
    }

    #[test]
    fn invalid_body_is_bad_request() {
        assert!(matches!(route("POST", "/__linea_control/action", r#"{"action":"dance"}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/action", r#"{"action":"seek"}"#), Err(RouteError::BadRequest(_))));
        assert!(matches!(route("POST", "/__linea_control/fake-source", "{not json"), Err(RouteError::BadRequest(_))));
    }
}
