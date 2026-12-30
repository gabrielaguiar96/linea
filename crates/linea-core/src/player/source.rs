use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use super::intent::{Intent, Wait};
use super::rating::{Rating, RatingButton, RatingChange, RatingRequest, Ratings};
use super::same_line::{same_line, HeardLines, InBoth};
use super::{error_rule, ErrorRule, PairSearch, PairsRequest, PlayerCommand, PlayerReport, PlayerState, PlayerStatus, Queue, NextUp, QueueItem, QueueOp, RadioRequest, RadioStatus, ReportedState, Wants};
use crate::playback::{advanced_ms, now_ms, Bell, Loudness, NowPlaying, NowPlayingSource, PlaybackAction};
use crate::youtube::{Pair, ResultKind, Segment};

/// Where the player's commands go (the app: `Show` shows the window, the rest go to the engine).
pub type CommandSink = Arc<dyn Fn(PlayerCommand) + Send + Sync>;
/// Where the queue is saved (`queue.json`).
pub type QueueSink = Arc<dyn Fn(&Queue) + Send + Sync>;
/// The wall clock (ms since the Unix epoch): the one the engine's reports are stamped with.
type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// The source that names the player's tracks.
pub(crate) const SOURCE: &str = "linea:youtube";

/// Two PLAYING reports at least this far apart at the same position say the content is not moving
/// (an ad that reports itself as playback, or a stall): the engine reports every 250 ms, and a state
/// change's snapshot and the interval's can land a few ms apart at the same reading.
const STALL_GAP_MS: u64 = 100;

/// While the video plays, the queue (with the position) is saved at least this often: a kill or a crash
/// loses at most this much of where the video was. Pausing, leaving, hiding and quitting save at once.
pub const PLAYING_SAVE_MS: u64 = 10_000;

/// A new volume is saved at once, but not again this soon.
const VOLUME_SAVE_MS: u64 = 1_000;

/// With fewer automatic songs than this waiting, similar ones are asked for.
pub const RADIO_LOW: usize = 5;
/// At most this many songs of a radio go in the queue.
pub const RADIO_BATCH: usize = 25;
/// How long after a radio with no answer the same one is asked for again.
pub const RADIO_RETRY_MS: u64 = 30_000;
/// The most songs of one [`PairsRequest`]: a radio and most lists whole. The page was answered 200 at once (measured).
pub const PAIRS_BATCH: usize = 100;

/// The other recording of this many songs after the one that plays is searched for, once YouTube Music said they have none:
/// each search is two calls.
pub const PAIR_SEARCH_AHEAD: usize = 3;

/// This many songs marked unplayable with none playing in between stop the queue: it is not the songs,
/// and with autoplay the queue would go on through marked songs for ever.
pub const MARKS_IN_A_ROW: usize = 5;
/// The reason of the failure for [`MARKS_IN_A_ROW`].
const UNPLAYABLE_RUN: &str = "unplayable-run";

/// How long a song just disliked still plays, fading out, for the person to keep it after all.
pub const LEAVES_AFTER_MS: u64 = 2_000;

/// A song's other recording, when it is shorter than where the song is, starts this far from its end.
pub const END_ROOM_MS: u64 = 2_000;

/// The last radio asked for: the request's id, and its seed, the song the queue ended with. About another
/// song, it says nothing any more.
struct Radio {
    id: u64,
    seed: String,
    outcome: RadioOutcome,
}

enum RadioOutcome {
    Loading,
    Empty,
    Failed { retry_at_ms: u64 },
}

/// The last other recordings asked for: the request's id and its videos. With `retry_at_ms` nothing came, and they are asked
/// for again from then on; without, the answer is on its way.
struct PairsAsk {
    id: u64,
    video_ids: Vec<String>,
    retry_at_ms: Option<u64>,
}

/// What is known of a video YouTube Music gave no other recording of.
enum Alone {
    /// Its answer said nothing of the video at all, or not its names: that is not that there is none.
    Unsaid,
    /// It said there is none, and gave it these names. Not searched for yet, or with no answer.
    Named { title: String, artist: String },
    /// What the search found: `None` when none is for sure.
    Searched(Option<Pair>),
}

/// The last search for another recording: the request's id and its video. With `retry_at_ms` nothing came, and none is made
/// until then; without, the answer is on its way.
struct SearchAsk {
    id: u64,
    video_id: String,
    retry_at_ms: Option<u64>,
}

/// Everything the player knows, behind its one `Mutex`.
struct Inner {
    queue: Queue,
    /// The last accepted report of the current item: the clock.
    last: Option<PlayerReport>,
    /// The last video the page said it of, and whether it has a clip: a new load of the same one starts with it.
    clip: Option<(String, bool)>,
    /// And its picture's size, as kept.
    picture: Option<(String, [u32; 2])>,
    /// The last two PLAYING reports read the same position (`STALL_GAP_MS` apart): the content is not
    /// moving, so the clock holds at it instead of running ahead and snapping back at every report. Nor is
    /// it moving while an ad plays over it (`PlayerReport::ad`).
    stalled: bool,
    status: PlayerStatus,
    /// An ad plays over the current song, as last reported, a failure or not. A `Load`, a `Stop` and leaving
    /// end it.
    ad: bool,
    /// The YouTube mode is open. Only the player writes it.
    shown: bool,
    /// The window is visible and not minimized, as last seen.
    window_visible: bool,
    frame_ready: bool,
    /// The stay in the mode: bumped by every opening of a closed mode (`PlayerState::session`).
    session: u64,
    /// The engine failed in this stay ([`YouTubePlayer::fail`]), and nothing was asked of the player since: it is not
    /// waited for.
    engine_failed: bool,
    /// The `Load` waiting for the engine.
    pending: Option<PlayerCommand>,
    /// The `load_id` of the last `Load` that reached the sink (0 before any): a report of another one is not
    /// about what plays now, even when it names the same video (the same video twice in a row in the queue).
    loads: u64,
    /// How many ends of that load the queue has gone by (`PlayerReport::ends`).
    ends: u64,
    /// A play or a seek asked the song to leave its end, and the player has not said that it did. The end it
    /// still says is the one before, for as long as a command takes to show; then it is the end again, and a
    /// player that never leaves it does not hold the queue.
    leaving_end: Option<Wait>,
    /// Whether the person wants it playing, and so whether the queue goes on by itself.
    intent: Intent,
    /// The songs marked unplayable since one last played or the person last did something
    /// ([`MARKS_IN_A_ROW`]).
    marks: usize,
    radio: Option<Radio>,
    /// The `id` of the last [`RadioRequest`] (0 before any).
    radio_requests: u64,
    /// Where the last `Load` started the current item from a saved position (cued, or played: a
    /// resumed play and a waiting cue flipped to play too), until a seek or a reading that is not a
    /// 0 while unstarted, cued or buffering: the player reads 0 there, and that 0 is not where
    /// the video is.
    restored_at_ms: Option<u64>,
    /// When the queue was last saved (the player's clock): the coarse save while playing counts from it.
    saved_at_ms: u64,
    /// Where a seek asked the song to be, and when: nothing the player said since is of after it. A player that goes
    /// before it says so did not take it anywhere: the song goes on from here.
    sought: Option<(u64, u64)>,
    /// [`Wants::orders`].
    orders: u64,
    /// [`Wants::moved_on`].
    moved_on: u64,
    /// [`Wants::awaits`] as the last step left it ([`YouTubePlayer::whose_wait_is_told_to`]).
    waited: Option<u64>,
    /// Which recording of a song plays, when it has both ([`YouTubePlayer::set_recording`]).
    recording: Option<ResultKind>,
    /// The person chose the other recording over an ad: the song turns to it after the ad.
    turns_after_ad: bool,
    /// The current song whose other recording came after it began: it goes on as it is, however often it is loaded, until
    /// the person chooses again.
    stays: Option<String>,
    pairs: Option<PairsAsk>,
    /// The `id` of the last [`PairsRequest`] (0 before any).
    pairs_requests: u64,
    /// The videos YouTube Music gave no other recording of, in this run.
    alone: HashMap<String, Alone>,
    search: Option<SearchAsk>,
    /// The `id` of the last [`PairSearch`] (0 before any).
    searches: u64,
    ratings: Ratings,
    leaving: Option<Leaving>,
    /// The lines of a song heard in both of its recordings ([`YouTubePlayer::heard`]).
    heard: Option<HeardLines>,
    /// How loud it plays, 0 (mute) to 100. The queue keeps the last one that was heard ([`Queue::volume`]).
    volume: u8,
}

/// The song that plays was disliked, by the change `id`, and is on its way out ([`Inner::leaves_to`]).
struct Leaving {
    id: u64,
    /// The `load_id` it had.
    load: u64,
}

/// What a step decided at `now`: the commands in order, then the save.
struct Effects {
    now: u64,
    commands: Vec<PlayerCommand>,
    save: Option<Queue>,
}

