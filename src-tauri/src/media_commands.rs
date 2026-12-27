//! Commands the UI calls: the transport of the player that owns the clock, "Try again" for lyrics
//! that did not load, and the cover bytes.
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

/// The player that owns the clock plays this loud from now on, 0 (mute) to 100. `false` when it takes no volume.
/// On a thread of its own, which a player that hangs may hold; the page waits for one before it asks for the next.
#[tauri::command]
pub async fn set_volume(context: tauri::State<'_, AppContext>, percent: u8) -> Result<bool, String> {
    let router = context.router.clone();
    tauri::async_runtime::spawn_blocking(move || router.set_volume(percent.min(100))).await.map_err(|e| e.to_string())
}

/// The person used the volume of a player whose level nobody knows yet: how loud it is, once they let Linea read it, or
/// `None`. On a thread of its own, for as long as the system's question waits for them.
#[tauri::command]
pub async fn ask_volume(context: tauri::State<'_, AppContext>) -> Result<Option<u8>, String> {
    let router = context.router.clone();
    tauri::async_runtime::spawn_blocking(move || router.ask_volume()).await.map_err(|e| e.to_string())
}

/// "Try again" on lyrics that did not load: the core resolves them once, now (`PlaybackHub::retry_lyrics`).
/// `true` when they are found. Always `Ok`: an async command that takes `State` must answer a `Result`
/// in Tauri 2 (like `player_search`).
#[tauri::command]
pub async fn retry_lyrics(context: tauri::State<'_, AppContext>) -> Result<bool, String> {
    Ok(context.hub.retry_lyrics().await)
}

/// The album cover or the YouTube thumbnail at `url` as a `data:` URL (`None` when it cannot be had).
/// Which hosts they come from is `crate::pictures`'s to say.
#[tauri::command]
pub async fn artwork_data_url(context: tauri::State<'_, AppContext>, url: String) -> Result<Option<String>, String> {
    Ok(context.pictures.get(&url).await)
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
