//! Linea's own YouTube player (plan 5): the local queue, and the player as a now-playing source
//! fed by the engine's reports. Pure logic: the app turns `PlayerCommand`s into the engine's calls.

mod intent;
mod queue;
mod rating;
mod same_line;
mod source;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::playback::NowPlaying;
use crate::youtube::{Pair, ResultKind};

pub use queue::{Queue, HISTORY_MAX};
pub use rating::{Rating, RatingButton, RatingChange, RatingRequest};
pub(crate) use same_line::HeardLines;
pub(crate) use source::SOURCE;
pub use source::{YouTubePlayer, END_ROOM_MS, LEAVES_AFTER_MS, MARKS_IN_A_ROW, PAIRS_BATCH, PAIR_SEARCH_AHEAD, PLAYING_SAVE_MS, RADIO_BATCH, RADIO_LOW, RADIO_RETRY_MS};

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

/// Why a video cannot play here ([`unplayable_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unplayable {
    Invalid,
    Html5,
    NotFound,
    EmbedBlocked,
}

/// The player's error code as a mark on the item: `2` invalid, `5` html5, `100` not found, `101` and `150` embed
/// blocked. `None` for any other code.
pub fn unplayable_for(code: u16) -> Option<Unplayable> {
    match code {
        2 => Some(Unplayable::Invalid),
        5 => Some(Unplayable::Html5),
        100 => Some(Unplayable::NotFound),
        101 | 150 => Some(Unplayable::EmbedBlocked),
        _ => None,
    }
}

/// What one player error does: mark the item and go on, or stop the queue where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorRule {
    /// The video itself cannot play here: the item is marked and the queue advances.
    Mark(Unplayable),
    /// Nobody knows whose fault it is: the queue stops with `Failed { reason }`, nothing is marked and nothing
    /// advances. The next load (an explicit play) tries again.
    Stop(String),
}

/// The one rule for a player error: the table of [`unplayable_for`] marks, and any other code stops.
pub fn error_rule(code: u16) -> ErrorRule {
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
    /// The other recording of the same song: the one that plays is the item's own ([`QueueItem::turn`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<Pair>,
}

impl QueueItem {
    /// Its other recording plays in its place, and is the pair of the one there was: the same item, with its title and
    /// its artists. The mark was of the one there was. `false`: it has no other.
    fn turn(&mut self) -> bool {
        let Some(pair) = &mut self.pair else { return false };
        std::mem::swap(&mut self.video_id, &mut pair.video_id);
        std::mem::swap(&mut self.duration_ms, &mut pair.duration_ms);
        std::mem::swap(&mut self.thumbnail_url, &mut pair.thumbnail_url);
        pair.kind = match pair.kind {
            ResultKind::Song => ResultKind::Video,
            ResultKind::Video => ResultKind::Song,
        };
        for segment in &mut pair.segments {
            std::mem::swap(&mut segment.own_ms, &mut segment.pair_ms);
        }
        self.unplayable = None;
        true
    }

    /// Whether its other recording is of `kind`.
    fn has(&self, kind: Option<ResultKind>) -> bool {
        self.pair.as_ref().is_some_and(|pair| Some(pair.kind) == kind)
    }

    fn turn_to(&mut self, kind: Option<ResultKind>) -> bool {
        self.has(kind) && self.turn()
    }

    /// It as the track that plays, at its start.
    fn track(&self) -> NowPlaying {
        NowPlaying {
            source: SOURCE.into(),
            title: self.title.clone().unwrap_or_else(|| self.video_id.clone()),
            artist: self.channel.clone().unwrap_or_default(),
            album: None,
            duration_ms: self.duration_ms,
            position_ms: 0,
            position_at_ms: 0,
            playing: false,
            video_id: Some(self.video_id.clone()),
            rate_permille: None,
        }
    }

    /// The picture YouTube Music gives it: of a song's clip, the song's.
    fn picture(&self) -> Option<String> {
        let song = self.pair.as_ref().filter(|pair| pair.kind == ResultKind::Song);
        song.and_then(|song| song.thumbnail_url.clone()).or_else(|| self.thumbnail_url.clone())
    }

    /// The videos it is, one at a time.
    fn ids(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.video_id.as_str()).chain(self.pair.as_ref().map(|pair| pair.video_id.as_str()))
    }

    fn is(&self, video_id: &str) -> bool {
        self.ids().any(|id| id == video_id)
    }
}

/// The song that plays after this one if nobody touches the queue, as it will be once it does ([`YouTubePlayer::next_up`]).
pub(crate) struct NextUp {
    pub(crate) track: NowPlaying,
    /// Its other recording.
    pub(crate) pair: Option<Pair>,
    pub(crate) picture: Option<String>,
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

/// Where the search for similar songs is, for the song the queue ends with (the automatic part of the
/// queue: [`Queue::automatic`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RadioStatus {
    /// None was needed yet, or the last one brought songs.
    #[default]
    Idle,
    Loading,
    /// Nothing similar that is not in the queue already.
    Empty,
    /// No answer; asked again after [`RADIO_RETRY_MS`].
    Failed,
}

/// A radio the player asks for ([`YouTubePlayer::take_radio_request`]): the songs similar to `seed`. The answer
/// carries its `id`, so a late one is never taken for the answer to a later request of the same song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioRequest {
    pub id: u64,
    /// The `videoId` whose radio is needed.
    pub seed: String,
}