impl Inner {
    fn visible(&self) -> bool {
        self.shown && self.window_visible
    }

    /// Changes with the song it is on, with whether it is on any, with what the account thinks of it and with its leaving.
    fn on(&self) -> (u64, bool, Option<Rating>, bool, Option<usize>) {
        (self.orders, self.last.is_some(), self.rating(), self.rates(), self.leaves_to())
    }

    fn rating(&self) -> Option<Rating> {
        let item = self.queue.items.get(self.queue.current?)?;
        self.ratings.of(&item.video_id).filter(|_| self.shown && self.frame_ready)
    }

    fn rates(&self) -> bool {
        self.shown && self.frame_ready && self.current_id().is_some_and(|id| self.ratings.takes(&id))
    }

    /// Where the queue goes from a song that is leaving. The one owner of whether it still leaves: not once it is disliked no
    /// more, whoever says so, nor with another load, an end, a failure, an ad (its buttons wait, so nobody could keep the
    /// song), the mode closed, or nothing after it. A pause is no reason: the next one comes paused.
    fn leaves_to(&self) -> Option<usize> {
        let leaving = self.leaving.as_ref()?;
        let over = self.ad || leaving.load != self.loads || matches!(self.status, PlayerStatus::Ended | PlayerStatus::Failed { .. });
        self.queue.next_playable().filter(|_| !over && self.rating() == Some(Rating::Disliked))
    }

    /// At the end of every step: a song that does not leave any more is heard in full again. Another load is by itself.
    fn keeps_or_leaves(&mut self, fx: &mut Effects) {
        if self.leaves_to().is_none() && self.leaving.take().is_some_and(|leaving| leaving.load == self.loads) {
            self.send(PlayerCommand::Fade { ms: 0 }, fx);
        }
    }

    fn current_id(&self) -> Option<String> {
        self.queue.current.and_then(|index| self.queue.items.get(index)).map(|item| item.video_id.clone())
    }

    /// It plays this loud from now on.
    fn turn_up_to(&mut self, percent: u8, fx: &mut Effects) {
        self.volume = percent.min(100);
        if self.volume > 0 && self.volume != self.queue.volume {
            self.queue.volume = self.volume;
            // A drag is dozens of these: what is not written now is with the next save, and quitting writes them all.
            if fx.now >= self.saved_at_ms + VOLUME_SAVE_MS {
                self.save(fx);
            }
        }
    }

    fn save(&mut self, fx: &mut Effects) {
        self.saved_at_ms = fx.now;
        fx.save = Some(self.queue.clone());
    }

    /// The songs of the queue that are `video_id`, and have no other recording, have `pair` from now on. The one that plays goes
    /// on as it is.
    fn pair_with(&mut self, video_id: &str, pair: &Pair) -> bool {
        let plays = self.queue.current.filter(|index| self.queue.items.get(*index).is_some_and(|item| item.pair.is_none() && item.video_id == video_id));
        let mut paired = false;
        for item in self.queue.items.iter_mut().filter(|item| item.pair.is_none() && item.video_id == video_id) {
            item.pair = Some(pair.clone());
            paired = true;
        }
        if plays.is_some() {
            self.stays = Some(video_id.to_string());
        }
        paired
    }

    /// Songs have their other recordings now: an automatic one that turns out to be that of one before it goes.
    fn came_paired(&mut self, fx: &mut Effects) {
        self.queue.drop_repeated_automatic();
        self.save(fx);
    }

    /// Opens the mode: the player marks it shown and the window visible, then the sink shows it.
    fn open(&mut self, fx: &mut Effects) {
        if !self.shown {
            self.session += 1;
            self.engine_failed = false;
        }
        self.shown = true;
        self.window_visible = true;
        self.hold(fx.now);
        fx.commands.push(PlayerCommand::Show);
    }

    /// The current item where it was left, paused, until the player says anything of it: its song and its lyrics
    /// are there from the start, and only the sound is waited for. A clock already held stays.
    fn hold(&mut self, now_ms: u64) {
        if self.last.is_some() {
            return;
        }
        let Some(item) = self.queue.current.and_then(|index| self.queue.items.get(index)) else { return };
        self.last = Some(PlayerReport {
            video_id: item.video_id.clone(),
            state: ReportedState::Paused,
            position_ms: self.queue.position_ms,
            position_at_ms: now_ms,
            duration_ms: item.duration_ms,
            error: None,
            rate_permille: None,
            load_id: self.loads,
            ends: self.ends,
            title: None,
            author: None,
            ad: false,
            clip: None,
            picture: None,
        });
    }

    /// A `Load` reaches the engine now; a new load also ends a failure.
    fn push_load(&mut self, mut load: PlayerCommand, fx: &mut Effects) {
        self.intent.command(&load, fx.now);
        self.status = PlayerStatus::Loading;
        self.ad = false;
        self.loads += 1;
        self.ends = 0;
        self.leaving_end = None;
        self.sought = None;
        self.turns_after_ad = false;
        if let PlayerCommand::Load { load_id, .. } = &mut load {
            *load_id = self.loads;
        }
        self.restored_at_ms = match load {
            PlayerCommand::Load { start_ms, .. } if start_ms > 0 => Some(start_ms),
            _ => None,
        };
        fx.commands.push(load);
    }

    /// The current song plays from where it was once the engine is ready.
    fn wait_to_play(&mut self) {
        self.turn_current();
        let Some(video_id) = self.current_id() else { return };
        self.engine_failed = false;
        self.status = PlayerStatus::Loading;
        self.pending = Some(PlayerCommand::Load { video_id, play: true, start_ms: self.queue.position_ms, load_id: 0 });
    }

    /// The one way a command leaves: nothing but `Show` reaches the sink before the engine is ready,
    /// and a play with the mode closed opens it first. Minimized, the mode is open: it plays there, and the
    /// window never jumps in front.
    fn send(&mut self, command: PlayerCommand, fx: &mut Effects) {
        match &command {
            // Until it is sent (`push_load`), a `Load` only says what the person wants.
            PlayerCommand::Load { play: true, .. } => self.intent.command(&PlayerCommand::Play, fx.now),
            PlayerCommand::Load { play: false, .. } => self.intent.command(&PlayerCommand::Pause, fx.now),
            command => self.intent.command(command, fx.now),
        }
        if matches!(command, PlayerCommand::Load { .. } | PlayerCommand::Play) {
            self.orders += 1;
            self.moved_on += 1;
        }
        match command {
            PlayerCommand::Show => self.open(fx),
            PlayerCommand::Load { play, .. } => {
                if play && !self.shown {
                    self.open(fx);
                }
                if self.frame_ready {
                    self.push_load(command, fx);
                } else {
                    self.engine_failed = false;
                    if self.shown {
                        self.status = PlayerStatus::Loading; // the engine is coming up
                    }
                    self.pending = Some(command);
                }
            }
            PlayerCommand::Play => {
                if !self.shown {
                    self.open(fx);
                }
                if self.frame_ready && matches!(self.status, PlayerStatus::Failed { .. }) {
                    // A failure ignores every report but an error or a PLAYING until the next
                    // `Load`: an explicit play loads the item again (the rule of `ErrorRule::Stop`),
                    // from where it stopped.
                    self.turn_current();
                    if let Some(video_id) = self.current_id() {
                        self.push_load(PlayerCommand::Load { video_id, play: true, start_ms: self.queue.position_ms, load_id: 0 }, fx);
                    }
                } else if self.frame_ready {
                    self.leave_the_end(fx.now);
                    fx.commands.push(command);
                } else if let Some(PlayerCommand::Load { play, .. }) = &mut self.pending {
                    self.engine_failed = false;
                    *play = true;
                    self.status = PlayerStatus::Loading; // the engine is coming up
                } else {
                    self.wait_to_play(); // back to playing after leaving the mode, or after the engine failed
                }
            }
            PlayerCommand::Volume { percent } => {
                self.turn_up_to(percent, fx);
                fx.commands.push(command);
            }
            PlayerCommand::Fade { .. } => fx.commands.push(command),
            PlayerCommand::Pause | PlayerCommand::Seek { .. } | PlayerCommand::Stop => {
                if !matches!(command, PlayerCommand::Seek { .. }) {
                    // A `Load` still waiting for the engine becomes a cue: the pause (or stop) holds once
                    // the engine is up, and the transport shows ▶ meanwhile.
                    if let Some(PlayerCommand::Load { play, .. }) = &mut self.pending {
                        *play = false;
                    }
                }
                if matches!(command, PlayerCommand::Stop) {
                    self.ad = false;
                }
                if let PlayerCommand::Seek { position_ms } = command {
                    if !self.frame_ready {
                        return self.wait_at(position_ms, fx);
                    }
                    self.sought = Some((position_ms, fx.now));
                    self.restored_at_ms = None; // after a seek, a 0 is where the video is
                    self.leave_the_end(fx.now);
                    if self.last.as_ref().is_some_and(|last| matches!(last.state, ReportedState::Paused | ReportedState::Cued)) {
                        self.stay_at(position_ms, fx); // it may be long until the player says it
                    }
                }
                if self.frame_ready {
                    fx.commands.push(command);
                }
            }
        }
    }

