//! The queue goes on with similar songs: the radio the player asks for (`YouTubePlayer::take_radio_request`) is asked of
//! the page, and each request is answered, with an `Err` when nothing came.
use linea_core::player::QueueItem;
use linea_core::youtube::{radio, SearchResult};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::Engine;
use crate::app_state::AppContext;

/// The player is asked whether it wants one, and what it wants is on its way. At every tick of the page's: with none, no
/// queue goes on.
pub fn keep(app: &AppHandle, engine: &Engine) {
    let Some(request) = app.state::<AppContext>().player.take_radio_request() else { return };
    let (app, engine) = (app.clone(), engine.clone());
    tauri::async_runtime::spawn(async move {
        let songs = songs(&engine, &request.seed).await;
        match &songs {
            Ok(songs) => tracing::info!(songs = songs.len(), "a radio came"),
            Err(()) => tracing::warn!("no radio came"),
        }
        app.state::<AppContext>().player.radio(request.id, songs);
    });
}

async fn songs(engine: &Engine, seed: &str) -> Result<Vec<QueueItem>, ()> {
    let answer = engine.answer(&format!("radio({})", Value::from(seed))).await.ok_or(())?;
    let songs = radio::songs(&answer, Some(seed)).map_err(|_| ())?;
    Ok(songs.into_iter().map(SearchResult::into_item).collect())
}
