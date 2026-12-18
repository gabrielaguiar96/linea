//! Linea's own YouTube player (plan 5): the local queue, and the player as a now-playing source
//! fed by the frame's reports. Pure logic: the app turns `PlayerCommand`s into the frame's calls.

mod queue;
mod source;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};

pub use queue::Queue;
pub use source::{CommandSink, YouTubePlayer, PLAYING_SAVE_MS, UNSTARTED_LIMIT_MS};

/// Where a queue item's metadata came from. A `queue.json` from an older build may still name
/// `data-api` (the removed Data API search): [`Queue::from_json`] reads those items as `Player`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemSource {
    /// A search (YouTube Music's, an InnerTube endpoint; the wire name is the one older builds wrote).
    Innertube,
    /// Filled by the player itself (`getVideoData()`), never by a search.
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
const PLAYER_CONFIG_ERROR: u16 = 153;
/// The error YouTube's anti-bot screen ("Sign in to confirm you're not a bot") arrives as: `150` with
/// `getVideoData().errorCode == "auth"` (measured on the three webviews in GitHub's machines,
/// `docs/spikes/sync-gate/results/embed.md`). The code is not there yet when `onError` fires (empty in
/// 31 of 31 errors on Linux and Windows, "auth" 250 ms later: embed gate, run 49715929081), so the frame
/// sends a 150 once its code is known or after it waited `ERROR_CODE_WAIT_MS` (`yt-frame.js`).
const ANTI_BOT_ERROR: (u16, &str) = (150, "auth");

/// What one player error does: mark the item and go on, or stop the queue where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorRule {
    /// The video itself cannot play here: the item is marked and the queue advances.
    Mark(Unplayable),
    /// Not the video's fault, and it would hit every video (Linea's own `153`, YouTube's anti-bot
    /// screen): the queue stops with `Failed { reason }`, nothing is marked and nothing advances. The
    /// next load (an explicit play) tries again.
    Stop(String),
}

/// The one rule for a player error: `code` from `onError`, `error_code` from `getVideoData().errorCode`.
/// - `150` with `errorCode == "auth"`: `Stop("anti-bot")` (YouTube asks the person to sign in: the
///   condition passes, the video is fine);
/// - `150` with no `errorCode` (the frame waited for one and none came) or another one: the video's own
///   embed block, `Mark(EmbedBlocked)` through the table;
/// - `153`: `Stop("player-config")`;
/// - the table of [`unplayable_for`]: `Mark`;
/// - any other code: `Stop("player-error-<code>")`.
pub fn error_rule(code: u16, error_code: Option<&str>) -> ErrorRule {
    if (code, error_code.map(str::trim)) == (ANTI_BOT_ERROR.0, Some(ANTI_BOT_ERROR.1)) {
        return ErrorRule::Stop("anti-bot".into());
    }
    if code == PLAYER_CONFIG_ERROR {
        return ErrorRule::Stop("player-config".into());
    }
    match unplayable_for(code) {
        Some(mark) => ErrorRule::Mark(mark),
        None => ErrorRule::Stop(format!("player-error-{code}")),
    }
}

/// One video in the local queue. `title`, `channel`, `duration_ms` and `thumbnail_url` are
/// optional: an item may know only its id until the player fills them.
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
    /// The artists the search's byline names one by one (`SearchResult::artists`): before the
    /// player's first report of the item, the webview's session may name any of them as a channel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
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
    /// The page may frame the player. `false` only while signing out of YouTube
    /// ([`YouTubePlayer::unframe`]): the page frames nothing, so no embed can write YouTube's cookies
    /// while the webview's data is being removed, until [`YouTubePlayer::reframe`].
    pub framed: bool,
    /// How many times signing out took the frame down ([`YouTubePlayer::unframe`]): the request the
    /// page answers once its DOM has no frame. Its own number, so two requests differ even when nothing
    /// else does (the mode closed, signing out twice with no state published in between).
    pub unframes: u64,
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
/// ms since the Unix epoch), `getPlaybackRate()` in thousandths, and `getVideoData()`'s title,
/// author and `errorCode`.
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
    /// `getVideoData().errorCode` (`"auth"` on the anti-bot screen).
    #[serde(default)]
    pub error_code: Option<String>,
    /// `getPlaybackRate() × 1000`, the speed the clock runs at between reports; `None` is 1×.
    #[serde(default)]
    pub rate_permille: Option<u32>,
    /// On an error, the `load_id` of the `Load` it belongs to: the frame gives it the load whose video
    /// the player's data names (`yt-frame.js`). An error of an earlier load is dropped, so a late error
    /// of the previous video never marks the new one. `None` (no tag) counts as the current load.
    #[serde(default)]
    pub load_id: Option<u64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