    /// A play of the song that ended, or a seek into it, reaches the engine: the queue is not at its end any more.
    /// It still is when that song cannot play: only the song playing says otherwise.
    fn leave_the_end(&mut self, now_ms: u64) {
        if self.status == PlayerStatus::Ended && !self.current_unplayable() {
            self.sought.get_or_insert((0, now_ms)); // a play of what ended starts it again
            self.status = PlayerStatus::Loading;
            self.leaving_end = Some(Wait::from(now_ms));
        }
    }

    fn current_unplayable(&self) -> bool {
        self.queue.current.and_then(|index| self.queue.items.get(index)).is_some_and(|item| item.unplayable.is_some())
    }

    /// Whether the song came to an end the queue has not gone by: the engine says ENDED over and over, and one
    /// end is told by its number. Of any other state: yes, there is nothing to tell apart.
    fn counts(&mut self, report: &PlayerReport) -> bool {
        if report.ad {
            // It is no end, and the song leaves its own only after it.
            self.leaving_end = self.leaving_end.map(|_| Wait::from(report.position_at_ms));
            return true;
        }
        if report.state != ReportedState::Ended {
            self.leaving_end = None;
            return true;
        }
        let never_left = self.leaving_end.take_if(|wait| !wait.run_to(report.position_at_ms)).is_some();
        if report.ends <= self.ends && !never_left {
            return false;
        }
        self.ends = report.ends;
        self.leaving_end = None;
        true
    }

    /// Makes `index` the current item, from its start, and loads it: it is the track at once. With the mode
    /// closed the `Load` waits for it, and only a player that held the clock (paused, after `leave`) keeps it,
    /// paused at the new item's start.
    fn load(&mut self, index: usize, play: bool, fx: &mut Effects) {
        let held = self.last.is_some();
        self.queue.apply(&QueueOp::Play { index });
        self.stays = None;
        self.queue.items[index].turn_to(self.recording);
        self.load_current(play, held, fx);
    }

    /// The current item is of the recording chosen now, at the same point of it. `false`: it was already, it has no other, or
    /// it [`stays`](Self::stays).
    fn turn_current(&mut self) -> bool {
        let Some(item) = self.queue.current.and_then(|index| self.queue.items.get_mut(index)) else { return false };
        if self.stays.as_ref() == Some(&item.video_id) {
            return false;
        }
        let Some(pair) = item.pair.as_ref().filter(|pair| Some(pair.kind) == self.recording) else { return false };
        let lines = self.heard.as_ref().and_then(|heard| heard.of(&item.video_id, &pair.video_id));
        self.queue.position_ms = same_point(self.queue.position_ms, pair, lines);
        item.turn()
    }

    /// The current song goes on in the recording chosen now, from the same point: the same item of the queue. Never over an
    /// ad. One that ended waits at the other's start, and after a failure too only a play goes on.
    fn turn(&mut self, fx: &mut Effects) {
        let current = self.queue.current.and_then(|index| self.queue.items.get(index));
        let has = current.is_some_and(|item| item.has(self.recording));
        self.turns_after_ad = self.ad && has;
        if self.ad || !has {
            return;
        }
        let (held, plays) = (self.last.is_some(), self.plays());
        self.freeze(fx.now);
        if self.status == PlayerStatus::Ended {
            self.queue.position_ms = 0;
        }
        self.turn_current();
        if self.frame_ready || self.pending.is_some() {
            return self.load_current(plays, held, fx);
        }
        // Nothing has it yet: whoever plays it next loads this one.
        self.last = None;
        if held {
            self.hold(fx.now);
        }
        self.save(fx);
    }

    /// The turn an ad held back ([`turn`](Self::turn)), once nothing says there is one: also over an end or a failure, which
    /// say nothing else of the song.
    fn turn_after_ad(&mut self, fx: &mut Effects) {
        if self.turns_after_ad {
            self.by_itself(|inner| inner.turn(fx));
        }
    }

    /// `kind` is the recording chosen: the current song goes on in it, and the next ones start in it.
    fn choose(&mut self, kind: ResultKind, fx: &mut Effects) {
        self.recording = Some(kind);
        self.stays = None;
        self.marks = 0;
        // A mark was of the recording there was.
        let current = self.queue.current;
        for (_, item) in self.queue.items.iter_mut().enumerate().filter(|(at, item)| Some(*at) != current && item.unplayable.is_some()) {
            item.turn_to(Some(kind));
        }
        self.turn(fx);
    }

    /// Loads the current item from where the queue says it is; `held`: the player had a clock.
    fn load_current(&mut self, play: bool, held: bool, fx: &mut Effects) {
        let Some(video_id) = self.current_id() else { return };
        self.last = None;
        self.send(PlayerCommand::Load { video_id, play, start_ms: self.queue.position_ms, load_id: 0 }, fx);
        if self.shown || held {
            self.hold(fx.now);
        }
        if !self.shown && held {
            self.status = PlayerStatus::Paused;
        }
        self.save(fx);
    }

    /// The item that plays after this one, in the recording it will play in.
    fn next_item(&self) -> Option<QueueItem> {
        let mut item = self.queue.items.get(self.queue.next_playable()?)?.clone();
        item.turn_to(self.recording);
        Some(item)
    }

    /// The current video ended or cannot play: the next playable one, or the end of the queue. It plays,
    /// minimized or in sight, unless nothing was wanted playing ([`Intent::goes_on`]).
    fn advance(&mut self, fx: &mut Effects) {
        match self.queue.next_playable() {
            Some(next) => self.by_itself(|inner| inner.load(next, inner.intent.goes_on(), fx)),
            None => self.status = PlayerStatus::Ended,
        }
    }

    /// What `go` does is nothing the person asked for ([`Wants::moved_on`]).
    fn by_itself(&mut self, go: impl FnOnce(&mut Self)) {
        let moved_on = self.moved_on;
        go(self);
        self.moved_on = moved_on;
    }

    /// The current item is at `position_ms` when the engine comes: in the queue, in its paused clock and in the waiting
    /// `Load`.
    fn wait_at(&mut self, position_ms: u64, fx: &mut Effects) {
        if let Some(PlayerCommand::Load { start_ms, .. }) = &mut self.pending {
            *start_ms = position_ms;
        }
        self.stay_at(position_ms, fx);
    }

    /// The clock that stands still, and the queue, are at `position_ms`.
    fn stay_at(&mut self, position_ms: u64, fx: &mut Effects) {
        self.queue.position_ms = position_ms;
        if let Some(last) = self.last.as_mut() {
            last.position_ms = position_ms;
            last.position_at_ms = fx.now;
        }
        self.save(fx);
    }

    /// The last report, frozen at `now_ms`: a paused clock at where it was.
    fn freeze(&mut self, now_ms: u64) {
        self.ad = false;
        let stalled = std::mem::take(&mut self.stalled);
        let Some(last) = self.last.as_mut() else { return };
        last.position_ms = match self.sought.take() {
            Some((position_ms, _)) => position_ms,
            None => position_at(last, stalled, now_ms),
        };
        if last.state == ReportedState::Playing {
            last.state = ReportedState::Paused;
        }
        last.ad = false;
        last.position_at_ms = now_ms;
        self.queue.position_ms = last.position_ms;
    }

    /// The player is gone, and the sound with it: the clock stops where it last said it was, not where it would be
    /// by now.
    fn stop_at_the_last_word(&mut self, now_ms: u64) {
        if let Some(last) = self.last.as_mut() {
            last.position_at_ms = now_ms;
        }
        self.freeze(now_ms);
    }

    /// The current item at its last report ([`YouTubePlayer::current`]).
    fn now_playing(&self) -> Option<NowPlaying> {
        let last = self.last.as_ref()?;
        let item = self.queue.items.get(self.queue.current?)?;
        Some(NowPlaying {
            duration_ms: item.duration_ms.or(last.duration_ms.filter(|&d| d > 0)),
            position_ms: last.position_ms,
            position_at_ms: last.position_at_ms,
            // A stalled PLAYING, or an ad, holds the clock: the content is not moving.
            playing: last.state == ReportedState::Playing && !self.stalled,
            rate_permille: last.rate_permille,
            ..item.track()
        })
    }

    /// The session whose player is waited for.
    fn awaits(&self) -> Option<u64> {
        (self.shown && !self.frame_ready && !self.engine_failed).then_some(self.session)
    }

    fn plays(&self) -> bool {
        self.intent.goes_on() && !matches!(self.status, PlayerStatus::Ended | PlayerStatus::Failed { .. })
    }

