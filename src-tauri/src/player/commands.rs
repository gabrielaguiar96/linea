//! The YouTube mode's commands, all called by the `main` window's page. None needs a new
//! permission: the page is local and the app declares no ACL manifest of its own.
use linea_core::playback::now_ms;
use linea_core::player::{PlayerReport, PlayerState, QueueOp};
use linea_core::youtube::home::HomeItem;
use linea_core::youtube::{SearchResult, Searcher};
use serde::Serialize;
use tauri::{AppHandle, State};

use super::window;
use crate::app_state::AppContext;
use crate::settings::PlayerView;
use crate::ytmusic::home::songs_of;
use crate::ytmusic::Kept;

/// Where the page frames the player, and which player it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerConfig {
    /// `http://localhost:<port>/yt-frame.html`.
    pub frame_url: String,
    /// `http://localhost:<port>`: the only origin the page takes messages from.
    pub frame_origin: String,
    /// The frame runs the fake player (control builds only; always `false` in release).
    pub fake: bool,
}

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

/// The UI's close button: the same path as the tray's hide.
#[tauri::command]
pub fn hide_main(app: AppHandle) {
    window::hide_main(&app);
}

/// The frame the page framed for stay `session` (`PlayerState::session`) is ready.
#[tauri::command]
pub fn player_frame_ready(context: State<'_, AppContext>, session: u64) {
    context.player.frame_ready(session);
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

/// A card of the Home is pressed: its song, or every song of its album, playlist or mix, plays in the YouTube mode. The
/// error is a code: `network | changed | empty`. If something else was asked for while a list was read, that one plays on.
#[tauri::command]
pub async fn music_open(context: State<'_, AppContext>, item: HomeItem) -> Result<PlayerState, String> {
    open_item(&context, item).await.map_err(str::to_string)
}

pub async fn open_item(context: &AppContext, item: HomeItem) -> Result<PlayerState, &'static str> {
    let songs = match item.song() {
        Ok(song) => vec![song],
        Err(list) => {
            let engine = context.engine.as_ref().ok_or("network")?;
            let (opening, asked) = (context.home.opens_list(), context.player.wants().orders);
            let songs = songs_of(engine, &list).await;
            if !context.home.is_last(opening) || context.player.wants().orders != asked {
                return Ok(context.player.state());
            }
            songs?
        }
    };
    set_mode(context, true);
    take_over(context);
    Ok(context.player.play_all(songs))
}

#[tauri::command]
pub fn player_report(context: State<'_, AppContext>, report: PlayerReport) {
    context.player.report(report);
}

/// `null` when the player is the YouTube Music page: Linea's page has no frame to frame then, only a place for the
/// video (`player_place`).
#[tauri::command]
pub fn player_config(context: State<'_, AppContext>) -> Option<PlayerConfig> {
    config_of(&context)
}

pub fn config_of(context: &AppContext) -> Option<PlayerConfig> {
    let frame = context.frame.as_ref()?;
    Some(PlayerConfig { frame_url: frame.url(), frame_origin: format!("http://localhost:{}", frame.port()), fake: frame.is_fake() })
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
