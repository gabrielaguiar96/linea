//! The other recording of the queue's songs that came with none: a radio is asked for with no account, and so is the search,
//! and YouTube Music gives a song with its clip to accounts alone. The player says which it lacks
//! (`YouTubePlayer::take_pairs_request`), and the page asks for them with its session: they are described, never played.
use std::time::Duration;

use linea_core::player::QueueItem;
use linea_core::youtube::{radio, SearchResult};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::Engine;
use crate::app_state::AppContext;

/// The page's first asks with an account may be left with no answer (measured): each is waited for this long, this many times.
const ONE_ANSWER: Duration = Duration::from_secs(3);
const ASKS: u32 = 5;

/// At every tick of a page with an account; without one nothing is asked.
pub fn keep(app: &AppHandle, engine: &Engine) {
    let Some(request) = app.state::<AppContext>().player.take_pairs_request() else { return };
    let (app, engine) = (app.clone(), engine.clone());
    tauri::async_runtime::spawn(async move {
        let songs = songs(&engine, &request.video_ids).await;
        let asked = request.video_ids.len();
        match &songs {
            Ok(songs) => tracing::info!(asked, paired = songs.iter().filter(|song| song.pair.is_some()).count(), "the songs' other recordings came"),
            Err(()) => tracing::warn!(asked, "the songs' other recordings did not come"),
        }
        app.state::<AppContext>().player.pairs(request.id, songs);
    });
}

async fn songs(engine: &Engine, video_ids: &[String]) -> Result<Vec<QueueItem>, ()> {
    let call = format!("pairs({})", Value::from(video_ids));
    for _ in 0..ASKS {
        let Some(one) = engine.answered(&call, ONE_ANSWER).await else { continue };
        // The session is over: an answer to nobody has no pair, and says nothing of whether there is one.
        if one["signedIn"] != true {
            return Err(());
        }
        let songs = radio::described_songs(&one["answer"]).map_err(|_| ())?;
        return Ok(songs.into_iter().map(SearchResult::into_item).collect());
    }
    Err(())
}