    /// The current item's mark goes (playing it on purpose, or seeing it play, tries it again): `true`
    /// when there was one.
    fn unmark_current(&mut self) -> bool {
        let Some(item) = self.queue.current.and_then(|index| self.queue.items.get_mut(index)) else { return false };
        item.unplayable.take().is_some()
    }

    /// The window is hidden: stop, and give the clock back to the system ([`YouTubePlayer::hide`]).
    fn hide(&mut self, fx: &mut Effects) {
        self.window_visible = false;
        self.moved_on += 1;
        let alive = self.shown || self.frame_ready || self.pending.is_some() || self.last.is_some() || self.status != PlayerStatus::Idle;
        if !alive {
            return;
        }
        self.send(PlayerCommand::Stop, fx);
        self.freeze(fx.now);
        self.shown = false;
        self.frame_ready = false;
        self.pending = None;
        self.last = None;
        self.radio = None;
        self.status = PlayerStatus::Idle;
        self.save(fx);
    }

    /// Songs left the queue. A radio had nothing to offer only because they were there: it may now. Of an
    /// emptied queue, nothing is waited for either.
    fn songs_left(&mut self) {
        if self.queue.items.is_empty() || matches!(self.radio, Some(Radio { outcome: RadioOutcome::Empty, .. })) {
            self.radio = None;
        }
    }

    /// Where the radio of the queue's last song is.
    fn radio_outcome(&self) -> Option<&RadioOutcome> {
        let radio = self.radio.as_ref()?;
        self.queue.items.last()?.is(&radio.seed).then_some(&radio.outcome)
    }

    fn state(&self) -> PlayerState {
        PlayerState {
            queue: self.queue.items.clone(),
            current: self.queue.current,
            status: self.status.clone(),
            shown: self.shown,
            visible: self.visible(),
            frame_ready: self.frame_ready,
            session: self.session,
            loading_plays: self.status == PlayerStatus::Loading && self.intent.goes_on(),
            autoplay: self.queue.autoplay,
            automatic: self.queue.automatic,
            radio: match self.radio_outcome() {
                None => RadioStatus::Idle,
                Some(RadioOutcome::Loading) => RadioStatus::Loading,
                Some(RadioOutcome::Empty) => RadioStatus::Empty,
                Some(RadioOutcome::Failed { .. }) => RadioStatus::Failed,
            },
            ad: self.ad,
            clip: self.clip.as_ref().filter(|(id, _)| self.current_id().as_ref() == Some(id)).map(|&(_, clip)| clip),
            picture: self.picture.as_ref().filter(|(id, _)| self.current_id().as_ref() == Some(id)).map(|&(_, picture)| picture),
            rating: self.rating(),
            rates: self.rates(),
            leaving_to: self.leaves_to(),
        }
    }
}

/// Where the video of `last` is at `now_ms`: it moves only while playing (at the reported rate) and not
/// stalled, never past the duration.
fn position_at(last: &PlayerReport, stalled: bool, now_ms: u64) -> u64 {
    let mut position = last.position_ms;
    if last.state == ReportedState::Playing && !stalled {
        position += advanced_ms(now_ms.saturating_sub(last.position_at_ms), last.rate_permille);
    }
    last.duration_ms.map_or(position, |duration| position.min(duration))
}

/// Where `pair`, a song's other recording, is at the same point: by the stretch of the map it is in; in none, what only
/// this one has is over, and the next stretch begins; after the last one, as far from its end. With no map, by the lines heard in both, and at the same time while they are not. A song not started yet starts there too, with the clip's opening. Never so near the end that only that is heard.
pub(super) fn same_point(position_ms: u64, pair: &Pair, lines: Option<InBoth>) -> u64 {
    let mapped = || {
        let into = |one: &Segment| Some(one.pair_ms.saturating_add(position_ms.checked_sub(one.own_ms)?));
        let inside = pair.segments.iter().find(|one| position_ms.checked_sub(one.own_ms).is_some_and(|into| into < one.length_ms));
        let next = || pair.segments.iter().filter(|one| one.own_ms > position_ms).min_by_key(|one| one.own_ms).map(|one| one.pair_ms);
        let last = || pair.segments.iter().max_by_key(|one| one.own_ms).and_then(into);
        inside.and_then(into).or_else(next).or_else(last)
    };
    let point = match position_ms {
        0 => 0,
        _ if pair.segments.is_empty() => lines.and_then(|(own, other)| same_line(position_ms, own, other)).unwrap_or(position_ms),
        _ => mapped().unwrap_or(position_ms),
    };
    pair.duration_ms.map_or(point, |duration| point.min(duration.saturating_sub(END_ROOM_MS)))
}

enum Effect {
    Command(PlayerCommand),
    Save(Queue),
    Waits,
}

/// The effects of every step, in the order the steps took the lock. One thread at a time drains it;
/// a step that finds it being drained leaves its effects there and returns.
#[derive(Default)]
struct Outbox {
    effects: VecDeque<Effect>,
    draining: bool,
    /// [`YouTubePlayer::quit`] wrote the last save: no save reaches the persist after it.
    closed: bool,
}

/// Lets another thread drain the outbox if the sink or the persist panics mid-drain.
struct DrainGuard<'a>(&'a Mutex<Outbox>);

impl Drop for DrainGuard<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(self.0).draining = false;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Linea's own YouTube player: the local queue and the engine's last report, as a now-playing
/// source. It owns `shown`, holds commands until the engine is ready, and plays only with the mode open
/// (a minimized window's mode is open; a closed window's is not).
///
/// The sink and the persist are called outside the state lock, one effect at a time and in the
/// order the steps decided them, whichever thread made them: the engine never gets a `Pause`
/// decided after a `Load` before that `Load`. They may call back into the player (a window event
/// while showing the window): that step's effects are queued behind the current ones.
pub struct YouTubePlayer {
    inner: Mutex<Inner>,
    outbox: Mutex<Outbox>,
    /// Held while a save is being written: one write at a time, so quit's save is never overtaken by
    /// an older one still being written.
    writing: Mutex<()>,
    sink: CommandSink,
    persist: QueueSink,
    waits: Arc<dyn Fn() + Send + Sync>,
    bell: OnceLock<Bell>,
    clock: Clock,
}

impl YouTubePlayer {
    /// A player over the saved `queue`, closed: nothing plays until the mode opens.
    pub fn new(queue: Queue, sink: CommandSink, persist: QueueSink) -> Self {
        let inner = Inner {
            volume: queue.volume,
            queue,
            last: None,
            clip: None,
            picture: None,
            stalled: false,
            status: PlayerStatus::Idle,
            ad: false,
            shown: false,
            window_visible: false,
            frame_ready: false,
            engine_failed: false,
            sought: None,
            orders: 0,
            moved_on: 0,
            waited: None,
            session: 0,
            pending: None,
            loads: 0,
            ends: 0,
            leaving_end: None,
            intent: Intent::default(),
            marks: 0,
            radio: None,
            radio_requests: 0,
            restored_at_ms: None,
            saved_at_ms: 0,
            recording: None,
            turns_after_ad: false,
            stays: None,
            pairs: None,
            pairs_requests: 0,
            alone: HashMap::new(),
            search: None,
            searches: 0,
            ratings: Ratings::default(),
            leaving: None,
            heard: None,
        };
        Self { inner: Mutex::new(inner), outbox: Mutex::default(), writing: Mutex::default(), sink, persist, waits: Arc::new(|| {}), bell: OnceLock::new(), clock: Arc::new(now_ms) }
    }

    /// The same player, which calls `waits` each time it starts to wait for its engine ([`Wants::awaits`]): the mode
    /// opens, or a song is asked for after the engine failed. No command says so, and nobody has to keep looking.
    pub fn whose_wait_is_told_to(mut self, waits: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.waits = waits;
        self
    }

    /// `bell` is rung from now on whenever a song is asked for, or the mode opens or closes: what plays is another. And when
    /// the rating shown changes, or the song it is of leaves or stays after all.
    pub(crate) fn rings(&self, bell: Bell) {
        let _ = self.bell.set(bell);
    }

    /// The same player on another wall clock (tests).
    #[cfg(test)]
    pub(super) fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    /// Runs `f` under the state lock, queues its effects in the outbox before releasing it, then
    /// delivers them outside it, unless another thread is already delivering.
    fn step<R>(&self, f: impl FnOnce(&mut Inner, &mut Effects) -> R) -> R {
        let mut fx = Effects { now: (self.clock)(), commands: Vec::new(), save: None };
        let (result, drain) = {
            let mut inner = lock(&self.inner);
            let before = inner.on();
            let result = f(&mut inner, &mut fx);
            inner.keeps_or_leaves(&mut fx);
            if let Some(bell) = self.bell.get().filter(|_| inner.on() != before) {
                bell.ring();
            }
            let awaits = inner.awaits();
            let waits = awaits.is_some() && awaits != inner.waited;
            inner.waited = awaits;
            if fx.commands.is_empty() && fx.save.is_none() && !waits {
                return result;
            }
            let mut outbox = lock(&self.outbox);
            outbox.effects.extend(fx.commands.into_iter().map(Effect::Command));
            outbox.effects.extend(fx.save.map(Effect::Save));
            outbox.effects.extend(waits.then_some(Effect::Waits));
            (result, !std::mem::replace(&mut outbox.draining, true))
        };
        if drain {
            self.drain();
        }
        result
    }

