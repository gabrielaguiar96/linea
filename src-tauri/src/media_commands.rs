//! Commands the UI calls: the transport of the player that owns the clock, and the cover bytes.
use linea_core::playback::{NowPlayingSource, PlaybackAction};

use crate::app_state::{now_ms, AppContext};

/// An action name from the UI or the control CLI, as a transport action.
pub fn parse_action(action: &str, position_ms: Option<u64>) -> Option<PlaybackAction> {
    Some(match action {
        "play" => PlaybackAction::Play,
        "pause" => PlaybackAction::Pause,
        "next" => PlaybackAction::Next,
        "previous" => PlaybackAction::Previous,
        "seek" => PlaybackAction::Seek(position_ms?),
        _ => return None,
    })
}

/// Send `action` to the player that owns the clock. `false` when it was not applied.
#[tauri::command]
pub fn control_media(context: tauri::State<'_, AppContext>, action: String, position_ms: Option<u64>) -> bool {
    parse_action(&action, position_ms).is_some_and(|action| context.router.act(action, now_ms()))
}

/// The album cover at `url` as a `data:` URL (`None` when it cannot be had). Only iTunes covers
/// (and, in a control build, the local iTunes of the e2e: `crate::app_state::local_itunes`).
#[tauri::command]
pub async fn artwork_data_url(url: String) -> Option<String> {
    let dir = linea_core::artwork::default_artwork_dir();
    #[cfg(feature = "control")]
    let fetched = linea_core::artwork::artwork_data_url_also(&url, &dir, crate::app_state::local_itunes()).await;
    #[cfg(not(feature = "control"))]
    let fetched = linea_core::artwork::artwork_data_url(&url, &dir).await;
    fetched.map_err(|error| tracing::warn!(%error, "cover not fetched")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::playback::PlaybackAction;

    #[test]
    fn parse_action_maps_every_action() {
        assert_eq!(parse_action("play", None), Some(PlaybackAction::Play));
        assert_eq!(parse_action("pause", None), Some(PlaybackAction::Pause));
        assert_eq!(parse_action("next", None), Some(PlaybackAction::Next));
        assert_eq!(parse_action("previous", None), Some(PlaybackAction::Previous));
        assert_eq!(parse_action("seek", Some(5_000)), Some(PlaybackAction::Seek(5_000)));
        assert_eq!(parse_action("seek", None), None, "a seek needs a position");
        assert_eq!(parse_action("dance", None), None);
    }
}
