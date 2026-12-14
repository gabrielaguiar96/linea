//! Linea's own YouTube player (plan 5): the local queue, and the player as a now-playing source
//! fed by the frame's reports. Pure logic: the app turns `PlayerCommand`s into the frame's calls.

mod queue;
mod source;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};

pub use queue::Queue;
pub use source::YouTubePlayer;

/// Where a queue item's metadata came from. Only `DataApi` items expire (the 30-day guard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemSource {
    Innertube,
    DataApi,
    /// Filled by the player itself (`getVideoData()`), never by a search: it does not expire.
    Player,
}

/// Why a video cannot play in the embed, from the IFrame API error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unplayable {
    Invalid,
    Html5,
    NotFound,
    EmbedBlocked,
}

/// The IFrame API error code as a mark on the item: `2` invalid, `5` html5, `100` not found,
/// `101` and `150` embed blocked. `None` for any other code (`153` is Linea's own error and
/// never marks an item).
pub fn unplayable_for(code: u16) -> Option<Unplayable> {
    match code {
        2 => Some(Unplayable::Invalid),
        5 => Some(Unplayable::Html5),
        100 => Some(Unplayable::NotFound),
        101 | 150 => Some(Unplayable::EmbedBlocked),
        _ => None,
    }
}

/// The IFrame API error that is Linea's own (the embed got no Referer): it would hit every video.
pub(crate) const PLAYER_CONFIG_ERROR: u16 = 153;

/// One video in the local queue. `title`, `channel`, `duration_ms` and `thumbnail_url` are
/// optional because the 30-day guard clears them from `DataApi` items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub video_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub unplayable: Option<Unplayable>,
    pub from: ItemSource,
    pub fetched_at_ms: u64,
}

/// A change to the queue, as the UI and the control CLI send it. Adding is not one: only
/// [`YouTubePlayer::add`], with items made by `SearchResult::into_item`, puts items in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum QueueOp {
    Remove { index: usize },
    Move { from: usize, to: usize },
    Play { index: usize },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PlayerStatus {
    Idle,
    Loading,
    Playing,
    Paused,
    Buffering,
    Ended,
    Failed { reason: String },
}

/// The player as the UI and the control CLI see it (`AppState.player`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub queue: Vec<QueueItem>,
    pub current: Option<usize>,
    pub status: PlayerStatus,
    /// The YouTube mode is open.
    pub shown: bool,
    /// `shown`, and the window is visible and not minimized.
    pub visible: bool,
    pub frame_ready: bool,
    /// Which stay in the mode this is: bumped each time the mode opens. The page frames one player per
    /// stay, and only that frame's `ready` counts, even when the page never saw the mode close in
    /// between (a hide and a reopen within one state tick).
    pub session: u64,
}

/// The IFrame API player state a report carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReportedState {
    Unstarted,
    Ended,
    Playing,
    Paused,
    Buffering,
    Cued,
}

/// One snapshot of the frame's player: `getCurrentTime()` read at `position_at_ms` (wall clock,
/// ms since the Unix epoch), and `getVideoData()`'s title and author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerReport {
    pub video_id: String,
    pub state: ReportedState,
    pub position_ms: u64,
    pub position_at_ms: u64,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub error: Option<u16>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

/// What the app must do to the frame (or, for `Show`, to the window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    /// Show the main window in the YouTube mode. Only the `YouTubePlayer` writes `shown`.
    Show,
    Load { video_id: String, play: bool, start_ms: u64 },
    Play,
    Pause,
    Seek { position_ms: u64 },
    Stop,
}

/// The `author` of the last report the player accepted: how the system media readers tell
/// Linea's own webview session from another app's on the Mac and on Windows. Never cleared by
/// leaving the mode or hiding: the webview may keep publishing a paused session for a moment.
#[derive(Debug, Clone, Default)]
pub struct OwnCell(Arc<RwLock<Option<String>>>);

impl OwnCell {
    /// The one cell of this process, shared by the player and the system readers.
    pub fn global() -> OwnCell {
        static GLOBAL: OnceLock<OwnCell> = OnceLock::new();
        GLOBAL.get_or_init(OwnCell::default).clone()
    }

    pub fn author(&self) -> Option<String> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn set(&self, author: &str) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(author.to_string());
    }
}
