use std::sync::{Arc, Mutex};

use super::{
    unplayable_for, OwnCell, PlayerCommand, PlayerReport, PlayerState, PlayerStatus, Queue, QueueOp, ReportedState,
    PLAYER_CONFIG_ERROR,
};
use crate::playback::{now_ms, NowPlaying, NowPlayingSource, PlaybackAction};

/// Where the player's commands go (the app: `Show` shows the window, the rest go to the frame).
pub type CommandSink = Arc<dyn Fn(PlayerCommand) + Send + Sync>;
/// Where the queue is saved (`queue.json`).
pub type QueueSink = Arc<dyn Fn(&Queue) + Send + Sync>;

/// The source that names the player's tracks.
const SOURCE: &str = "linea:youtube";

/// Everything the player knows, behind its one `Mutex`.
struct Inner {
    queue: Queue,
    /// The last accepted report of the current item: the clock.
    last: Option<PlayerReport>,
    status: PlayerStatus,
    /// The YouTube mode is open. Only the player writes it.
    shown: bool,
    /// The window is visible and not minimized, as last seen.
    window_visible: bool,
    frame_ready: bool,
    /// The `Load` waiting for the frame.
    pending: Option<PlayerCommand>,
}

/// What a step decided, done after the lock is released: the commands in order, then the save.
#[derive(Default)]
struct Effects {
    commands: Vec<PlayerCommand>,
    save: Option<Queue>,
}

impl Inner {
    fn visible(&self) -> bool {
        self.shown && self.window_visible
    }

    fn current_id(&self) -> Option<String> {
        self.queue.current.and_then(|index| self.queue.items.get(index)).map(|item| item.video_id.clone())
    }

    fn save(&self, fx: &mut Effects) {
        fx.save = Some(self.queue.clone());
    }

    /// Opens the mode: the player marks it shown and the window visible, then the sink shows it.
    /// Every opening runs the 30-day guard.
    fn open(&mut self, fx: &mut Effects) {
        self.shown = true;
        self.window_visible = true;
        fx.commands.push(PlayerCommand::Show);
        if self.queue.expire(now_ms()) {
            self.save(fx);
        }
    }

    /// The one way a command leaves: nothing but `Show` reaches the sink before the frame is ready,
    /// and nothing starts playing out of sight without opening the mode first.
    fn send(&mut self, command: PlayerCommand, fx: &mut Effects) {
        match command {
            PlayerCommand::Show => self.open(fx),
            PlayerCommand::Load { play, .. } => {
                self.status = PlayerStatus::Loading;
                if play && !self.visible() {
                    self.open(fx);
                }
                if self.frame_ready {
                    fx.commands.push(command);
                } else {
                    self.pending = Some(command);
                }
            }
            PlayerCommand::Play => {
                if !self.visible() {
                    self.open(fx);
                }
                if self.frame_ready {
                    fx.commands.push(command);
                } else if let Some(PlayerCommand::Load { play, .. }) = &mut self.pending {
                    *play = true;
                } else if let Some(video_id) = self.current_id() {
                    // Back to playing after leaving the mode: from the same point.
                    self.pending = Some(PlayerCommand::Load { video_id, play: true, start_ms: self.queue.position_ms });
                }
            }
            PlayerCommand::Pause | PlayerCommand::Seek { .. } | PlayerCommand::Stop => {
                if self.frame_ready {
                    fx.commands.push(command);
                }
            }
        }
    }

    /// Makes `index` the current item, from its start, and loads it.
    fn load(&mut self, index: usize, play: bool, fx: &mut Effects) {
        self.queue.apply(&QueueOp::Play { index });
        self.last = None;
        let video_id = self.queue.items[index].video_id.clone();
        self.send(PlayerCommand::Load { video_id, play, start_ms: 0 }, fx);
        self.save(fx);
    }

    /// The current video ended or cannot play: the next playable one, or the end of the queue.
    fn advance(&mut self, fx: &mut Effects) {
        match self.queue.next_playable() {
            Some(next) => self.load(next, self.visible(), fx),
            None => self.status = PlayerStatus::Ended,
        }
    }

    /// The last report, frozen at `now_ms`: a paused clock at where it was.
    fn freeze(&mut self, now_ms: u64) {
        let Some(last) = self.last.as_mut() else { return };
        if last.state == ReportedState::Playing {
            last.position_ms += now_ms.saturating_sub(last.position_at_ms);
            if let Some(duration) = last.duration_ms {
                last.position_ms = last.position_ms.min(duration);
            }
            last.state = ReportedState::Paused;
        }
        last.position_at_ms = now_ms;
        self.queue.position_ms = last.position_ms;
    }