    fn drain(&self) {
        let _guard = DrainGuard(&self.outbox);
        loop {
            let effect = {
                let mut outbox = lock(&self.outbox);
                match outbox.effects.pop_front() {
                    Some(effect) => effect,
                    None => {
                        outbox.draining = false;
                        return;
                    }
                }
            };
            match effect {
                Effect::Command(command) => (self.sink)(command),
                Effect::Save(queue) => self.write(&queue),
                Effect::Waits => (self.waits)(),
            }
        }
    }

    /// Writes one save, unless quit already wrote the last one.
    fn write(&self, queue: &Queue) {
        let _writing = lock(&self.writing);
        if lock(&self.outbox).closed {
            return;
        }
        (self.persist)(queue);
    }

    /// Changes the queue. `Play` loads and plays that item (opening the mode first when it is
    /// closed), and clears its mark: playing a marked item on purpose tries it again. Removing or
    /// clearing the current item loads the new one, or stops.
    pub fn queue(&self, op: QueueOp) -> PlayerState {
        self.step(|inner, fx| {
            inner.marks = 0;
            let before = inner.queue.clone();
            let was_current = inner.current_id();
            let current_leaves = matches!(op, QueueOp::Remove { index } if inner.queue.current == Some(index));
            let held = inner.last.is_some();
            // A song that ended, or a failure, is where the queue stopped: only a play goes on from there.
            let goes_on = inner.plays();
            match op {
                QueueOp::Play { index } if index < inner.queue.items.len() => {
                    inner.queue.items[index].unplayable = None;
                    inner.load(index, true, fx);
                }
                op => {
                    inner.queue.apply(&op);
                    if inner.queue.items.len() < before.items.len() {
                        inner.songs_left();
                    }
                    let now_current = inner.current_id();
                    if current_leaves || now_current != was_current {
                        match (now_current, inner.queue.current) {
                            (Some(_), Some(index)) if inner.shown || held => {
                                inner.load(index, goes_on, fx);
                            }
                            // Closed and not holding the clock: the engine cues the new item when it comes up.
                            (Some(_), _) => {
                                inner.last = None;
                                inner.pending = None;
                            }
                            (None, _) => {
                                inner.send(PlayerCommand::Stop, fx);
                                inner.last = None;
                                inner.pending = None;
                                inner.status = PlayerStatus::Idle;
                            }
                        }
                    }
                }
            }
            if inner.queue != before {
                inner.save(fx);
            }
            inner.state()
        })
    }

    /// Adds `items` as the person's ([`Queue::add`]: before the automatic ones, or `next` right after the
    /// current one) and, with `play`, plays the first of them, in one step: nothing reads the queue with
    /// the item added and not yet playing. Playing them takes the automatic ones that wait out: they were
    /// similar to what the person just left.
    pub fn add(&self, items: Vec<QueueItem>, next: bool, play: bool) -> PlayerState {
        self.step(|inner, fx| {
            if items.is_empty() {
                return inner.state();
            }
            inner.marks = 0;
            if play && inner.queue.automatic > 0 {
                inner.queue.drop_automatic();
                inner.songs_left();
            }
            let at = inner.queue.add(items, next);
            inner.save(fx);
            if play {
                inner.load(at, true, fx);
            }
            inner.state()
        })
    }

    /// Plays an album, a playlist or a mix: its first song now, the others right after it, in order, as the
    /// person's. An empty list changes nothing.
    pub fn play_all(&self, items: Vec<QueueItem>) -> PlayerState {
        self.add(items, true, true)
    }

    /// Which recording of a song plays, when YouTube Music gives both (`QueueItem::pair`): the current one goes on in it from
    /// the same point, and the next ones start in it. No other song and no other radio come of it. Over an ad it waits for
    /// its end. The same choice again changes nothing.
    pub fn set_recording(&self, kind: ResultKind) -> PlayerState {
        self.step(|inner, fx| {
            if inner.recording != Some(kind) {
                inner.choose(kind, fx);
            }
            inner.state()
        })
    }

    /// The person pressed the button of `kind`: as [`set_recording`](Self::set_recording), and the same choice again turns
    /// a current song that plays in the other one, whose pair came after it began ([`pairs`](Self::pairs)).
    pub fn press_recording(&self, kind: ResultKind) -> PlayerState {
        self.step(|inner, fx| {
            inner.choose(kind, fx);
            inner.state()
        })
    }

    /// Whether the queue goes on with similar songs. Off, the ones that wait leave the queue, and a radio on
    /// its way adds nothing.
    pub fn set_autoplay(&self, on: bool) -> PlayerState {
        self.step(|inner, fx| {
            inner.marks = 0;
            if inner.queue.autoplay != on {
                inner.queue.autoplay = on;
                if !on {
                    inner.queue.drop_automatic();
                    inner.radio = None;
                }
                inner.save(fx);
            }
            inner.state()
        })
    }

    /// The song whose radio is needed now, once per request: with autoplay on, the mode open, its player ready and fewer than
    /// [`RADIO_LOW`] automatic songs waiting, the last song of the queue. The app asks this at every tick,
    /// fetches that radio and answers with [`radio`] and the request's `id`, an `Err` included: until then the
    /// same song is not asked for again. After no answer it is, [`RADIO_RETRY_MS`] later; after a radio with
    /// nothing new it is not, until a song leaves the queue. Nothing is asked for while a run of unplayable
    /// songs stopped the queue.
    ///
    /// [`radio`]: Self::radio
    pub fn take_radio_request(&self) -> Option<RadioRequest> {
        self.step(|inner, fx| {
            if !inner.queue.autoplay || !inner.shown || !inner.frame_ready || inner.queue.automatic >= RADIO_LOW || inner.marks >= MARKS_IN_A_ROW {
                return None;
            }
            match inner.radio_outcome() {
                Some(RadioOutcome::Loading | RadioOutcome::Empty) => return None,
                Some(RadioOutcome::Failed { retry_at_ms }) if fx.now < *retry_at_ms => return None,
                Some(RadioOutcome::Failed { .. }) | None => {}
            }
            let seed = inner.queue.items.last()?.video_id.clone();
            inner.radio_requests += 1;
            let id = inner.radio_requests;
            inner.radio = Some(Radio { id, seed: seed.clone(), outcome: RadioOutcome::Loading });
            Some(RadioRequest { id, seed })
        })
    }

    /// The answer to the request `id` of [`take_radio_request`]: its songs, without the ones the queue
    /// already has, go at the end as automatic, at most [`RADIO_BATCH`]. If the queue had ended, it goes on
    /// with them. An answer nobody waits for any more (another radio was asked for since, even of the same
    /// song; the mode closed, autoplay went off, the queue was emptied) is dropped, and so is one for a song
    /// that is no longer the queue's last.
    ///
    /// [`take_radio_request`]: Self::take_radio_request
    pub fn radio(&self, id: u64, answer: Result<Vec<QueueItem>, ()>) {
        self.step(|inner, fx| {
            let Some(Radio { seed, .. }) = inner.radio.take_if(|radio| radio.id == id && matches!(radio.outcome, RadioOutcome::Loading)) else { return };
            if inner.queue.items.last().is_none_or(|last| !last.is(&seed)) {
                return;
            }
            let ask = |outcome| Some(Radio { id, seed, outcome });
            let Ok(mut items) = answer else {
                inner.radio = ask(RadioOutcome::Failed { retry_at_ms: fx.now + RADIO_RETRY_MS });
                return;
            };
            // A song is there already in either of its recordings.
            let mut known: HashSet<String> = inner.queue.items.iter().flat_map(QueueItem::ids).map(str::to_string).collect();
            items.retain(|item| {
                let new = !item.ids().any(|id| known.contains(id));
                known.extend(item.ids().map(str::to_string));
                new
            });
            items.truncate(RADIO_BATCH);
            if items.is_empty() {
                inner.radio = ask(RadioOutcome::Empty);
                return;
            }
            inner.queue.add_automatic(items);
            inner.save(fx);
            if inner.status == PlayerStatus::Ended {
                inner.advance(fx);
            }
        });
    }

