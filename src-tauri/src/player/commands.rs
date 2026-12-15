//! The YouTube mode's commands, all called by the `main` window's page. None needs a new
//! permission: the page is local and the app declares no ACL manifest of its own.
use linea_core::playback::now_ms;
use linea_core::player::{PlayerReport, PlayerState, QueueOp};
use linea_core::youtube::{searcher_for, SearchResult};
use serde::Serialize;
use tauri::{AppHandle, State};

use super::store::{load_key, save_key};
use super::window;
use crate::app_state::AppContext;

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

/// Searches with the backend the key on disk picks, read again for every search. The error is
/// the code the UI shows: `network | changed | quota | key-rejected`.
#[tauri::command]
pub async fn player_search(context: State<'_, AppContext>, query: String) -> Result<Vec<SearchResult>, String> {
    search(&context, &query).await
}

pub async fn search(context: &AppContext, query: &str) -> Result<Vec<SearchResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let key = load_key(&context.key_path);
    let searcher = searcher_for(key.as_deref(), context.innertube.clone(), context.data_api_base.clone());
    searcher.search(query).await.map_err(|error| error.code().to_string())
}

#[tauri::command]
pub fn player_queue(context: State<'_, AppContext>, op: QueueOp) -> PlayerState {
    context.player.queue(op)
}

/// Adds a search result to the queue (appended, or `next` right after the current item) and, with
/// `play`, plays it, in one step. Only here does a result become a queue item.
#[tauri::command]
pub fn player_add(context: State<'_, AppContext>, result: SearchResult, next: bool, play: bool) -> PlayerState {
    add_result(&context, result, next, play)
}

pub fn add_result(context: &AppContext, result: SearchResult, next: bool, play: bool) -> PlayerState {
    context.player.add(vec![result.into_item(now_ms())], next, play)
}

/// A search result chosen in the regular window: Linea's player takes over. The system's player is
/// paused first, only if it is playing (asked once: a refusal is logged and the result plays
/// anyway), then the YouTube mode opens and the result plays, next in the queue.
#[tauri::command]
pub fn player_choose(context: State<'_, AppContext>, result: SearchResult) -> PlayerState {
    choose(&context, result)
}

pub fn choose(context: &AppContext, result: SearchResult) -> PlayerState {
    if context.router.pause_system(now_ms()) == Some(false) {
        tracing::warn!("the system player did not take the pause; Linea's player plays anyway");
    }
    set_mode(context, true);
    add_result(context, result, true, true)
}

#[tauri::command]
pub fn player_report(context: State<'_, AppContext>, report: PlayerReport) {
    context.player.report(report);
}

#[tauri::command]
pub fn player_config(context: State<'_, AppContext>) -> PlayerConfig {
    config_of(&context)
}

pub fn config_of(context: &AppContext) -> PlayerConfig {
    PlayerConfig { frame_url: context.frame.url(), frame_origin: format!("http://localhost:{}", context.frame.port()), fake: context.frame.is_fake() }
}

/// Whether a key is saved; the key itself never leaves the disk.
#[tauri::command]
pub fn youtube_key_present(context: State<'_, AppContext>) -> bool {
    key_present(&context)
}

/// Saves the key (`None` or empty clears it). `false` when it could not be written.
#[tauri::command]
pub fn set_youtube_key(context: State<'_, AppContext>, key: Option<String>) -> bool {
    set_key(&context, key.as_deref())
}

pub fn key_present(context: &AppContext) -> bool {
    load_key(&context.key_path).is_some()
}

pub fn set_key(context: &AppContext, key: Option<&str>) -> bool {
    // An I/O error never carries what was being written.
    save_key(&context.key_path, key).map_err(|error| tracing::warn!(%error, "YouTube key not saved")).is_ok()
}
