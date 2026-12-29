//! The other recording of the queue's songs that came with none: a radio is asked for with no account, and so is the search,
//! and YouTube Music gives a song with its clip to accounts alone. The player says which it lacks
//! (`YouTubePlayer::take_pairs_request`), and the page asks for them with its session: they are described, never played.
//! What YouTube Music says of a song with its other recording stands. Only of one it said it has none of does the player
//! ask for a search (`YouTubePlayer::take_pair_search`), which goes with no account and never through the page.
use std::time::Duration;

use linea_core::player::QueueItem;
use linea_core::youtube::{radio, SearchResult};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::Engine;
use crate::app_state::AppContext;

/// The page's first asks with an account may be left with no answer (measured): each is waited for this long, this many times.
pub(super) const ONE_ANSWER: Duration = Duration::from_secs(3);
pub(super) const ASKS: u32 = 5;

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

/// At every tick [`keep`] is called at.
pub fn search(app: &AppHandle) {
    let context = app.state::<AppContext>();
    let Some(search) = context.player.take_pair_search() else { return };
    let (app, music) = (app.clone(), context.youtube_music.clone());
    tauri::async_runtime::spawn(async move {
        let found = music.other_recording(&search.video_id, &search.title, &search.artist).await;
        match &found {
            Ok(pair) => tracing::info!(video_id = %search.video_id, pair = ?pair.as_ref().map(|pair| &pair.video_id), "a song with no other recording was searched for"),
            Err(error) => tracing::warn!(video_id = %search.video_id, code = error.code(), "the search for a song's other recording did not answer"),
        }
        app.state::<AppContext>().player.pair_found(search.id, found.map_err(|_| ()));
    });
}

async fn songs(engine: &Engine, video_ids: &[String]) -> Result<Vec<QueueItem>, ()> {
    let call = format!("pairs({})", Value::from(video_ids));
    let _turn = engine.describes.lock().await;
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