    /// The songs whose other recording ([`QueueItem::pair`]) is not known, asked for once: with the mode open and its player
    /// ready, the current one and the ones after it, at most [`PAIRS_BATCH`] at a time. The app asks this at every tick it
    /// has an account in, for YouTube Music gives pairs to accounts alone, and answers with [`pairs`](Self::pairs) and the
    /// request's `id`, an `Err` included. After no answer they are asked for again, [`RADIO_RETRY_MS`] later.
    pub fn take_pairs_request(&self) -> Option<PairsRequest> {
        self.step(|inner, fx| {
            let waits = inner.pairs.as_ref().is_some_and(|asked| asked.retry_at_ms.is_none_or(|at_ms| fx.now < at_ms));
            if !inner.shown || !inner.frame_ready || waits {
                return None;
            }
            let mut video_ids: Vec<String> = Vec::new();
            for item in inner.queue.items.iter().skip(inner.queue.current.unwrap_or(0)) {
                if item.pair.is_none() && !inner.alone.contains_key(&item.video_id) && !video_ids.contains(&item.video_id) {
                    video_ids.push(item.video_id.clone());
                    if video_ids.len() == PAIRS_BATCH {
                        break;
                    }
                }
            }
            if video_ids.is_empty() {
                return None;
            }
            inner.pairs_requests += 1;
            let id = inner.pairs_requests;
            inner.pairs = Some(PairsAsk { id, video_ids: video_ids.clone(), retry_at_ms: None });
            Some(PairsRequest { id, video_ids })
        })
    }

    /// The answer to the request `id` of [`take_pairs_request`](Self::take_pairs_request): the same songs, each with its
    /// other recording when it has one. They are only known now: what plays goes on as it is, whatever the choice, and the
    /// next songs start in the one chosen. An automatic song that turns out to be the other recording of one before it goes.
    pub fn pairs(&self, id: u64, answer: Result<Vec<QueueItem>, ()>) {
        self.step(|inner, fx| {
            let Some(asked) = inner.pairs.take_if(|asked| asked.id == id && asked.retry_at_ms.is_none()) else { return };
            let Ok(came) = answer else {
                inner.pairs = Some(PairsAsk { retry_at_ms: Some(fx.now + RADIO_RETRY_MS), ..asked });
                return;
            };
            let mut filled = false;
            for video_id in asked.video_ids {
                // YouTube Music may give a clip as the other recording of its song.
                let pair = came.iter().find(|item| item.pair.is_some() && item.is(&video_id)).cloned().and_then(|mut item| {
                    if item.video_id != video_id {
                        item.turn();
                    }
                    item.pair
                });
                match pair {
                    Some(pair) => filled |= inner.pair_with(&video_id, &pair),
                    None => {
                        let said = came.iter().find(|item| item.video_id == video_id).and_then(|item| item.title.clone().zip(item.channel.clone()));
                        inner.alone.insert(video_id, said.map_or(Alone::Unsaid, |(title, artist)| Alone::Named { title, artist }));
                    }
                }
            }
            if filled {
                inner.came_paired(fx);
            }
        });
    }

    /// The next search for the other recording of a song YouTube Music said it has none of: of the current one and the
    /// [`PAIR_SEARCH_AHEAD`] after it, one at a time, each once, and never while the current one is on its way. The app asks
    /// this at every tick it asks [`take_pairs_request`](Self::take_pairs_request) at, and answers with
    /// [`pair_found`](Self::pair_found) and the search's `id`, an `Err` included. After no answer there is none for
    /// [`RADIO_RETRY_MS`], and then that one waits for the others: one that never answers does not hold them.
    pub fn take_pair_search(&self) -> Option<PairSearch> {
        self.step(|inner, fx| {
            if !inner.shown || !inner.frame_ready || inner.status == PlayerStatus::Loading {
                return None;
            }
            let near = inner.queue.items.iter().skip(inner.queue.current.unwrap_or(0)).take(1 + PAIR_SEARCH_AHEAD);
            let near: Vec<String> = near.filter(|item| item.pair.is_none()).map(|item| item.video_id.clone()).collect();
            // One that was found, and came to the queue again.
            let mut paired = false;
            for video_id in &near {
                if let Some(Alone::Searched(Some(pair))) = inner.alone.get(video_id) {
                    let pair = pair.clone();
                    paired |= inner.pair_with(video_id, &pair);
                }
            }
            if paired {
                inner.came_paired(fx);
            }
            if inner.search.as_ref().is_some_and(|asked| asked.retry_at_ms.is_none_or(|at_ms| fx.now < at_ms)) {
                return None;
            }
            let failed = inner.search.as_ref().map(|asked| asked.video_id.clone());
            let (again, others): (Vec<String>, Vec<String>) = near.into_iter().partition(|video_id| Some(video_id) == failed.as_ref());
            let (video_id, title, artist) = others.into_iter().chain(again).find_map(|video_id| match inner.alone.get(&video_id)? {
                Alone::Named { title, artist } => Some((video_id, title.clone(), artist.clone())),
                Alone::Unsaid | Alone::Searched(_) => None,
            })?;
            inner.searches += 1;
            let id = inner.searches;
            inner.search = Some(SearchAsk { id, video_id: video_id.clone(), retry_at_ms: None });
            Some(PairSearch { id, video_id, title, artist })
        })
    }

    /// The answer to the search `id` of [`take_pair_search`](Self::take_pair_search): the other recording, `None` when there is
    /// none for sure. As with [`pairs`](Self::pairs), what plays goes on as it is. One that came meanwhile from YouTube Music
    /// stays.
    pub fn pair_found(&self, id: u64, answer: Result<Option<Pair>, ()>) {
        self.step(|inner, fx| {
            let Some(asked) = inner.search.take_if(|asked| asked.id == id && asked.retry_at_ms.is_none()) else { return };
            let Ok(pair) = answer else {
                inner.search = Some(SearchAsk { retry_at_ms: Some(fx.now + RADIO_RETRY_MS), ..asked });
                return;
            };
            if pair.as_ref().is_some_and(|pair| inner.pair_with(&asked.video_id, pair)) {
                inner.came_paired(fx);
            }
            inner.alone.insert(asked.video_id, Alone::Searched(pair));
        });
    }

    /// The rating of the song that plays, asked for once each time one comes to play, when the engine has it. The app asks
    /// this at every tick it has an account in, and answers with [`rating`](Self::rating) and the request's `id`, an `Err`
    /// included. After no answer it is asked for again, [`RADIO_RETRY_MS`] later.
    pub fn take_rating_request(&self) -> Option<RatingRequest> {
        self.step(|inner, fx| {
            if !inner.shown || !inner.frame_ready || inner.status == PlayerStatus::Loading {
                return None;
            }
            let playing = inner.current_id()?;
            inner.ratings.asks(&playing, fx.now)
        })
    }

    /// Whether the answer to the request `id` of [`take_rating_request`](Self::take_rating_request) is still wanted: not once
    /// another song plays.
    pub fn waits_for_rating(&self, id: u64) -> bool {
        self.step(|inner, _| inner.ratings.waits_for(id))
    }

    /// The answer to that request: `Ok(None)` when YouTube Music takes no rating of the song.
    pub fn rating(&self, id: u64, answer: Result<Option<Rating>, ()>) {
        self.step(|inner, fx| inner.ratings.answered(id, answer, fx.now));
    }

    /// The page that is there has an account: its songs can be rated.
    pub fn signed_in(&self) {
        self.step(|inner, _| inner.ratings.signed_in());
    }

    /// The page is gone, or its session is over: no song has a rating.
    pub fn forget_ratings(&self) {
        self.step(|inner, _| inner.ratings.forget());
    }

    /// The person pressed `button` with `video_id` in front of them, which may not be what plays by now: its rating is shown
    /// changed at once, and the app has YouTube Music make the change and says what came of it
    /// ([`rating_changed`](Self::rating_changed)). `None`: it takes no rating, and nothing changes. What plays and was just
    /// disliked fades out, with a song after it to go to ([`leaves`](Self::leaves)).
    pub fn press_rating(&self, video_id: &str, button: RatingButton) -> Option<RatingChange> {
        self.step(|inner, fx| {
            let plays = inner.current_id().as_deref() == Some(video_id);
            let change = inner.ratings.press(video_id, button, plays)?;
            if plays && change.rating == Rating::Disliked {
                inner.leaving = Some(Leaving { id: change.id, load: inner.loads });
                if inner.leaves_to().is_some() {
                    inner.send(PlayerCommand::Fade { ms: LEAVES_AFTER_MS }, fx);
                } else {
                    inner.leaving = None;
                }
            }
            Some(change)
        })
    }

    /// Whether what plays leaves for `change`: the app calls [`leave_song`](Self::leave_song) in [`LEAVES_AFTER_MS`].
    pub fn leaves(&self, change: &RatingChange) -> bool {
        self.step(|inner, _| inner.leaving.as_ref().is_some_and(|leaving| leaving.id == change.id))
    }

    /// The song that `change` disliked had its time: the next one comes in its place, playing if this one was wanted
    /// playing. Nothing, if the person kept it, or it went by itself meanwhile.
    pub fn leave_song(&self, change: &RatingChange) {
        self.step(|inner, fx| {
            if inner.leaving.as_ref().is_none_or(|leaving| leaving.id != change.id) {
                return;
            }
            if let Some(next) = inner.leaves_to() {
                inner.by_itself(|inner| inner.load(next, inner.intent.goes_on(), fx));
            }
        });
    }