/// The other recordings the player asks for ([`YouTubePlayer::take_pairs_request`]), of these `videoId`s. The answer carries
/// its `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairsRequest {
    pub id: u64,
    pub video_ids: Vec<String>,
}

/// The search the player asks for ([`YouTubePlayer::take_pair_search`]) of the other recording of a song YouTube Music said it
/// has none of, by the names YouTube Music gave it. The answer carries its `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairSearch {
    pub id: u64,
    pub video_id: String,
    pub title: String,
    pub artist: String,
}

/// What the player wants of its engine now ([`YouTubePlayer::wants`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wants {
    /// The stay in the mode that waits for the engine to be ready ([`YouTubePlayer::frame_ready`]): the mode is open and
    /// nothing can play yet. `None` too after the engine failed, until something is asked to play again.
    pub awaits: Option<u64>,
    /// The current song is wanted playing, whether it already sounds or not; one that ended or failed is not.
    pub plays: bool,
    /// The current song was asked for, to play or to wait where it is, and the engine did not have it yet.
    pub loading: bool,
    /// The mode is open.
    pub shown: bool,
    /// How many times a song was asked for, by the person or by the queue going on: never by a
    /// [`reload`](YouTubePlayer::reload), which gives back the one there was.
    pub orders: u64,
    /// How many times the person moved on: asked for a song, closed the window or left the mode. What they had asked for
    /// before then, and is still on its way, is not wanted any more. Never by the queue going on by itself.
    pub moved_on: u64,
    /// How loud it plays, 0 (mute) to 100: whatever the engine plays is at this. `None`, only of no player: nobody says.
    pub volume: Option<u8>,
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
    /// Which stay in the mode this is: bumped each time the mode opens. The engine is ready for one
    /// ([`YouTubePlayer::frame_ready`]), and never for the one before it.
    pub session: u64,
    /// While `Loading`, the load plays once it can: its `Load` asked to play, or a `Play` came since, and
    /// no `Pause`, `Stop` or hide after them, whether or not the engine was ready yet (a `Pause`
    /// before it makes the waiting `Load` a cue). `false` for
    /// a cue (the queue restored when the mode opens) and outside `Loading`. The transport shows the
    /// intent: pause while a play loads.
    pub loading_plays: bool,
    /// The queue goes on with similar songs when it is about to end ([`Queue::autoplay`]).
    pub autoplay: bool,
    /// How many of the last items of `queue` are automatic ([`Queue::automatic`]).
    pub automatic: usize,
    pub radio: RadioStatus,
    /// An ad plays in the place of the current song, whose clock waits.
    /// Until it ends, a seek and a return to the start of the song do nothing.
    pub ad: bool,
    /// The page says whether the current item has a clip, or is a song with only its art; `None` until it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    /// The width and the height of that clip's picture, whose shape the screen gives its place; `None` until it is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<[u32; 2]>,
    /// What the account thinks of the recording that plays; `None` with no account, until it is known, and where YouTube
    /// Music takes no rating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<Rating>,
    /// There is an account to rate the recording that plays for, and YouTube Music takes one of it: like and dislike have
    /// something to do, from before `rating` is known.
    #[serde(default)]
    pub rates: bool,
    /// The person disliked what plays, and in a moment ([`LEAVES_AFTER_MS`]) this item of the queue comes in its place:
    /// until then to take the dislike back, or to like it, keeps the song.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaving_to: Option<usize>,
}

/// The player's state a report carries.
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

/// One reading of the YouTube Music page's player, at `position_at_ms` (wall clock, ms since the Unix epoch).
///
/// The contract of whoever reports: every report, not only an error, names in `load_id` the load the reading is
/// of, which is the one before until the player takes the last `Load`. `ends` is how many times the song of that
/// load came to its end, one more at each change to ended: the same number again is the same end, and the end of
/// an ad is none. The player drops a report of any load but the current one, and an ENDED it already counted.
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
    /// The rate × 1000, the speed the clock runs at between reports; `None` is 1×.
    #[serde(default)]
    pub rate_permille: Option<u32>,
    /// The `load_id` of the `Load` it belongs to. Without one it is 0, of no load.
    #[serde(default)]
    pub load_id: u64,
    /// How many times the song of that load came to its end.
    #[serde(default)]
    pub ends: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    /// An ad is playing over the song. `video_id` is still the song's; the rest may be the ad's, so only
    /// `state` counts, and an ended ad is not an ended song.
    #[serde(default)]
    pub ad: bool,
    /// Whether the song has a clip (`false`: only its art), about the song during an ad too; `None`: not known yet.
    #[serde(default)]
    pub clip: Option<bool>,
    /// The width and the height of the clip's picture; `None`: not known yet, or an ad's is there.
    #[serde(default)]
    pub picture: Option<[u32; 2]>,
}

/// What the app must do to the engine (or, for `Show`, to the window).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum PlayerCommand {
    /// Show the main window in the YouTube mode. Only the `YouTubePlayer` writes `shown`.
    Show,
    /// `load_id` numbers the loads that reach the engine (1, 2, …): every report names its own.
    Load { video_id: String, play: bool, start_ms: u64, load_id: u64 },
    Play,
    Pause,
    Seek { position_ms: u64 },
    Stop,
    /// How loud from now on, 0 (mute) to 100 ([`Wants::volume`]).
    Volume { percent: u8 },
    /// What plays fades out in this long, under the volume there is, which stays what it was; 0: it is heard in full again, at
    /// once. The next `Load` is always heard in full.
    Fade { ms: u64 },
}
