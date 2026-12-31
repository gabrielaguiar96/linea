//! The YouTube mode's commands, all called by the `main` window's page. None needs a new
//! permission: the page is local and the app declares no ACL manifest of its own.
use linea_core::playback::now_ms;
use linea_core::player::{PlayerState, QueueOp, RatingButton};
use linea_core::youtube::home::HomeItem;
use linea_core::youtube::{SearchResult, Searcher};
use tauri::{AppHandle, Manager, State};

use crate::app_state::AppContext;
use crate::settings::PlayerView;
use crate::ytmusic::home::songs_of;
use crate::ytmusic::{rating, Kept};

/// Opens (`true`) or leaves (`false`) the YouTube mode.
#[tauri::command]
pub fn player_mode(context: State<'_, AppContext>, open: bool) {
    set_mode(&context, open);
}

pub fn set_mode(context: &AppContext, open: bool) {
    if open {
        context.player.show();
    } else {
        context.player.leave();
    }
}

/// The search opened: the song it is about to be asked for finds the page there.
#[tauri::command]
pub fn player_prepare(context: State<'_, AppContext>) {
    if let Some(engine) = &context.engine {
        engine.prepare();
    }
}

/// Searches YouTube Music. The error is the code the UI shows: `network | changed`.
#[tauri::command]
pub async fn player_search(context: State<'_, AppContext>, query: String) -> Result<Vec<SearchResult>, String> {
    search(&context, &query).await
}

pub async fn search(context: &AppContext, query: &str) -> Result<Vec<SearchResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    context.youtube_music.search(query).await.map_err(|error| error.code().to_string())
}

/// Linea's player is about to play an item it was asked to play: the system's player is paused
/// first, only if it is playing (asked once: a refusal is logged and Linea's plays anyway), so the two
/// never play at once. The one owner of that rule: every path that asks Linea's player to play an item
/// (a queue item's play, a search result's play, a result chosen in the regular window, in either
/// window and from the control CLI) goes through it.
fn take_over(context: &AppContext) {
    if context.router.pause_system(now_ms()) == Some(false) {
        tracing::warn!("the system player did not take the pause; Linea's player plays anyway");
    }
}

#[tauri::command]
pub fn player_queue(context: State<'_, AppContext>, op: QueueOp) -> PlayerState {
    queue(&context, op)
}

/// A change to the queue; playing an item first pauses the system's player (`take_over`). Only a play
/// of an item the queue has: an index past its end (a row gone stale under the UI, the control CLI's
/// `player play 9`) plays nothing, so it pauses nothing either.
pub fn queue(context: &AppContext, op: QueueOp) -> PlayerState {
    if let QueueOp::Play { index } = &op {
        if *index < context.player.state().queue.len() {
            take_over(context);
        }
    }
    context.player.queue(op)
}

/// The queue's "Autoplay" switch: whether it goes on with similar songs when it is about to end.
#[tauri::command]
pub fn player_autoplay(context: State<'_, AppContext>, on: bool) -> PlayerState {
    context.player.set_autoplay(on)
}

/// Adds a search result to the queue (appended, or `next` right after the current item) and, with
/// `play`, plays it, in one step (the system's player paused first, `take_over`). Only here does a
/// result become a queue item.
#[tauri::command]
pub fn player_add(context: State<'_, AppContext>, result: SearchResult, next: bool, play: bool) -> PlayerState {
    add_result(&context, result, next, play)
}

pub fn add_result(context: &AppContext, result: SearchResult, next: bool, play: bool) -> PlayerState {
    if play {
        take_over(context);
    }
    context.player.add(vec![result.into_item()], next, play)
}

/// A search result chosen in the regular window: Linea's player takes over. The YouTube mode opens,
/// and the result plays, next in the queue, the system's player paused first (`add_result`).
#[tauri::command]
pub fn player_choose(context: State<'_, AppContext>, result: SearchResult) -> PlayerState {
    choose(&context, result)
}

pub fn choose(context: &AppContext, result: SearchResult) -> PlayerState {
    set_mode(context, true);
    add_result(context, result, true, true)
}

/// Music | Video is pressed: the current song goes on in that recording, even with the same choice again. Which one the next
/// run starts with is a setting (`set_settings`).
#[tauri::command]
pub fn player_recording(context: State<'_, AppContext>, view: PlayerView) {
    context.player.press_recording(view.recording());
}

/// Like or dislike is pressed with `video_id` in front of the person: the same one again takes it back. It answers once
/// YouTube Music did, and the state has the new rating (`PlayerState::rating`) from the press on. The error is a code:
/// `unknown`, the song has no rating to change; `failed`, it was not made, and the rating is again the one there was.
/// What plays and was disliked goes, 2 s later, unless the person takes it back (`PlayerState::leaving_to`).
#[tauri::command]
pub async fn player_rate(context: State<'_, AppContext>, video_id: String, button: RatingButton) -> Result<PlayerState, String> {
    rating::change(&context, &video_id, button).await.map_err(str::to_string)
}

/// A card of the Home is pressed: its song, or every song of its album, playlist or mix, plays in the YouTube mode. The
/// error is a code: `network | changed | empty`. `null`: the person moved on while a list was read (`Wants::moved_on`), and
/// nothing of it plays.
#[tauri::command]
pub async fn music_open(context: State<'_, AppContext>, item: HomeItem) -> Result<Option<PlayerState>, String> {
    open_item(&context, item).await.map_err(str::to_string)
}

pub async fn open_item(context: &AppContext, item: HomeItem) -> Result<Option<PlayerState>, &'static str> {
    let songs = match item.song() {
        Ok(song) => vec![song],
        Err(list) => {
            let engine = context.engine.as_ref().ok_or("network")?;
            let (opening, asked) = (context.home.opens_list(), context.player.wants().moved_on);
            let songs = songs_of(engine, &list).await;
            if !context.home.is_last(opening) || context.player.wants().moved_on != asked {
                return Ok(None);
            }
            songs?
        }
    };
    set_mode(context, true);
    take_over(context);
    Ok(Some(context.player.play_all(songs)))
}

/// Whether the YouTube Music page shows the video now: what `linea://video-seen` said last, for a screen that comes after.
#[tauri::command]
pub fn player_video_seen(context: State<'_, AppContext>) -> bool {
    context.engine.as_ref().is_some_and(crate::ytmusic::Engine::video_seen)
}

/// Where the page of `main` keeps the video now, in its own pixels, or only an ad; `null`: nowhere.
#[tauri::command]
pub fn player_place(context: State<'_, AppContext>, kept: Option<Kept>) {
    if let Some(engine) = &context.engine {
        engine.place(kept);
    }
}

/// Answers once the page is where `player_place` last told it to be.
#[tauri::command]
pub async fn player_placed(app: AppHandle) {
    let engine = app.state::<AppContext>().engine.clone();
    if let Some(engine) = engine {
        engine.settled().await;
    }
}

/// The page of `main` has painted its background over the clip's place, as `linea://video-through` number `turn` told it to.
#[tauri::command]
pub fn player_covered(context: State<'_, AppContext>, turn: u64) {
    if let Some(engine) = &context.engine {
        engine.covered(turn);
    }
}