    /// Whether `change` is still what the person wants: a later press on the same song takes its place.
    pub fn wants_rating(&self, change: &RatingChange) -> bool {
        self.step(|inner, _| inner.ratings.wants(change))
    }

    /// Whether YouTube Music `made` the `change`. `true`: it did not, the rating is again the one there was, and the person is
    /// to know.
    pub fn rating_changed(&self, change: &RatingChange, made: bool) -> bool {
        self.step(|inner, _| inner.ratings.changed(change, made))
    }

    /// One report of the engine. Ignored unless the engine is ready and it is of the current item's last `Load`,
    /// and so is an end the queue has already gone by; an ad does not take the queue off its end; while failed,
    /// or at the end of the queue with a last song that cannot play, only another error or a PLAYING counts: the song plays, so the
    /// failure is over, and the clock is the player's again. The one owner of where a restored video is: after a `Load` from a saved position, a 0 read
    /// unstarted, cued or buffering reads as that position, so it never overwrites the saved one.
    /// An error follows [`error_rule`]; the [`MARKS_IN_A_ROW`]th song marked in a row stops the queue. A
    /// PLAYING report clears the item's mark, and saves the queue when the last save is
    /// [`PLAYING_SAVE_MS`] old. A report of an ad holds the clock where the song is by then, and says
    /// nothing about the song.
    pub fn report(&self, mut report: PlayerReport) {
        self.step(|inner, fx| {
            if !inner.frame_ready
                || inner.current_id().as_deref() != Some(report.video_id.as_str())
                || report.load_id != inner.loads
            {
                if report.error.is_some() {
                    tracing::info!(load = report.load_id, current = inner.loads, error = ?report.error, "an error of an earlier load: dropped");
                }
                return;
            }
            inner.sought.take_if(|(_, at_ms)| report.position_at_ms > *at_ms);
            inner.ad = report.ad;
            if let Some(clip) = report.clip {
                inner.clip = Some((report.video_id.clone(), clip));
            }
            if let Some(picture) = report.picture {
                inner.picture = Some((report.video_id.clone(), picture));
            }
            if report.ad {
                // The rest may be the ad's: the song is where it got to by now, and keeps what is known of it.
                report.position_ms = inner.last.as_ref().map_or(inner.queue.position_ms, |last| position_at(last, inner.stalled, report.position_at_ms));
                report.duration_ms = inner.queue.current.and_then(|index| inner.queue.items[index].duration_ms);
                report.rate_permille = inner.last.as_ref().and_then(|last| last.rate_permille);
                (report.title, report.author, report.error) = (None, None, None);
                if report.state == ReportedState::Ended {
                    report.state = ReportedState::Buffering; // the ad ended: the song is about to go on
                }
            }
            let stopped = match inner.status {
                PlayerStatus::Failed { .. } => true,
                PlayerStatus::Ended => report.ad || inner.current_unplayable(), // an ad after the end, or an error screen
                _ => false,
            };
            if stopped && report.error.is_none() && (report.ad || report.state != ReportedState::Playing) {
                return inner.turn_after_ad(fx); // it lasts until the next `Load`, or until the song plays
            }
            let author = report.author.as_deref().map(str::trim).filter(|a| !a.is_empty());
            if let Some(code) = report.error {
                inner.freeze(report.position_at_ms);
                match error_rule(code) {
                    ErrorRule::Mark(mark) => {
                        if let Some(index) = inner.queue.current {
                            inner.queue.items[index].unplayable = Some(mark);
                        }
                        inner.save(fx);
                        inner.marks += 1;
                        if inner.marks >= MARKS_IN_A_ROW {
                            inner.status = PlayerStatus::Failed { reason: UNPLAYABLE_RUN.into() };
                        } else {
                            inner.advance(fx);
                        }
                    }
                    ErrorRule::Stop(reason) => inner.status = PlayerStatus::Failed { reason },
                }
                return inner.turn_after_ad(fx);
            }
            if !inner.counts(&report) {
                return inner.turn_after_ad(fx); // the end already gone by, read once more
            }
            inner.intent.report(&report);
            report.rate_permille = report.rate_permille.filter(|&rate| rate > 0);
            match (report.state, report.position_ms, inner.restored_at_ms) {
                _ if report.ad => {}
                // Before the load lands (unstarted), while cued, and while play on it buffers, the
                // player reads 0: the video is where it was restored.
                (ReportedState::Unstarted | ReportedState::Cued | ReportedState::Buffering, 0, Some(restored_at)) => report.position_ms = restored_at,
                _ => inner.restored_at_ms = None,
            }
            if fill_item(inner, &report, author) {
                inner.save(fx);
            }
            let (was_paused, saved_position) = (inner.status == PlayerStatus::Paused, inner.queue.position_ms);
            inner.queue.position_ms = report.position_ms;
            match report.state {
                ReportedState::Ended => {
                    inner.stalled = false;
                    inner.last = Some(report);
                    inner.advance(fx);
                    return;
                }
                ReportedState::Playing => {
                    inner.status = PlayerStatus::Playing;
                    if !report.ad {
                        inner.marks = 0;
                    }
                    // It plays, so it is playable (a mark from a passing condition goes); and a kill
                    // loses at most `PLAYING_SAVE_MS` of where it is.
                    if (!report.ad && inner.unmark_current()) || fx.now >= inner.saved_at_ms + PLAYING_SAVE_MS {
                        inner.save(fx);
                    }
                }
                ReportedState::Buffering => inner.status = PlayerStatus::Buffering,
                ReportedState::Paused | ReportedState::Cued => inner.status = PlayerStatus::Paused,
                ReportedState::Unstarted => inner.status = PlayerStatus::Loading,
            }
            let paused = matches!(report.state, ReportedState::Paused | ReportedState::Cued);
            if paused && (!was_paused || report.position_ms != saved_position) {
                inner.save(fx); // every pause, and every seek while paused or cued
            }
            inner.stalled = report.state == ReportedState::Playing
                && (report.ad || inner.last.as_ref().is_some_and(|last| {
                    last.state == ReportedState::Playing
                        && !last.ad
                        && last.video_id == report.video_id
                        && last.position_ms == report.position_ms
                        && report.position_at_ms >= last.position_at_ms + STALL_GAP_MS
                }));
            inner.last = Some(report);
            inner.turn_after_ad(fx);
        })
    }

    /// Opens the mode (`Show`).
    pub fn show(&self) {
        self.step(|inner, fx| {
            inner.marks = 0;
            inner.send(PlayerCommand::Show, fx);
        });
    }

    /// Leaves the mode (going Home does not: that is a change of screen with the mode open, and the music
    /// goes on): the engine is about to go, so the player pauses it and freezes its clock now,
    /// without waiting for a report that may never come.
    pub fn leave(&self) {
        self.step(|inner, fx| {
            inner.moved_on += 1;
            inner.send(PlayerCommand::Pause, fx);
            if matches!(inner.status, PlayerStatus::Playing | PlayerStatus::Loading | PlayerStatus::Buffering) {
                inner.status = PlayerStatus::Paused;
            }
            inner.freeze(fx.now);
            inner.shown = false;
            inner.frame_ready = false;
            inner.pending = None;
            inner.radio = None;
            inner.save(fx);
        });
    }

    /// What the window looks like, on every change: hidden stops ([`hide`](Self::hide)); minimized, the
    /// music goes on.
    pub fn set_window(&self, visible: bool, minimized: bool) {
        if !visible {
            return self.hide();
        }
        self.step(|inner, _| inner.window_visible = !minimized);
    }

    /// The window is hidden: stop, and give the clock back to the system. Only the first call acts;
    /// the queue keeps its place, and only the queue (or opening the mode) plays again.
    pub fn hide(&self) {
        self.step(Inner::hide);
    }

    /// The app is quitting (the tray's Quit, the OS ending the app or the session): it stops like
    /// [`hide`], and this thread gives the persist the save itself before returning, never waiting for a command
    /// another thread is delivering (a `Show` may need the very thread that is quitting). The rule:
    /// - quit's save is the last: the saves still queued are dropped (each save is the whole queue,
    ///   and quit's, the state read after the outbox closed, is the newest) and none reaches the
    ///   persist after it;
    /// - it waits only for a save already being written (a disk write);
    /// - the `Stop` goes like any command: delivered here, or queued behind the delivery in progress.
    ///
    /// Idempotent: a second call does nothing.
    ///
    /// [`hide`]: Self::hide
    pub fn quit(&self) {
        self.step(|inner, fx| {
            inner.hide(fx);
            fx.save = None;
        });
        {
            let mut outbox = lock(&self.outbox);
            if outbox.closed {
                return;
            }
            outbox.effects.retain(|effect| !matches!(effect, Effect::Save(_)));
            outbox.closed = true;
        }
        // The outbox is closed: no save reaches the persist from now on. What quit writes is the
        // state as it is now, taken after any save written before the close, so a step that saved
        // between quit's own step and the close is never overwritten by an older queue.
        let _writing = lock(&self.writing);
        let last = lock(&self.inner).queue.clone();
        (self.persist)(&last);
    }

