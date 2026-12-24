//! The queue goes on with similar songs: the radio the player asks for (`YouTubePlayer::take_radio_request`) is asked of
//! the page, one at a time, and each request is answered, with an `Err` when nothing came.
use std::time::Duration;

use linea_core::player::QueueItem;
use linea_core::youtube::{radio, SearchResult};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::Engine;
use crate::app_state::AppContext;

/// How often the player is asked whether it wants one.
const LOOK: Duration = Duration::from_millis(250);

pub async fn keep(app: AppHandle, engine: Engine) {
    loop {
        tokio::time::sleep(LOOK).await;
        let Some(context) = app.try_state::<AppContext>() else { continue }; // the app is starting
        // Before the page is ready nothing can answer, and a request that is taken counts as asked.
        if !context.player.state().frame_ready {
            continue;
        }
        let Some(request) = context.player.take_radio_request() else { continue };
        let songs = songs(&engine, &request.seed).await;
        match &songs {
            Ok(songs) => tracing::info!(songs = songs.len(), "a radio came"),
            Err(()) => tracing::warn!("no radio came"),
        }
        context.player.radio(request.id, songs);
    }
}

async fn songs(engine: &Engine, seed: &str) -> Result<Vec<QueueItem>, ()> {
    let answer = engine.answer(&format!("radio({})", Value::from(seed))).await.ok_or(())?;
    let songs = radio::songs(&answer, Some(seed)).map_err(|_| ())?;
    Ok(songs.into_iter().map(SearchResult::into_item).collect())
}