    fn state(&self) -> PlayerState {
        PlayerState {
            queue: self.queue.items.clone(),
            current: self.queue.current,
            status: self.status.clone(),
            shown: self.shown,
            visible: self.visible(),
            frame_ready: self.frame_ready,
        }
    }
}

/// Linea's own YouTube player: the local queue and the frame's last report, as a now-playing
/// source. It owns `shown`, holds commands until the frame is ready, and never plays out of sight.
pub struct YouTubePlayer {
    inner: Mutex<Inner>,
    sink: CommandSink,
    persist: QueueSink,
    own: OwnCell,
}

impl YouTubePlayer {
    /// A player over the saved `queue`, closed: nothing plays until the mode opens.
    pub fn new(queue: Queue, sink: CommandSink, persist: QueueSink) -> Self {
        Self::with_own_cell(queue, sink, persist, OwnCell::global())
    }

    /// The same, writing the author of its reports in `own` instead of the process's cell.
    pub fn with_own_cell(queue: Queue, sink: CommandSink, persist: QueueSink, own: OwnCell) -> Self {
        let inner = Inner {
            queue,
            last: None,
            status: PlayerStatus::Idle,
            shown: false,
            window_visible: false,
            frame_ready: false,
            pending: None,
        };
        Self { inner: Mutex::new(inner), sink, persist, own }
    }