/// A command as it leaves the player: stamped with the stay it was decided in
/// (`PlayerState::session`). The page hands it only to the frame framed for that stay, so a command
/// decided for a frame that is going (`reframe`, `unframe`) never reaches the next frame, whichever
/// thread delivers it and whenever the page learns of the new stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionCommand {
    pub session: u64,
    #[serde(flatten)]
    pub command: PlayerCommand,
}

/// What the app must do to the frame (or, for `Show`, to the window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    /// Show the main window in the YouTube mode. Only the `YouTubePlayer` writes `shown`.
    Show,
    /// `load_id` numbers the loads that reach the frame (1, 2, …): the frame tags the errors with it.
    Load { video_id: String, play: bool, start_ms: u64, load_id: u64 },
    Play,
    Pause,
    Seek { position_ms: u64 },
    Stop,
}

/// A channel name as the own-session match compares it: without its channel suffix (" - Topic",
/// "VEVO": `track_normalization::strip_channel_suffix`, the one copy of that rule), without spaces,
/// lowercased. A name that is only the suffix ("VEVO") keeps it.
pub fn channel_key(name: &str) -> String {
    let stripped = match crate::track_normalization::strip_channel_suffix(name) {
        "" => name.trim(),
        stripped => stripped,
    };
    stripped.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// How the system media readers tell Linea's own webview session from another app's on the Mac and on
/// Windows: the `author` of the last report the player accepted and, until the loading item's own
/// report names its author, the names the search gave that item (its channel, which for a YouTube
/// Music song is the byline, and each artist the byline names: `QueueItem::artists`). Between a
/// `Load` and the new video's first report the webview may publish either video's session (the
/// previous one lingering, the new one buffering): both are its own. Once a report names the author,
/// that is what the session says, and the search's names go. Never cleared by leaving the mode or
/// hiding: the webview may keep publishing a paused session for a moment.
#[derive(Debug, Clone, Default)]
pub struct OwnCell(Arc<RwLock<OwnAuthors>>);

#[derive(Debug, Clone, Default)]
struct OwnAuthors {
    reported: Option<String>,
    loading: Vec<String>,
}

impl OwnCell {
    /// The one cell of this process, shared by the player and the system readers.
    pub fn global() -> OwnCell {
        static GLOBAL: OnceLock<OwnCell> = OnceLock::new();
        GLOBAL.get_or_init(OwnCell::default).clone()
    }

    /// `artist` is the last accepted report's author or one of the loading item's names, all read as
    /// channel names ([`channel_key`]): the search's "Olivia Rodrigo" is the session's
    /// "OliviaRodrigoVEVO", and the byline "A & B" names "A - Topic". An empty name matches nothing.
    pub fn matches(&self, artist: &str) -> bool {
        let artist = channel_key(artist);
        let own = self.0.read().unwrap_or_else(|e| e.into_inner());
        !artist.is_empty() && own.reported.iter().chain(&own.loading).any(|author| channel_key(author) == artist)
    }

    /// What the cell holds: the last report's author and the loading item's names.
    pub fn names(&self) -> (Option<String>, Vec<String>) {
        let own = self.0.read().unwrap_or_else(|e| e.into_inner());
        (own.reported.clone(), own.loading.clone())
    }

    /// What the cell holds, for a log line: the last report's author and the loading item's names.
    pub fn describe(&self) -> String {
        let own = self.0.read().unwrap_or_else(|e| e.into_inner());
        format!("reported {:?}, loading {:?}", own.reported, own.loading)
    }

    /// A report of the current load named its author: that is what the webview's session says, and
    /// the search's names of the item go.
    pub(crate) fn set(&self, author: &str) {
        let mut own = self.0.write().unwrap_or_else(|e| e.into_inner());
        own.reported = Some(author.to_string());
        own.loading.clear();
    }

    /// A `Load` went to the frame: the item's names from the search (its channel, then each artist
    /// its byline names) are the new video's author until its own report says so.
    pub(crate) fn loading(&self, channel: Option<&str>, artists: &[String]) {
        let names = channel.into_iter().chain(artists.iter().map(String::as_str)).map(str::trim).filter(|c| !c.is_empty()).map(str::to_string).collect();
        self.0.write().unwrap_or_else(|e| e.into_inner()).loading = names;
    }
}