    /// The engine is ready for stay `session` (`PlayerState::session`): the waiting `Load`, or
    /// the current item cued where it was left. One of another stay is ignored: it came up after
    /// the mode closed.
    pub fn frame_ready(&self, session: u64) {
        self.step(|inner, fx| {
            if !inner.shown || session != inner.session || inner.engine_failed {
                return;
            }
            inner.frame_ready = true;
            let load = inner.pending.take().or_else(|| {
                inner.turn_current();
                let video_id = inner.current_id()?;
                Some(PlayerCommand::Load { video_id, play: false, start_ms: inner.queue.position_ms, load_id: 0 })
            });
            if let Some(load) = load {
                inner.push_load(load, fx);
            }
        });
    }

    /// Whether this is the song the player is on, in its mode, whatever the engine has of it yet.
    pub fn is_on(&self, video_id: &str) -> bool {
        self.step(|inner, _| inner.shown && inner.current_id().as_deref() == Some(video_id))
    }

    pub fn wants(&self) -> Wants {
        self.step(|inner, _| Wants { awaits: inner.awaits(), plays: inner.plays(), loading: inner.shown && inner.status == PlayerStatus::Loading, shown: inner.shown, orders: inner.orders, moved_on: inner.moved_on, volume: Some(inner.volume) })
    }

    /// The engine itself failed, by no fault of the song: the queue stops where it is with `Failed { reason }`, and
    /// nothing is marked. `load_id`: the `Load` it had, `None` when it failed before it was ever ready. The player is
    /// waited for again from the next play, which goes on from the same place.
    pub fn fail(&self, load_id: Option<u64>, reason: &str) {
        self.step(|inner, fx| {
            let its_own = match load_id {
                Some(id) => inner.frame_ready && id == inner.loads && !matches!(inner.status, PlayerStatus::Ended | PlayerStatus::Failed { .. }),
                None => inner.awaits().is_some(),
            };
            if !its_own {
                return;
            }
            inner.stop_at_the_last_word(fx.now);
            inner.engine_failed = true;
            inner.frame_ready = false;
            if inner.current_id().is_some() {
                inner.status = PlayerStatus::Failed { reason: reason.into() };
            }
            // A load that never left said where it starts.
            if let Some(PlayerCommand::Load { start_ms, .. }) = inner.pending.take() {
                inner.queue.position_ms = start_ms;
            }
            inner.turn_after_ad(fx);
            inner.save(fx);
        });
    }

    /// What failed the engine is over, with nobody asking (the network is back): the song goes on from where it was, unless
    /// it was paused since. No order of the person's (`Wants::orders`).
    pub fn go_on(&self) {
        self.step(|inner, _| {
            if !inner.engine_failed || !inner.shown || inner.pending.is_some() || !inner.intent.goes_on() {
                return;
            }
            inner.wait_to_play();
        });
    }

    /// The engine plays this loud, and nobody in Linea asked for it: somebody changed it there.
    pub fn sounds_at(&self, percent: u8) {
        self.step(|inner, fx| inner.turn_up_to(percent, fx));
    }

    /// Another page is there to answer: what the one before took with it, or failed as it went, is asked for again at once,
    /// not [`RADIO_RETRY_MS`] later, and its late answers are dropped. The ratings were of its account.
    pub fn asks_anew(&self) {
        self.step(|inner, _| {
            inner.radio.take_if(|radio| !matches!(radio.outcome, RadioOutcome::Empty));
            inner.pairs = None;
            inner.ratings.asks_anew();
        });
    }

    /// The player lost the `Load` `load_id` without failing (the system reloaded its page): the same song again, from
    /// where it last was, playing if it was wanted playing.
    pub fn reload(&self, load_id: u64) {
        self.step(|inner, fx| {
            if !inner.frame_ready || load_id != inner.loads || matches!(inner.status, PlayerStatus::Failed { .. }) {
                return;
            }
            inner.stop_at_the_last_word(fx.now);
            let ended = inner.status == PlayerStatus::Ended;
            inner.turn_current();
            let Some(video_id) = inner.current_id() else { return };
            let (play, start_ms) = (!ended && inner.intent.goes_on(), if ended { 0 } else { inner.queue.position_ms });
            inner.push_load(PlayerCommand::Load { video_id, play, start_ms, load_id: 0 }, fx);
        });
    }

    pub fn state(&self) -> PlayerState {
        self.step(|inner, _| inner.state())
    }

    /// The other recording of the queue's `video_id`, whichever of the two plays now; its map is from `video_id` to it.
    pub(crate) fn other_recording(&self, video_id: &str) -> Option<Pair> {
        self.step(|inner, _| {
            let current = inner.queue.current.and_then(|index| inner.queue.items.get(index)).filter(|item| item.is(video_id));
            let mut item = current.or_else(|| inner.queue.items.iter().find(|item| item.is(video_id)))?.clone();
            if item.video_id != video_id {
                item.turn();
            }
            item.pair
        })
    }

    /// The lines of a song were heard in both of its recordings, or heard better: with no map, the next turn from one to
    /// the other goes by them. Nothing moves now.
    pub(crate) fn heard(&self, lines: HeardLines) {
        self.step(|inner, _| inner.heard = Some(lines));
    }

    /// The picture YouTube Music gives the queue's `video_id`: of a song's clip, the song's.
    pub(crate) fn picture(&self, video_id: &str) -> Option<String> {
        self.step(|inner, _| {
            inner.queue.items.iter().find(|item| item.video_id == video_id)?.picture()
        })
    }

    /// The song after the current one, in the recording it would play in (`Inner::load`).
    pub(crate) fn next_up(&self) -> Option<NextUp> {
        self.step(|inner, _| {
            let item = inner.next_item()?;
            // One that knows only its id has no name to look for.
            item.title.as_ref()?;
            Some(NextUp { track: item.track(), picture: item.picture(), pair: item.pair })
        })
    }

    /// The video that the engine is asked for next if nobody touches the queue, for it to have it ready.
    pub fn next_id(&self) -> Option<String> {
        self.step(|inner, _| Some(inner.next_item()?.video_id))
    }
}

/// Fills what the current item lacks from the player's `getVideoData()` (an item an older build found
/// with the removed Data API search has no title, `Queue::from_json`): never replaces what the search
/// gave, so the track key holds. `true` when it filled.
fn fill_item(inner: &mut Inner, report: &PlayerReport, author: Option<&str>) -> bool {
    let Some(item) = inner.queue.current.and_then(|index| inner.queue.items.get_mut(index)) else { return false };
    let title = report.title.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let mut filled = false;
    if item.title.is_none() && title.is_some() {
        item.title = title.map(str::to_string);
        filled = true;
    }
    if item.channel.is_none() && author.is_some() {
        item.channel = author.map(str::to_string);
        filled = true;
    }
    if item.duration_ms.is_none() && report.duration_ms.is_some_and(|d| d > 0) {
        item.duration_ms = report.duration_ms;
        filled = true;
    }
    filled
}

impl NowPlayingSource for YouTubePlayer {
    fn name(&self) -> &'static str {
        "youtube"
    }

    /// The current item at its last report, or where it was left before any (`Inner::hold`). `None` with nothing in the
    /// queue, and with the mode closed by `hide` or not opened yet.
    fn current(&self) -> Option<NowPlaying> {
        self.with_volume().0
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        self.step(|inner, _| (inner.now_playing(), Some(Loudness::At(inner.volume))))
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.step(|inner, fx| inner.send(PlayerCommand::Volume { percent: percent.min(100) }, fx));
        true
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        self.step(|inner, fx| {
            inner.marks = 0;
            if inner.current_id().is_none() {
                return false;
            }
            match action {
                PlaybackAction::Play => inner.send(PlayerCommand::Play, fx),
                PlaybackAction::Pause => inner.send(PlayerCommand::Pause, fx),
                // An ad is never skipped nor started again: a seek would move the ad, not the song.
                PlaybackAction::Seek(_) if inner.ad => return false,
                PlaybackAction::Seek(position_ms) => inner.send(PlayerCommand::Seek { position_ms }, fx),
                PlaybackAction::Next => match inner.queue.next_playable() {
                    Some(next) => inner.load(next, inner.shown, fx),
                    None => return false,
                },
                PlaybackAction::Previous => match inner.queue.previous() {
                    Some(previous) => inner.load(previous, inner.shown, fx),
                    None if inner.ad => return false,
                    None => inner.send(PlayerCommand::Seek { position_ms: 0 }, fx),
                },
            }
            true
        })
    }
}