    /// Runs `f` under the lock, then sends its commands and saves its queue outside it (the sink
    /// shows the window, whose events call back into the player).
    fn step<R>(&self, f: impl FnOnce(&mut Inner, &mut Effects) -> R) -> R {
        let mut fx = Effects::default();
        let result = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut inner, &mut fx)
        };
        for command in fx.commands {
            (self.sink)(command);
        }
        if let Some(queue) = fx.save {
            (self.persist)(&queue);
        }
        result
    }

    /// Changes the queue. `Play` loads and plays that item (opening the mode first when it is out
    /// of sight); removing or clearing the current item loads the new one, or stops.
    pub fn queue(&self, op: QueueOp) -> PlayerState {
        self.step(|inner, fx| {
            let before = inner.queue.clone();
            let was_current = inner.current_id();
            let playing = matches!(inner.status, PlayerStatus::Playing | PlayerStatus::Buffering);
            match op {
                QueueOp::Play { index } if index < inner.queue.items.len() => inner.load(index, true, fx),
                op => {
                    inner.queue.apply(&op);
                    let now_current = inner.current_id();
                    if now_current != was_current {
                        inner.last = None;
                        match (now_current, inner.queue.current) {
                            (Some(_), Some(index)) if inner.shown => inner.load(index, playing && inner.visible(), fx),
                            // Closed: the frame cues the new current item when it comes up.
                            (Some(_), _) => inner.pending = None,
                            (None, _) => {
                                inner.send(PlayerCommand::Stop, fx);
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

    /// One report of the frame. Ignored unless the frame is ready and it is about the current item.
    pub fn report(&self, report: PlayerReport) {
        self.step(|inner, fx| {
            if !inner.frame_ready || inner.current_id().as_deref() != Some(report.video_id.as_str()) {
                return;
            }
            let author = report.author.as_deref().map(str::trim).filter(|a| !a.is_empty());
            if let Some(author) = author {
                self.own.set(author);
            }
            if let Some(code) = report.error {
                inner.freeze(report.position_at_ms);
                match unplayable_for(code) {
                    Some(mark) => {
                        if let Some(index) = inner.queue.current {
                            inner.queue.items[index].unplayable = Some(mark);
                        }
                        inner.save(fx);
                        inner.advance(fx);
                    }
                    None => {
                        let reason = if code == PLAYER_CONFIG_ERROR { "player-config".to_string() } else { format!("player-error-{code}") };
                        inner.status = PlayerStatus::Failed { reason };
                    }
                }
                return;
            }
            if fill_item(inner, &report, author) {
                inner.save(fx);
            }
            inner.queue.position_ms = report.position_ms;
            let was_paused = inner.status == PlayerStatus::Paused;
            match report.state {
                ReportedState::Ended => {
                    inner.last = Some(report);
                    inner.advance(fx);
                    return;
                }
                ReportedState::Playing => inner.status = PlayerStatus::Playing,
                ReportedState::Buffering => inner.status = PlayerStatus::Buffering,
                ReportedState::Paused | ReportedState::Cued => inner.status = PlayerStatus::Paused,
                ReportedState::Unstarted => inner.status = PlayerStatus::Loading,
            }
            if report.state == ReportedState::Paused && !was_paused {
                inner.save(fx);
            }
            inner.last = Some(report);
        })
    }

    /// Opens the mode (`Show`).
    pub fn show(&self) {
        self.step(|inner, fx| inner.send(PlayerCommand::Show, fx));
    }

    /// Leaves the mode: the frame is about to go, so the player pauses it and freezes its clock now,
    /// without waiting for a report that may never come.
    pub fn leave(&self) {
        self.leave_at(now_ms());
    }

    pub(super) fn leave_at(&self, now_ms: u64) {
        self.step(|inner, fx| {
            inner.send(PlayerCommand::Pause, fx);
            if matches!(inner.status, PlayerStatus::Playing | PlayerStatus::Loading | PlayerStatus::Buffering) {
                inner.status = PlayerStatus::Paused;
            }
            inner.freeze(now_ms);
            inner.shown = false;
            inner.frame_ready = false;
            inner.pending = None;
            inner.save(fx);
        });
    }

    /// What the window looks like, on every change: hidden stops, minimized pauses.
    pub fn set_window(&self, visible: bool, minimized: bool) {
        if !visible {
            return self.hide();
        }
        self.step(|inner, fx| {
            inner.window_visible = !minimized;
            if !minimized {
                return;
            }
            if let Some(PlayerCommand::Load { play, .. }) = &mut inner.pending {
                *play = false;
            }
            if matches!(inner.status, PlayerStatus::Playing | PlayerStatus::Loading | PlayerStatus::Buffering) {
                inner.send(PlayerCommand::Pause, fx);
            }
        });
    }

    /// The window is hidden: stop, and give the clock back to the system. Only the first call acts;
    /// the queue keeps its place, and only the queue (or opening the mode) plays again.
    pub fn hide(&self) {
        self.hide_at(now_ms());
    }

    fn hide_at(&self, now_ms: u64) {
        self.step(|inner, fx| {
            inner.window_visible = false;
            let alive = inner.shown || inner.frame_ready || inner.pending.is_some() || inner.last.is_some() || inner.status != PlayerStatus::Idle;
            if !alive {
                return;
            }
            inner.send(PlayerCommand::Stop, fx);
            inner.freeze(now_ms);
            inner.shown = false;
            inner.frame_ready = false;
            inner.pending = None;
            inner.last = None;
            inner.status = PlayerStatus::Idle;
            inner.save(fx);
        });
    }

    /// The frame's player is ready: the waiting `Load`, or the current item cued where it was left.
    pub fn frame_ready(&self) {
        self.step(|inner, fx| {
            if !inner.shown {
                return; // a frame that came up after the mode closed: it is being torn down
            }
            inner.frame_ready = true;
            let load = inner.pending.take().or_else(|| {
                let video_id = inner.current_id()?;
                Some(PlayerCommand::Load { video_id, play: false, start_ms: inner.queue.position_ms })
            });
            if let Some(load) = load {
                inner.status = PlayerStatus::Loading;
                fx.commands.push(load);
            }
        });
    }

    pub fn state(&self) -> PlayerState {
        self.step(|inner, _| inner.state())
    }
}

/// Fills what the current item lacks from the player's `getVideoData()` (a 30-day-old item has no
/// title): never replaces what the search gave, so the track key holds. `true` when it filled.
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

    /// The current item at its last report. `None` without a report (and so after `hide`).
    fn current(&self) -> Option<NowPlaying> {
        self.step(|inner, _| {
            let last = inner.last.as_ref()?;
            let item = inner.queue.items.get(inner.queue.current?)?;
            Some(NowPlaying {
                source: SOURCE.into(),
                title: item.title.clone().unwrap_or_else(|| item.video_id.clone()),
                artist: item.channel.clone().unwrap_or_default(),
                album: None,
                duration_ms: item.duration_ms.or(last.duration_ms.filter(|&d| d > 0)),
                position_ms: last.position_ms,
                position_at_ms: last.position_at_ms,
                playing: last.state == ReportedState::Playing,
                video_id: Some(item.video_id.clone()),
            })
        })
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        self.step(|inner, fx| {
            if inner.current_id().is_none() {
                return false;
            }
            match action {
                PlaybackAction::Play => inner.send(PlayerCommand::Play, fx),
                PlaybackAction::Pause => inner.send(PlayerCommand::Pause, fx),
                PlaybackAction::Seek(position_ms) => inner.send(PlayerCommand::Seek { position_ms }, fx),
                PlaybackAction::Next => match inner.queue.next_playable() {
                    Some(next) => inner.load(next, inner.visible(), fx),
                    None => return false,
                },
                PlaybackAction::Previous => match inner.queue.previous() {
                    Some(previous) => inner.load(previous, inner.visible(), fx),
                    None => inner.send(PlayerCommand::Seek { position_ms: 0 }, fx),
                },
            }
            true
        })
    }
}
