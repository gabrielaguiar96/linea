use super::*;
use crate::playback::{NowPlayingSource, PlaybackAction};
use crate::youtube::Segment;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, Weak};

const DAY_MS: u64 = 24 * 60 * 60 * 1_000;
/// The test wall clock's start: the instant the first reports are read at.
const T: u64 = 100 * DAY_MS;

fn item(id: &str) -> QueueItem {
    QueueItem {
        video_id: id.into(),
        title: Some(format!("title {id}")),
        channel: Some("Channel".into()),
        duration_ms: Some(200_000),
        thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
        unplayable: None,
        pair: None,
        from: ItemSource::Innertube,
        artists: Vec::new(),
    }
}

fn stale(id: &str) -> QueueItem {
    QueueItem { title: None, channel: None, duration_ms: None, thumbnail_url: None, from: ItemSource::Player, ..item(id) }
}

fn queue_of(ids: &[&str]) -> Queue {
    Queue { items: ids.iter().map(|id| item(id)).collect(), ..Queue::default() }
}

/// A report as the frame sends it, of its load's first end when it is an ENDED. Its load is the last one sent
/// ([`Framed::report`]), unless the test names another.
fn report(id: &str, state: ReportedState, position_ms: u64, at_ms: u64) -> PlayerReport {
    PlayerReport {
        video_id: id.into(),
        state,
        position_ms,
        position_at_ms: at_ms,
        duration_ms: Some(200_000),
        error: None,
        error_code: None,
        rate_permille: None,
        load_id: 0,
        ends: u64::from(state == ReportedState::Ended),
        title: None,
        author: None,
        ad: false,
    }
}

/// The second end of its load.
fn ended_again(id: &str, at_ms: u64) -> PlayerReport {
    PlayerReport { ends: 2, ..report(id, ReportedState::Ended, 200_000, at_ms) }
}

fn failed(id: &str, code: u16) -> PlayerReport {
    PlayerReport { error: Some(code), ..report(id, ReportedState::Unstarted, 0, T) }
}

/// A `Load` as [`Rig::take`] shows it: its `load_id` is checked apart (`each_load_has_its_own_id`).
fn load(id: &str, play: bool, start_ms: u64) -> PlayerCommand {
    PlayerCommand::Load { video_id: id.into(), play, start_ms, load_id: 0 }
}

/// The player with its frame: a report that names no load is of the last one sent.
struct Framed {
    player: YouTubePlayer,
    last_load: Arc<AtomicU64>,
}

impl std::ops::Deref for Framed {
    type Target = YouTubePlayer;
    fn deref(&self) -> &YouTubePlayer {
        &self.player
    }
}

impl Framed {
    fn report(&self, mut report: PlayerReport) {
        if report.load_id == 0 {
            report.load_id = self.last_load.load(Ordering::SeqCst);
        }
        self.player.report(report);
    }
}

/// A player with a sink and a persist that record what they get, on a wall clock at `T` until moved.
struct Rig {
    player: Framed,
    commands: Arc<Mutex<Vec<PlayerCommand>>>,
    saved: Arc<Mutex<Vec<Queue>>>,
    clock: Arc<AtomicU64>,
}

impl Rig {
    fn new(queue: Queue) -> Self {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let saved = Arc::new(Mutex::new(Vec::new()));
        let clock = Arc::new(AtomicU64::new(T));
        let last_load = Arc::new(AtomicU64::new(0));
        let (sent, kept, now, loaded) = (commands.clone(), saved.clone(), clock.clone(), last_load.clone());
        let player = YouTubePlayer::with_own_cell(
            queue,
            Arc::new(move |command| {
                if let PlayerCommand::Load { load_id, .. } = &command {
                    loaded.store(*load_id, Ordering::SeqCst);
                }
                sent.lock().unwrap().push(command);
            }),
            Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())),
            OwnCell::default(),
        )
        .with_clock(Arc::new(move || now.load(Ordering::SeqCst)));
        Self { player: Framed { player, last_load }, commands, saved, clock }
    }

    /// Moves the wall clock to `ms`.
    fn at(&self, ms: u64) {
        self.clock.store(ms, Ordering::SeqCst);
    }

    /// The commands sent since the last call, each `Load`'s `load_id` set to 0 ([`load`]).
    fn take(&self) -> Vec<PlayerCommand> {
        let mut commands = std::mem::take(&mut *self.commands.lock().unwrap());
        for command in &mut commands {
            if let PlayerCommand::Load { load_id, .. } = command {
                *load_id = 0;
            }
        }
        commands
    }

    /// The `load_id` of the last `Load` sent, without taking the commands.
    fn last_load_id(&self) -> u64 {
        self.commands.lock().unwrap().iter().rev().find_map(|c| match c {
            PlayerCommand::Load { load_id, .. } => Some(*load_id),
            _ => None,
        }).expect("a Load was sent")
    }

    /// The same, whether its command was taken or not.
    fn last_id(&self) -> u64 {
        self.player.last_load.load(Ordering::SeqCst)
    }

    fn saves(&self) -> usize {
        self.saved.lock().unwrap().len()
    }

    fn loads(&self) -> usize {
        self.commands.lock().unwrap().iter().filter(|c| matches!(c, PlayerCommand::Load { .. })).count()
    }
}

/// The song whose radio the player asks for now.
fn seed_asked(rig: &Rig) -> Option<String> {
    rig.player.take_radio_request().map(|request| request.seed)
}

/// The mode open, the frame ready, item `index` playing at 10 s reported at `T`; commands drained.
fn playing(ids: &[&str], index: usize) -> Rig {
    playing_queue(queue_of(ids), index)
}

fn playing_queue(queue: Queue, index: usize) -> Rig {
    let id = queue.items[index].video_id.clone();
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index });
    rig.player.report(report(&id, ReportedState::Playing, 10_000, T));
    rig.take();
    rig
}

#[test]
fn queue_ops_keep_the_current_item() {
    let mut queue = queue_of(&["a", "b", "c", "d"]);
    queue.current = Some(2);
    let current = |q: &Queue| q.items[q.current.unwrap()].video_id.clone();
    queue.apply(&QueueOp::Remove { index: 0 });
    assert_eq!(current(&queue), "c", "removing an item before the current one");
    queue.apply(&QueueOp::Move { from: queue.current.unwrap(), to: 0 });
    assert_eq!(queue.current, Some(0));
    assert_eq!(current(&queue), "c", "moving the current item");
    queue.apply(&QueueOp::Move { from: 2, to: 0 });
    assert_eq!(current(&queue), "c", "moving another item before it");
    queue.apply(&QueueOp::Remove { index: 9 });
    assert_eq!(queue.items.len(), 3, "an index out of range changes nothing");
}

#[test]
fn add_next_goes_right_after_the_current() {
    let mut queue = queue_of(&["a", "b", "c"]);
    queue.current = Some(1);
    queue.add(vec![item("x"), item("y")], true);
    queue.add(vec![item("z")], false);
    let ids: Vec<_> = queue.items.iter().map(|i| i.video_id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "x", "y", "c", "z"]);
    assert_eq!(queue.current, Some(1));
}

#[test]
fn play_outside_the_mode_shows_it_first() {
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    assert!(rig.player.state().shown, "the player owns `shown`");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", true, 0)]);
}

#[test]
fn commands_wait_for_the_frame() {
    let mut queue = queue_of(&["a", "b"]);
    queue.current = Some(0);
    let rig = Rig::new(queue);
    rig.player.show();
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    assert!(rig.player.act(PlaybackAction::Seek(5_000), T));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [], "nothing reaches the frame before it is ready");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("b", true, 0)], "only the last Load");
}

#[test]
fn the_restored_queue_is_cued_not_played() {
    let queue = Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) };
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", false, 42_000)]);
}

#[test]
fn leaving_the_mode_pauses_and_unloads() {
    let rig = playing(&["a", "b"], 0);
    rig.at(T + 5_000);
    rig.player.leave();
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    let state = rig.player.state();
    assert!(!state.shown && !state.frame_ready);
    assert_eq!(state.status, PlayerStatus::Paused);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 15_000, "the position is saved");
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", false, 15_000)]);
}

#[test]
fn the_song_where_it_was_left_is_the_track_from_the_opening_on() {
    let rig = Rig::new(Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) });
    assert!(rig.player.current().is_none(), "closed: the clock is the system's");
    rig.player.show();
    let there = |ms: u64| {
        let np = rig.player.current().expect("the track, with no page yet");
        assert_eq!((np.video_id.as_deref(), np.position_now(T + 60_000), np.playing), (Some("b"), ms, false));
    };
    there(42_000);
    assert_eq!(rig.player.state().status, PlayerStatus::Idle);
    rig.player.frame_ready(rig.player.state().session);
    there(42_000);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    // The page says 0 until the song is in it.
    rig.player.report(report("b", ReportedState::Unstarted, 0, T + 100));
    there(42_000);
    // Another one, chosen, is the track at once; hidden, there is none; and an empty queue has none.
    rig.player.queue(QueueOp::Play { index: 0 });
    let np = rig.player.current().unwrap();
    assert_eq!((np.video_id.as_deref(), np.position_ms), (Some("a"), 0));
    rig.player.queue(QueueOp::Clear);
    assert!(rig.player.current().is_none());
}

#[test]
fn hiding_the_window_stops_and_frees_the_clock() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(false, false);
    assert_eq!(rig.take(), [PlayerCommand::Stop]);
    assert!(rig.player.current().is_none());
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Idle);
    assert!(!state.shown && !state.frame_ready);
    assert_eq!(state.current, Some(0), "the queue keeps its place");
}

#[test]
fn minimizing_keeps_playing() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [], "nothing reaches the frame");
    let state = rig.player.state();
    assert!(state.shown && !state.visible);
    assert_eq!(state.status, PlayerStatus::Playing);
    assert_eq!(rig.player.current().unwrap().position_now(T + 30_000), 40_000, "the clock runs on");
}

/// Pressing play, or choosing a song, while minimized (the media keys, the tray) plays there: the window
/// never jumps in front of what the person is doing.
#[test]
fn playing_while_minimized_never_shows_the_window() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!(rig.take(), [PlayerCommand::Pause, PlayerCommand::Play]);
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [load("b", true, 0)]);
    assert!(!rig.player.state().visible, "still minimized");
}

#[test]
fn next_and_previous_play_while_minimized() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    assert!(rig.player.act(PlaybackAction::Previous, T));
    assert_eq!(rig.take(), [load("a", true, 0)]);
}

#[test]
fn removing_the_song_that_plays_while_minimized_plays_the_next() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn removing_a_song_that_is_about_to_play_plays_the_next() {
    let rig = playing(&["a", "b", "c", "d"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.queue(QueueOp::Remove { index: 1 });
    assert_eq!(rig.take(), [load("b", true, 0), load("c", true, 0)]);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    rig.player.queue(QueueOp::Remove { index: 1 });
    assert_eq!(rig.take(), [PlayerCommand::Pause, load("d", false, 0)], "paused while it loaded: nothing is about to play");
}

/// The window minimized while the page comes up: the play asked for still plays.
#[test]
fn a_load_that_waits_for_the_frame_keeps_its_play_when_minimized() {
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.set_window(true, true);
    assert!(rig.player.state().loading_plays);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", true, 0)]);
}

/// Going Home is a change of screen inside the window: the mode stays open, so nothing pauses, the queue
/// goes on and the radio is still asked for; coming back only shows the window.
#[test]
fn going_home_and_back_never_pauses() {
    let rig = playing(&["a", "b"], 0);
    let session = rig.player.state().session;
    rig.player.set_window(true, false);
    rig.at(T + 5_000);
    rig.player.report(report("a", ReportedState::Playing, 15_000, T + 5_000));
    assert_eq!(seed_asked(&rig).as_deref(), Some("b"));
    rig.player.show();
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    let state = rig.player.state();
    assert_eq!((state.status, state.session), (PlayerStatus::Playing, session));
    assert!(rig.player.current().unwrap().playing);
}

#[test]
fn closing_a_minimized_window_stops_and_keeps_the_position() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    rig.at(T + 5_000);
    rig.player.set_window(false, false);
    assert_eq!(rig.take(), [PlayerCommand::Stop]);
    assert!(rig.player.current().is_none());
    let saved = rig.saved.lock().unwrap().last().unwrap().clone();
    assert_eq!((saved.current, saved.position_ms), (Some(0), 15_000));
}

#[test]
fn leave_freezes_the_clock_without_a_report() {
    let rig = playing(&["a"], 0);
    rig.at(T + 5_000);
    rig.player.leave();
    let np = rig.player.current().expect("the paused player keeps its track");
    assert!(!np.playing);
    assert_eq!(np.position_ms, 15_000);
    assert_eq!(np.position_now(T + 60_000), 15_000);
}

#[test]
fn play_after_hide_waits_for_the_new_frame() {
    let rig = playing(&["a", "b"], 0);
    rig.player.hide();
    rig.take();
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn hiding_after_leave_frees_the_clock() {
    let rig = playing(&["a"], 0);
    rig.player.leave();
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    rig.player.set_window(false, false);
    assert!(rig.player.current().is_none());
    assert_eq!(rig.take(), [], "no frame left to stop");
    let saves = rig.saves();
    rig.player.set_window(false, false);
    assert_eq!(rig.take(), [], "hiding twice does nothing");
    assert_eq!(rig.saves(), saves);
}

#[test]
fn a_report_after_hide_does_not_bring_the_clock_back() {
    let rig = playing(&["a"], 0);
    rig.player.hide();
    rig.player.report(report("a", ReportedState::Cued, 10_000, T + 100));
    assert!(rig.player.current().is_none());
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(report("a", ReportedState::Playing, 0, T + 200));
    assert_eq!(rig.player.current().unwrap().video_id.as_deref(), Some("a"));
}

#[test]
fn ended_advances_to_the_next_playable_video() {
    let mut queue = queue_of(&["a", "b", "c"]);
    queue.items[1].unplayable = Some(Unplayable::EmbedBlocked);
    let rig = playing_queue(queue, 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    assert_eq!(rig.take(), [load("c", true, 0)], "b is marked: skipped");
    assert_eq!(rig.player.state().current, Some(2));
    rig.player.report(report("c", ReportedState::Ended, 200_000, T));
    assert_eq!(rig.take(), [], "nothing after c");
    assert_eq!(rig.player.state().status, PlayerStatus::Ended);
}

#[test]
fn the_next_song_plays_while_minimized() {
    let rig = playing(&["a", "b", "c"], 0);
    rig.player.set_window(true, true);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    rig.player.report(failed("b", 150));
    assert_eq!(rig.take(), [load("c", true, 0)], "a marked one is passed over as in sight");
}

#[test]
fn blocked_videos_are_marked_and_skipped() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 150));
    assert_eq!(rig.player.state().queue[0].unplayable, Some(Unplayable::EmbedBlocked));
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn a_queue_of_blocked_videos_ends_without_looping() {
    let rig = Rig::new(queue_of(&["a", "b", "c"]));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index: 0 });
    for id in ["a", "b", "c", "a"] {
        rig.player.report(failed(id, 101));
    }
    assert_eq!(rig.player.state().status, PlayerStatus::Ended);
    assert_eq!(rig.loads(), 3);
    assert!(rig.player.state().queue.iter().all(|i| i.unplayable == Some(Unplayable::EmbedBlocked)));
}

#[test]
fn error_153_stops_instead_of_skipping_every_video() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    assert_eq!(rig.take(), []);
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Failed { reason: "player-config".into() });
    assert_eq!(state.current, Some(0));
    assert_eq!(state.queue[0].unplayable, None, "Linea's own error never marks the video");
    rig.player.leave();
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-config".into() }, "leaving keeps a failure");
}

#[test]
fn a_report_for_the_previous_video_is_ignored() {
    let rig = playing(&["a", "b"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.take();
    rig.player.report(report("a", ReportedState::Playing, 99_000, T + 100));
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 200));
    let np = rig.player.current().unwrap();
    assert_eq!((np.video_id.as_deref(), np.position_ms, np.playing), (Some("b"), 0, false), "b from the choice on, with no report of it yet");
    assert_eq!(rig.take(), [], "a's end does not advance b");
    assert_eq!(rig.player.state().current, Some(1));
    rig.player.report(report("b", ReportedState::Playing, 1_000, T + 300));
    assert_eq!(rig.player.current().unwrap().video_id.as_deref(), Some("b"));
}

#[test]
fn the_players_title_fills_a_stale_item() {
    let queue = Queue { items: vec![stale("a")], ..Queue::default() };
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(PlayerReport { duration_ms: None, ..report("a", ReportedState::Buffering, 0, T) });
    assert_eq!(rig.player.current().unwrap().title, "a", "no known title: the id");
    rig.player.report(PlayerReport {
        title: Some("Shape of You".into()),
        author: Some("Ed Sheeran".into()),
        duration_ms: Some(234_000),
        ..report("a", ReportedState::Playing, 0, T)
    });
    let filled = &rig.player.state().queue[0];
    assert_eq!(filled.title.as_deref(), Some("Shape of You"));
    assert_eq!(filled.channel.as_deref(), Some("Ed Sheeran"));
    assert_eq!(filled.duration_ms, Some(234_000));
    let np = rig.player.current().unwrap();
    assert_eq!((np.title.as_str(), np.artist.as_str()), ("Shape of You", "Ed Sheeran"));
    assert_eq!(np.source, "linea:youtube");
}

#[test]
fn the_players_title_never_replaces_the_search_title() {
    let rig = playing(&["a"], 0);
    let key = rig.player.current().unwrap().track_key();
    rig.player.report(PlayerReport {
        title: Some("Another title".into()),
        author: Some("Another channel".into()),
        ..report("a", ReportedState::Playing, 11_000, T + 1_000)
    });
    let kept = &rig.player.state().queue[0];
    assert_eq!(kept.title.as_deref(), Some("title a"));
    assert_eq!(kept.channel.as_deref(), Some("Channel"));
    assert_eq!(rig.player.current().unwrap().track_key(), key);
}

/// A `queue.json` item as an older build wrote it: with `fetchedAtMs`, and `from` as given.
fn legacy(id: &str, from: &str) -> serde_json::Value {
    serde_json::json!({
        "videoId": id, "title": format!("title {id}"), "channel": "Channel", "durationMs": 200000,
        "thumbnailUrl": format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"), "unplayable": null,
        "from": from, "fetchedAtMs": 1_700_000_000_000u64,
    })
}

#[test]
fn an_older_queue_with_data_api_items_still_loads() {
    let old = serde_json::json!({
        "items": [legacy("a", "data-api"), legacy("b", "innertube"), {"videoId": "c", "unplayable": "embed-blocked", "from": "data-api", "fetchedAtMs": 0}],
        "current": 1,
        "positionMs": 5000,
    });
    let (queue, legacy_found) = Queue::from_json(old.to_string().as_bytes()).unwrap();
    assert!(legacy_found, "it says it found Data API items, so the store writes the file again");
    let a = &queue.items[0];
    assert_eq!((a.video_id.as_str(), a.from), ("a", ItemSource::Player), "a Data API item becomes the player's");
    assert_eq!((a.title.as_ref(), a.channel.as_ref(), a.duration_ms, a.thumbnail_url.as_ref()), (None, None, None, None), "its metadata is dropped");
    assert_eq!(queue.items[1], item("b"), "a search item keeps everything (its old fetchedAtMs is ignored)");
    assert_eq!((queue.items[2].unplayable, queue.items[2].from), (Some(Unplayable::EmbedBlocked), ItemSource::Player), "the unplayable mark stays");
    assert_eq!((queue.current, queue.position_ms), (Some(1), 5000));

    let (now, none) = Queue::from_json(serde_json::to_vec(&queue).unwrap().as_slice()).unwrap();
    assert_eq!((now, none), (queue, false), "what this build writes reads back the same, with nothing legacy");
    assert!(Queue::from_json(b"{\"items\": [ not json").is_err());
    assert!(Queue::from_json(br#"{"items":[{"videoId":"x","from":"somewhere"}]}"#).is_err(), "an unknown source is still an error");
}

#[test]
fn a_legacy_item_is_refilled_by_the_player() {
    let old = serde_json::json!({"items": [legacy("a", "data-api")], "current": null, "positionMs": 0});
    let (queue, _) = Queue::from_json(old.to_string().as_bytes()).unwrap();
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(PlayerReport { title: Some("Real title".into()), author: Some("Real channel".into()), ..report("a", ReportedState::Playing, 0, T) });
    let refilled = &rig.player.state().queue[0];
    assert_eq!(refilled.from, ItemSource::Player);
    assert_eq!((refilled.title.as_deref(), refilled.channel.as_deref()), (Some("Real title"), Some("Real channel")));
}

#[test]
fn the_clock_is_the_players_last_report() {
    let rig = playing(&["a"], 0);
    let np = rig.player.current().unwrap();
    assert!(np.playing);
    assert_eq!(np.position_now(T + 2_000), 12_000);
    rig.player.report(report("a", ReportedState::Buffering, 12_000, T + 2_000));
    let np = rig.player.current().unwrap();
    assert!(!np.playing, "only PLAYING moves the clock");
    assert_eq!(np.position_now(T + 10_000), 12_000);
    rig.player.report(report("a", ReportedState::Paused, 12_500, T + 3_000));
    assert_eq!(rig.player.current().unwrap().position_now(T + 10_000), 12_500);
}

#[test]
fn every_queue_change_is_persisted() {
    let rig = Rig::new(Queue::default());
    rig.player.add(vec![item("a"), item("b"), item("c")], false, false);
    assert_eq!(rig.saves(), 1);
    rig.player.queue(QueueOp::Move { from: 2, to: 0 });
    assert_eq!(rig.saves(), 2);
    rig.player.queue(QueueOp::Remove { index: 1 });
    assert_eq!(rig.saves(), 3);
    rig.player.queue(QueueOp::Remove { index: 7 });
    assert_eq!(rig.saves(), 3, "nothing changed");
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.saves(), 4);
    let state = rig.player.queue(QueueOp::Clear);
    assert_eq!(rig.saves(), 5);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().items, state.queue);
    assert!(state.queue.is_empty());
}

#[test]
fn pausing_saves_the_position() {
    let rig = playing(&["a"], 0);
    let saves = rig.saves();
    rig.player.report(report("a", ReportedState::Paused, 33_000, T + 23_000));
    assert_eq!(rig.saves(), saves + 1);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 33_000);
    rig.player.report(report("a", ReportedState::Paused, 33_000, T + 23_250));
    assert_eq!(rig.saves(), saves + 1, "one save per pause, not per report");
}

#[test]
fn next_and_previous_walk_the_queue() {
    let rig = playing(&["a", "b"], 0);
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    assert!(!rig.player.act(PlaybackAction::Next, T), "nothing after b");
    assert!(rig.player.act(PlaybackAction::Previous, T));
    assert_eq!(rig.take(), [load("a", true, 0)]);
    assert!(rig.player.act(PlaybackAction::Previous, T), "on the first item");
    assert_eq!(rig.take(), [PlayerCommand::Seek { position_ms: 0 }], "back to its start");
    assert!(!Rig::new(Queue::default()).player.act(PlaybackAction::Play, T), "no item");
}

#[test]
fn play_after_leave_resumes_from_the_same_point() {
    let rig = playing(&["a", "b"], 0);
    rig.at(T + 5_000);
    rig.player.leave();
    rig.take();
    assert!(rig.player.act(PlaybackAction::Play, T + 6_000));
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", true, 15_000)]);
}

#[test]
fn play_turns_the_stored_load_into_play() {
    let rig = playing(&["a", "b"], 0);
    rig.player.leave();
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!(rig.take(), [PlayerCommand::Pause], "out of the mode, Next only stores b");
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", true, 0)]);
}

#[test]
fn the_player_writes_its_author_in_the_own_cell() {
    let cell = OwnCell::default();
    let player = YouTubePlayer::with_own_cell(queue_of(&["a", "b"]), Arc::new(|_| {}), Arc::new(|_: &Queue| {}), cell.clone())
        .with_clock(Arc::new(|| T));
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    player.report(PlayerReport { load_id: 1, author: Some("  Ed Sheeran ".into()), ..report("a", ReportedState::Playing, 0, T) });
    assert_eq!(cell.names().0.as_deref(), Some("Ed Sheeran"));
    player.leave();
    player.hide();
    assert_eq!(cell.names().0.as_deref(), Some("Ed Sheeran"), "leaving and hiding keep it");
    player.report(PlayerReport { load_id: 1, author: Some("Someone else".into()), ..report("b", ReportedState::Playing, 0, T) });
    assert_eq!(cell.names().0.as_deref(), Some("Ed Sheeran"), "an ignored report changes nothing");
}

#[test]
fn commands_and_ops_use_the_wire_names() {
    let wire = serde_json::to_value(load("a", true, 1_500)).unwrap();
    assert_eq!(wire, serde_json::json!({"command": "load", "videoId": "a", "play": true, "startMs": 1_500, "loadId": 0}));
    assert_eq!(serde_json::to_value(PlayerCommand::Seek { position_ms: 3 }).unwrap(), serde_json::json!({"command": "seek", "positionMs": 3}));
    let op: QueueOp = serde_json::from_value(serde_json::json!({"op": "move", "from": 0, "to": 2})).unwrap();
    assert_eq!(op, QueueOp::Move { from: 0, to: 2 });
    // Adding is no queue op: only `YouTubePlayer::add` takes items, from `SearchResult::into_item`.
    let add = serde_json::json!({"op": "add", "items": [], "next": false});
    assert!(serde_json::from_value::<QueueOp>(add).is_err());
    let status = serde_json::to_value(PlayerStatus::Failed { reason: "player-config".into() }).unwrap();
    assert_eq!(status, serde_json::json!({"status": "failed", "reason": "player-config"}));
    let report: PlayerReport =
        serde_json::from_value(serde_json::json!({"videoId": "a", "state": "playing", "positionMs": 1, "positionAtMs": 2})).unwrap();
    assert_eq!(report.state, ReportedState::Playing);
    assert_eq!(serde_json::to_value(ItemSource::Innertube).unwrap(), "innertube");
    assert_eq!(serde_json::to_value(ItemSource::Player).unwrap(), "player");
    assert_eq!(serde_json::to_value(Unplayable::EmbedBlocked).unwrap(), "embed-blocked");
}

#[test]
fn unplayable_follows_the_error_table() {
    assert_eq!(unplayable_for(2), Some(Unplayable::Invalid));
    assert_eq!(unplayable_for(5), Some(Unplayable::Html5));
    assert_eq!(unplayable_for(100), Some(Unplayable::NotFound));
    assert_eq!(unplayable_for(101), Some(Unplayable::EmbedBlocked));
    assert_eq!(unplayable_for(150), Some(Unplayable::EmbedBlocked));
    assert_eq!(unplayable_for(153), None);
}

#[test]
fn each_error_has_one_rule() {
    assert_eq!(error_rule(150, Some("auth")), ErrorRule::Stop("anti-bot".into()), "YouTube's anti-bot screen");
    assert_eq!(error_rule(150, Some(" auth ")), ErrorRule::Stop("anti-bot".into()));
    assert_eq!(error_rule(150, None), ErrorRule::Mark(Unplayable::EmbedBlocked), "a 150 whose code never came (yt-frame.js waited for it)");
    assert_eq!(error_rule(150, Some("other")), ErrorRule::Mark(Unplayable::EmbedBlocked));
    assert_eq!(error_rule(101, Some("auth")), ErrorRule::Mark(Unplayable::EmbedBlocked), "only 150 is the anti-bot screen");
    assert_eq!(error_rule(153, None), ErrorRule::Stop("player-config".into()));
    assert_eq!(error_rule(153, Some("auth")), ErrorRule::Stop("player-config".into()));
    assert_eq!(error_rule(2, None), ErrorRule::Mark(Unplayable::Invalid));
    assert_eq!(error_rule(5, None), ErrorRule::Mark(Unplayable::Html5));
    assert_eq!(error_rule(100, None), ErrorRule::Mark(Unplayable::NotFound));
    assert_eq!(error_rule(7, None), ErrorRule::Stop("player-error-7".into()));
}

#[test]
fn the_anti_bot_screen_stops_without_marking() {
    let rig = playing(&["a", "b", "c"], 0);
    let saves = rig.saves();
    rig.player.report(PlayerReport { error_code: Some("auth".into()), ..failed("a", 150) });
    assert_eq!(rig.take(), [], "no Load: the next video would get the same screen");
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Failed { reason: "anti-bot".into() });
    assert_eq!(state.current, Some(0));
    assert!(state.queue.iter().all(|item| item.unplayable.is_none()), "nothing is marked");
    assert_eq!(rig.saves(), saves, "nothing to save: the queue did not change");
    // The condition passes: playing it again tries it again.
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.take(), [load("a", true, 0)]);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
}

#[test]
fn playing_a_marked_item_on_purpose_clears_its_mark() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 5));
    assert_eq!(rig.player.state().queue[0].unplayable, Some(Unplayable::Html5));
    rig.take();
    let state = rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(state.queue[0].unplayable, None, "an explicit play tries it again");
    assert_eq!(rig.take(), [load("a", true, 0)]);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().items[0].unplayable, None, "and the clear is saved");
    // It fails again: marked again, and the queue goes on.
    rig.player.report(PlayerReport { position_at_ms: T + 100, ..failed("a", 5) });
    assert_eq!(rig.player.state().queue[0].unplayable, Some(Unplayable::Html5));
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn a_marked_item_seen_playing_loses_its_mark() {
    // A marked item loaded without an explicit play (the current one removed, the next one marked).
    let mut queue = queue_of(&["a", "b"]);
    queue.items[1].unplayable = Some(Unplayable::EmbedBlocked);
    let rig = playing_queue(queue, 0);
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.player.state().queue[0].unplayable, Some(Unplayable::EmbedBlocked));
    let saves = rig.saves();
    rig.player.report(report("b", ReportedState::Playing, 0, T + 10));
    assert_eq!(rig.player.state().queue[0].unplayable, None, "it plays, so it is playable");
    assert_eq!(rig.saves(), saves + 1);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().items[0].unplayable, None);
}

#[test]
fn quitting_while_playing_keeps_where_it_was() {
    // Reports up to 60 s, then the app quits (the exit path calls `hide`) half a second later.
    let rig = playing(&["a", "b"], 0);
    for k in 0..=200u64 {
        rig.at(T + k * 250);
        rig.player.report(report("a", ReportedState::Playing, 10_000 + k * 250, T + k * 250));
    }
    rig.at(T + 50_500);
    rig.player.hide();
    let saved = rig.saved.lock().unwrap().last().unwrap().clone();
    assert_eq!((saved.current, saved.position_ms), (Some(0), 60_500));
    // The next start cues it there.
    let next = Rig::new(saved);
    next.player.show();
    next.player.frame_ready(next.player.state().session);
    assert_eq!(next.take(), [PlayerCommand::Show, load("a", false, 60_500)]);
}

#[test]
fn quit_never_waits_for_a_delivery_and_its_save_is_the_last() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    // Another thread is delivering a `Show` that never returns while the app quits (a `Show` may need
    // the very thread that quits); behind it, a save of an older queue.
    let saved = Arc::new(Mutex::new(Vec::<Queue>::new()));
    let (entered_tx, entered) = mpsc::channel::<()>();
    let (release_tx, release) = mpsc::channel::<()>();
    let release = Mutex::new(release);
    let blocking = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (kept, block) = (saved.clone(), blocking.clone());
    let sink: Arc<dyn Fn(PlayerCommand) + Send + Sync> = Arc::new(move |command| {
        if command == PlayerCommand::Show && block.load(Ordering::SeqCst) {
            entered_tx.send(()).unwrap();
            release.lock().unwrap().recv().unwrap();
        }
    });
    let clock = Arc::new(AtomicU64::new(T));
    let now = clock.clone();
    let player = Arc::new(
        YouTubePlayer::with_own_cell(queue_of(&["a", "b"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())), OwnCell::default())
            .with_clock(Arc::new(move || now.load(Ordering::SeqCst))),
    );
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    player.report(PlayerReport { load_id: 1, ..report("a", ReportedState::Playing, 60_000, T) });
    // Leaving the mode saves 60 s; playing `b` from the closed mode shows the window (blocked) and
    // queues the save of the queue at `b`.
    player.leave();
    blocking.store(true, Ordering::SeqCst);
    let showing = {
        let player = player.clone();
        std::thread::spawn(move || {
            player.queue(QueueOp::Play { index: 1 });
        })
    };
    entered.recv().unwrap();
    clock.store(T + 1_000, Ordering::SeqCst);
    let started = Instant::now();
    player.quit();
    let took = started.elapsed();
    assert!(took < Duration::from_millis(500), "quit returned after {took:?}: it never waits for the Show");
    let on_disk = saved.lock().unwrap().last().unwrap().clone();
    assert_eq!((on_disk.current, on_disk.position_ms), (Some(1), 0), "quit's save, the newest queue, is on disk when quit returns");
    let count = saved.lock().unwrap().len();
    // The Show returns: what it had queued (an older save) never overwrites quit's.
    release_tx.send(()).unwrap();
    showing.join().unwrap();
    player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(saved.lock().unwrap().len(), count, "nothing reaches the disk after quit's save");
    player.quit();
    assert_eq!(saved.lock().unwrap().len(), count, "a second quit does nothing");
}

#[test]
fn a_save_made_while_quit_delivers_its_stop_is_never_overwritten_by_an_older_one() {
    use std::sync::mpsc;
    // Quit's own thread delivers its Stop, and the sink has not returned; meanwhile another thread
    // changes the queue (a save, queued behind the Stop). That save must not be followed by an older
    // queue: quit writes the latest state.
    let saved = Arc::new(Mutex::new(Vec::<Queue>::new()));
    let (entered_tx, entered) = mpsc::channel::<()>();
    let (release_tx, release) = mpsc::channel::<()>();
    let release = Mutex::new(release);
    let kept = saved.clone();
    let sink: Arc<dyn Fn(PlayerCommand) + Send + Sync> = Arc::new(move |command| {
        if command == PlayerCommand::Stop {
            entered_tx.send(()).unwrap();
            release.lock().unwrap().recv().unwrap();
        }
    });
    let player = Arc::new(
        YouTubePlayer::with_own_cell(queue_of(&["a", "b"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())), OwnCell::default())
            .with_clock(Arc::new(|| T + 1_000)),
    );
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    player.report(PlayerReport { load_id: 1, ..report("a", ReportedState::Playing, 60_000, T + 1_000) });
    let quitting = { let player = player.clone(); std::thread::spawn(move || player.quit()) };
    entered.recv().unwrap();
    player.queue(QueueOp::Move { from: 0, to: 1 });
    let moved: Vec<String> = player.state().queue.iter().map(|item| item.video_id.clone()).collect();
    assert_eq!(moved, ["b", "a"]);
    release_tx.send(()).unwrap();
    quitting.join().unwrap();
    let saves = saved.lock().unwrap().clone();
    let order = |queue: &Queue| queue.items.iter().map(|item| item.video_id.clone()).collect::<Vec<_>>();
    assert_eq!(order(saves.last().unwrap()), moved, "the last save on disk has the move");
    let first_moved = saves.iter().position(|queue| order(queue) == moved).unwrap();
    assert!(saves[first_moved..].iter().all(|queue| order(queue) == moved), "no older queue after the newer one: {saves:?}");
    assert_eq!(saves.last().unwrap().position_ms, 60_000, "and where the video was");
}

#[test]
fn quit_saves_where_the_video_was_while_another_thread_delivers() {
    use std::sync::mpsc;
    let saved = Arc::new(Mutex::new(Vec::<Queue>::new()));
    let (entered_tx, entered) = mpsc::channel::<()>();
    let (release_tx, release) = mpsc::channel::<()>();
    let release = Mutex::new(release);
    let kept = saved.clone();
    let sink: Arc<dyn Fn(PlayerCommand) + Send + Sync> = Arc::new(move |command| {
        if matches!(command, PlayerCommand::Seek { .. }) {
            entered_tx.send(()).unwrap();
            release.lock().unwrap().recv().unwrap();
        }
    });
    let player = Arc::new(
        YouTubePlayer::with_own_cell(queue_of(&["a"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())), OwnCell::default())
            .with_clock(Arc::new(|| T + 1_000)),
    );
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    player.report(PlayerReport { load_id: 1, ..report("a", ReportedState::Playing, 60_000, T + 1_000) });
    // Another thread is delivering a Seek, and its sink has not returned.
    let seeking = { let player = player.clone(); std::thread::spawn(move || player.act(PlaybackAction::Seek(70_000), T)) };
    entered.recv().unwrap();
    player.quit();
    assert_eq!(saved.lock().unwrap().last().unwrap().position_ms, 70_000, "where it was asked to be, on disk when quit returns");
    release_tx.send(()).unwrap();
    seeking.join().unwrap();
    assert_eq!(saved.lock().unwrap().last().unwrap().position_ms, 70_000, "and still the last save");
}

#[test]
fn the_position_is_saved_while_playing_and_never_while_paused() {
    let rig = playing(&["a"], 0);
    let start = rig.saves();
    // 25 s of PLAYING reports every 250 ms: a save at 10 s and at 20 s.
    for k in 1..=100u64 {
        rig.at(T + k * 250);
        rig.player.report(report("a", ReportedState::Playing, 10_000 + k * 250, T + k * 250));
    }
    let saved = rig.saved.lock().unwrap()[start..].iter().map(|q| q.position_ms).collect::<Vec<_>>();
    assert_eq!(saved, [20_000, 30_000], "one save per PLAYING_SAVE_MS ({PLAYING_SAVE_MS} ms)");
    // Paused for 30 s: the pause saves once, the reports after it never.
    rig.player.report(report("a", ReportedState::Paused, 35_000, T + 25_250));
    let paused = rig.saves();
    for k in 1..=120u64 {
        rig.at(T + 25_250 + k * 250);
        rig.player.report(report("a", ReportedState::Paused, 35_000, T + 25_250 + k * 250));
    }
    assert_eq!(rig.saves(), paused, "no save while paused");
    // Idle (hidden): no reports are taken, nothing is saved.
    rig.player.hide();
    let hidden = rig.saves();
    for k in 1..=60u64 {
        rig.at(T + 60_000 + k * 250);
        rig.player.report(report("a", ReportedState::Playing, 40_000, T + 60_000 + k * 250));
    }
    assert_eq!(rig.saves(), hidden, "no save while idle");
}

#[test]
fn the_clock_runs_at_the_playback_rate() {
    let rig = playing(&["a"], 0);
    rig.player.report(PlayerReport { rate_permille: Some(2_000), ..report("a", ReportedState::Playing, 20_000, T + 1_000) });
    let np = rig.player.current().unwrap();
    assert_eq!(np.rate_permille, Some(2_000));
    assert_eq!(np.position_now(T + 1_250), 20_500, "2× between reports: 250 ms of wall clock is 500 ms of video");
    // Leaving freezes it at the same rate.
    rig.at(T + 1_500);
    rig.player.leave();
    assert_eq!(rig.player.current().unwrap().position_ms, 21_000);
    // A rate of 0 (never sent by the page) is 1×, never a clock that stands.
    let rig = playing(&["a"], 0);
    rig.player.report(PlayerReport { rate_permille: Some(0), ..report("a", ReportedState::Playing, 20_000, T + 1_000) });
    assert_eq!(rig.player.current().unwrap().position_now(T + 1_250), 20_250);
}

#[test]
fn the_own_cell_takes_the_loading_items_channel() {
    let cell = OwnCell::default();
    let mut queue = queue_of(&["a", "b"]);
    queue.items[0].channel = Some("Linea Records".into());
    queue.items[1].channel = Some("Olivia Rodrigo".into());
    let player = YouTubePlayer::with_own_cell(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {}), cell.clone()).with_clock(Arc::new(|| T));
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    assert!(cell.matches("Linea Records"), "the Load is out: the item's channel, before any report");
    player.report(PlayerReport { load_id: 1, author: Some("EdSheeranVEVO".into()), ..report("a", ReportedState::Playing, 0, T) });
    assert!(cell.matches("EdSheeranVEVO"));
    assert!(cell.matches("Ed Sheeran"), "the reported author, read as a channel name");
    assert!(!cell.matches("Linea Records"), "once a report names the author, the search's names go");
    // The next video, on another channel: while it buffers, both sessions are the webview's own.
    player.queue(QueueOp::Play { index: 1 });
    assert!(cell.matches("EdSheeranVEVO"), "the previous video's session, lingering");
    assert!(cell.matches("Olivia Rodrigo"), "the new video's session, before its first report");
    assert!(!cell.matches("Linea Records"), "the previous item's channel goes with its load");
    assert!(!cell.matches("Someone else") && !cell.matches("  "));
}

#[test]
fn the_own_cell_takes_every_artist_a_byline_names_until_the_first_report() {
    // YouTube Music's byline "A & B" is the item's channel; the webview's session names the uploader's
    // channel, "A - Topic". Before the first report, each artist the byline names is the webview's.
    let cell = OwnCell::default();
    let mut queue = queue_of(&["a"]);
    queue.items[0].channel = Some("Artist A & Artist B".into());
    queue.items[0].artists = vec!["Artist A".into(), "Artist B".into()];
    let player = YouTubePlayer::with_own_cell(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {}), cell.clone()).with_clock(Arc::new(|| T));
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    assert!(cell.matches("Artist A - Topic"), "the first artist's Topic channel, before any report");
    assert!(cell.matches("ArtistBVEVO") && cell.matches("Artist A & Artist B"));
    assert!(!cell.matches("Artist") && !cell.matches("Artist C - Topic"));
    // The report names the author: that is the session's name now, and the byline's go.
    player.report(PlayerReport { load_id: 1, author: Some("Artist A - Topic".into()), ..report("a", ReportedState::Playing, 0, T) });
    assert!(cell.matches("Artist A - Topic") && cell.matches("Artist A"));
    assert!(!cell.matches("Artist B") && !cell.matches("Artist A & Artist B"));
}

#[test]
fn the_own_cell_reads_both_sides_as_channel_names() {
    // The search names the artist; the webview's session may name the VEVO channel (seen on MPRIS),
    // and the other way round: one rule for both sides (`channel_key`, from track_normalization).
    let cell = OwnCell::default();
    let mut queue = queue_of(&["a"]);
    queue.items[0].channel = Some("Olivia Rodrigo".into());
    let player = YouTubePlayer::with_own_cell(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {}), cell.clone()).with_clock(Arc::new(|| T));
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    assert!(cell.matches("OliviaRodrigoVEVO"), "before any report: the item's channel against the session's VEVO name");
    assert!(cell.matches("Olivia Rodrigo - Topic") && cell.matches("olivia rodrigo") && cell.matches(" Olivia Rodrigo "));
    assert!(!cell.matches("Olivia") && !cell.matches("Olivia Rodrigo Fans") && !cell.matches("VEVO"));
    let reported = OwnCell::default();
    reported.set("OliviaRodrigoVEVO");
    assert!(reported.matches("Olivia Rodrigo"), "a VEVO author against the artist's name");
    assert_eq!(channel_key("OliviaRodrigoVEVO"), channel_key("Olivia Rodrigo"));
    assert_eq!(channel_key("VEVO"), "vevo", "a name that is only the suffix keeps it");
}

#[test]
fn a_failure_stays_until_the_next_load_or_a_playing_report() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    rig.player.report(report("a", ReportedState::Unstarted, 0, T + 250));
    rig.player.report(report("a", ReportedState::Cued, 0, T + 500));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-config".into() });
    let np = rig.player.current().unwrap();
    assert!(!np.playing, "a failed item has no running clock");
    assert_eq!(np.position_now(T + 60_000), 10_000);
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.player.state().status, PlayerStatus::Loading, "a new Load ends the failure");
    rig.player.report(failed("a", 7));
    rig.player.report(report("a", ReportedState::Paused, 0, T + 600));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-error-7".into() });
    assert_eq!(rig.player.state().queue[0].unplayable, None, "an unknown code never marks the video");
    // The person presses YouTube's own play in the frame, and it plays: PLAYING disproves the failure.
    rig.player.report(report("a", ReportedState::Playing, 0, T + 750));
    assert_eq!(rig.player.state().status, PlayerStatus::Playing);
    rig.player.report(failed("a", 7));
    rig.player.frame_ready(rig.player.state().session);
    rig.player.leave();
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading, "the frame's Load ends it too");
}

#[test]
fn a_load_that_plays_after_the_anti_bot_limit_is_playing() {
    // A load at −1 past `UNSTARTED_LIMIT_MS` (a freeze, or an ad that holds −1) that then plays: the
    // failure was wrong, and the clock is the player's again, with nothing marked.
    let rig = loading_b();
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    rig.at(at + 2_000);
    rig.player.report(report("b", ReportedState::Playing, 500, at + 2_000));
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Playing);
    assert!(state.queue.iter().all(|item| item.unplayable.is_none()), "nothing is marked");
    let np = rig.player.current().unwrap();
    assert!(np.playing, "the clock runs");
    assert_eq!(np.position_now(at + 3_000), 1_500);
    assert_eq!(rig.take(), [], "in sight: nothing to pause");
}

#[test]
fn a_failure_ends_while_minimized_as_in_sight() {
    // A failed video may still start (a late start): it plays minimized, and the failure is over.
    let rig = loading_b();
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    rig.player.set_window(true, true);
    rig.at(at + 2_000);
    rig.player.report(report("b", ReportedState::Playing, 0, at + 2_000));
    assert_eq!(rig.take(), [], "nothing pauses it");
    assert_eq!(rig.player.state().status, PlayerStatus::Playing);
}

#[test]
fn a_stale_report_never_skips_a_repeated_video() {
    let rig = playing(&["x", "x", "y"], 0);
    rig.at(T + 1_000);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("x", true, 0)]);
    rig.player.report(PlayerReport { load_id: 1, ..report("x", ReportedState::Ended, 200_000, T + 900) });
    assert_eq!(rig.take(), [], "read before the second copy's Load: about the first copy");
    assert_eq!(rig.player.state().current, Some(1));
    rig.player.report(report("x", ReportedState::Playing, 0, T + 1_200));
    assert_eq!(rig.player.current().unwrap().position_ms, 0);
}

#[test]
fn a_playing_report_while_minimized_is_never_paused() {
    let rig = playing(&["a"], 0);
    rig.player.set_window(true, true);
    rig.player.report(report("a", ReportedState::Playing, 11_000, T + 1_000));
    rig.player.set_window(true, false);
    rig.player.report(report("a", ReportedState::Playing, 12_000, T + 2_000));
    assert_eq!(rig.take(), []);
    assert_eq!(rig.player.current().unwrap().position_now(T + 3_000), 13_000);
}

#[test]
fn a_seek_while_cued_is_saved() {
    let queue = Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) };
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(report("b", ReportedState::Cued, 42_000, T));
    let saves = rig.saves();
    rig.player.report(report("b", ReportedState::Cued, 90_000, T + 1_000));
    assert_eq!(rig.saves(), saves + 1);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 90_000);
    rig.player.report(report("b", ReportedState::Paused, 90_000, T + 1_250));
    rig.player.report(report("b", ReportedState::Cued, 90_000, T + 1_500));
    assert_eq!(rig.saves(), saves + 1, "the same position: nothing new to save");
}

#[test]
fn next_while_closed_keeps_a_paused_clock() {
    let rig = playing(&["a", "b"], 0);
    rig.player.leave();
    assert!(rig.player.act(PlaybackAction::Next, T));
    let np = rig.player.current().expect("the player keeps the clock it held");
    assert_eq!(np.video_id.as_deref(), Some("b"));
    assert!(!np.playing);
    assert_eq!(np.position_ms, 0);
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Paused, "no Loading without a frame");
    assert!(!state.shown);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", false, 0)]);
}

#[test]
fn previous_on_the_first_item_while_closed_rewinds_the_saved_position() {
    let rig = playing(&["a"], 0);
    rig.at(T + 5_000);
    rig.player.leave();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 15_000);
    assert!(rig.player.act(PlaybackAction::Previous, T + 6_000));
    assert_eq!(rig.take(), [PlayerCommand::Pause], "no frame to seek");
    assert_eq!(rig.player.current().unwrap().position_ms, 0);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 0);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", false, 0)]);
}

#[test]
fn a_sink_that_calls_back_keeps_the_order() {
    // A pause that reaches the player from inside the sink, while it delivers a `Load`: what the pause
    // decided goes after everything the `Load`'s own step decided (here, its save).
    let effects = Arc::new(Mutex::new(Vec::new()));
    let me: Arc<OnceLock<Weak<YouTubePlayer>>> = Arc::new(OnceLock::new());
    let (sent, kept, slot) = (effects.clone(), effects.clone(), me.clone());
    let sink = Arc::new(move |command: PlayerCommand| {
        let loads = matches!(command, PlayerCommand::Load { .. });
        sent.lock().unwrap().push(format!("{command:?}").split([' ', '{']).next().unwrap().to_string());
        if let Some(player) = slot.get().and_then(Weak::upgrade).filter(|_| loads) {
            player.act(PlaybackAction::Pause, T);
        }
    });
    let persist = Arc::new(move |_: &Queue| kept.lock().unwrap().push("save".to_string()));
    let player = Arc::new(YouTubePlayer::with_own_cell(queue_of(&["a"]), sink, persist, OwnCell::default()).with_clock(Arc::new(|| T)));
    player.show();
    player.frame_ready(player.state().session);
    me.set(Arc::downgrade(&player)).ok();
    effects.lock().unwrap().clear();
    player.queue(QueueOp::Play { index: 0 });
    assert_eq!(*effects.lock().unwrap(), ["Load", "save", "Pause"]);
}

#[test]
fn a_cued_report_at_zero_keeps_the_restored_position() {
    let queue = Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) };
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    // The player reads 0 while cued: the cue's start is where the video is.
    rig.player.report(report("b", ReportedState::Cued, 0, T));
    assert_eq!(rig.saved.lock().unwrap().last().map(|q| q.position_ms), Some(42_000), "the saved position stays");
    let np = rig.player.current().unwrap();
    assert_eq!((np.position_ms, np.playing), (42_000, false), "the clock is where the video was cued");
    // Once it plays, the player's own reading counts again.
    rig.player.report(report("b", ReportedState::Playing, 42_250, T + 250));
    rig.player.report(report("b", ReportedState::Paused, 50_000, T + 8_000));
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 50_000);
}

#[test]
fn a_cued_zero_after_a_seek_is_saved() {
    let queue = Queue { current: Some(0), position_ms: 42_000, ..queue_of(&["a"]) };
    let rig = Rig::new(queue);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(report("a", ReportedState::Cued, 0, T));
    rig.take();
    // Previous on the first item rewinds: a seek to 0, after which a 0 is real.
    assert!(rig.player.act(PlaybackAction::Previous, T));
    assert_eq!(rig.take(), [PlayerCommand::Seek { position_ms: 0 }]);
    rig.player.report(report("a", ReportedState::Cued, 0, T + 500));
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 0);
    assert_eq!(rig.player.current().unwrap().position_ms, 0);
}

#[test]
fn a_reopen_reading_while_hidden_never_plays() {
    let rig = playing(&["a"], 0);
    rig.player.hide();
    rig.take();
    // A watch tick that read the window before the OS hid it.
    rig.player.set_window(true, false);
    assert_eq!(rig.take(), [], "nothing reaches the frame");
    let state = rig.player.state();
    assert!(!state.shown && !state.visible);
    assert!(rig.player.current().is_none(), "the clock went back to the system");
}

/// Hidden and reopened within one state tick, the page never sees the mode close and keeps the old
/// frame: the reopen is a new stay, so only a frame framed for it may take the `Load`, never the old
/// one (whose player was stopped), and the `Load` waits for the new frame.
#[test]
fn a_ready_from_an_earlier_stay_is_ignored() {
    let rig = playing(&["a"], 0);
    let first = rig.player.state().session;
    rig.player.hide();
    rig.player.queue(QueueOp::Play { index: 0 });
    let second = rig.player.state().session;
    assert_eq!(second, first + 1, "reopening a closed mode is a new stay");
    rig.take();
    rig.player.frame_ready(first);
    assert_eq!(rig.take(), [], "the old frame gets nothing");
    assert!(!rig.player.state().frame_ready);
    rig.player.frame_ready(second);
    assert_eq!(rig.take(), [load("a", true, 0)]);
    // Opening an open mode is the same stay.
    rig.player.show();
    assert_eq!(rig.player.state().session, second);
}

#[test]
fn a_zero_read_before_the_cue_keeps_the_restored_position() {
    let restored = || {
        let rig = Rig::new(Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) });
        rig.player.show();
        rig.player.frame_ready(rig.player.state().session);
        rig
    };
    // The timer reads the new video still unstarted at 0, then the cue lands.
    let rig = restored();
    rig.player.report(report("b", ReportedState::Unstarted, 0, T));
    rig.player.report(report("b", ReportedState::Cued, 0, T + 250));
    assert_eq!(rig.saved.lock().unwrap().last().map(|q| q.position_ms), Some(42_000));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000);
    // Leaving the mode in between freezes the cued position, not the 0.
    let rig = restored();
    rig.player.report(report("b", ReportedState::Unstarted, 0, T));
    rig.player.leave();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 42_000);
    // Play on the cued video may buffer at 0 for a moment.
    let rig = restored();
    rig.player.report(report("b", ReportedState::Cued, 0, T));
    rig.player.report(report("b", ReportedState::Buffering, 0, T + 250));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000);
    rig.player.report(report("b", ReportedState::Playing, 42_100, T + 500));
    rig.player.report(report("b", ReportedState::Paused, 0, T + 600));
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 0, "once it played, a 0 is real");
}

/// A restored queue at 42 s on `b`, the mode closed, the frame not up.
fn restored_at_42s() -> Rig {
    Rig::new(Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) })
}

#[test]
fn a_zero_read_before_a_resumed_play_keeps_the_position() {
    let rig = restored_at_42s();
    assert!(rig.player.act(PlaybackAction::Play, T), "play before the frame opens the mode");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", true, 42_000)]);
    rig.player.report(report("b", ReportedState::Unstarted, 0, T));
    rig.player.report(report("b", ReportedState::Buffering, 0, T + 250));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000);
    rig.player.leave();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 42_000);
}

#[test]
fn a_zero_read_after_a_flipped_pending_cue_keeps_the_position() {
    let rig = restored_at_42s();
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert!(rig.player.act(PlaybackAction::Pause, T)); // the waiting Load becomes a cue
    assert!(rig.player.act(PlaybackAction::Play, T), "play flips the waiting cue back to play");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", true, 42_000)]);
    rig.player.report(report("b", ReportedState::Unstarted, 0, T));
    rig.player.report(report("b", ReportedState::Buffering, 0, T + 250));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000);
    rig.player.leave();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 42_000);
}

#[test]
fn adding_and_playing_a_result_is_one_step() {
    let rig = playing(&["a", "b"], 0);
    let saves = rig.saves();
    let state = rig.player.add(vec![item("x")], true, true);
    assert_eq!(rig.take(), [load("x", true, 0)], "the added item plays, nothing else loads");
    let ids: Vec<_> = state.queue.iter().map(|i| i.video_id.as_str()).collect();
    assert_eq!(ids, ["a", "x", "b"]);
    assert_eq!(state.current, Some(1));
    assert_eq!(rig.saves(), saves + 1, "one step, one save");
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().current, Some(1), "saved with the new item current");
    // Appended to the end, the end plays.
    let state = rig.player.add(vec![item("y")], false, true);
    assert_eq!(state.current, Some(3));
    assert_eq!(rig.take(), [load("y", true, 0)]);
    // Without play it only adds.
    let state = rig.player.add(vec![item("z")], false, false);
    assert_eq!(state.current, Some(3));
    assert_eq!(rig.take(), []);
}

#[test]
fn adding_and_playing_with_the_mode_closed_opens_it() {
    let rig = Rig::new(Queue::default());
    let state = rig.player.add(vec![item("x")], true, true);
    assert_eq!(state.current, Some(0));
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("x", true, 0)]);
    assert!(rig.player.add(Vec::new(), true, true).queue.len() == 1, "nothing to add plays nothing");
    assert_eq!(rig.take(), []);
}

#[test]
fn adding_without_playing_with_the_mode_closed_only_adds() {
    // The regular window's ＋ (`player_add` with `play: false`): the result joins the queue and is saved,
    // and nothing else happens: the mode stays closed, nothing loads or plays, the status stays.
    let rig = Rig::new(Queue::default());
    let state = rig.player.add(vec![item("x")], false, false);
    assert_eq!(rig.take(), [], "no Show, no Load");
    assert!(!state.shown && !state.visible);
    assert_eq!(state.status, PlayerStatus::Idle);
    assert_eq!(state.current, None, "nothing becomes current");
    assert_eq!(state.queue.len(), 1);
    assert_eq!(rig.saves(), 1, "saved, so the queue the mode opens with has it");

    // A queue restored with a current item, and a mode left after playing: the same.
    let rig = playing(&["a", "b"], 1);
    rig.player.leave();
    rig.take();
    let before = rig.player.state();
    let saves = rig.saves();
    let state = rig.player.add(vec![item("x")], false, false);
    assert_eq!(rig.take(), [], "no Show, no Load, no Play");
    assert!(!state.shown);
    assert_eq!(state.status, before.status, "paused when it left, paused still");
    assert_eq!(state.current, Some(1), "the current item stays");
    let ids: Vec<_> = state.queue.iter().map(|i| i.video_id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "x"], "appended at the end");
    assert_eq!(rig.saves(), saves + 1);
    // Opening the mode afterwards cues the current item, as always: the added one waits in "Up next".
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", false, 10_000)]);
}

#[test]
fn a_playing_report_that_does_not_move_holds_the_clock() {
    // An ad (or a stall) that reports PLAYING with the content's time frozen: two reports a snapshot
    // apart at the same position say the content is not moving, and the clock holds there instead of
    // running a report's worth ahead and snapping back at every report.
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 250));
    let np = rig.player.current().unwrap();
    assert!(!np.playing, "the content is not moving");
    assert_eq!(np.position_now(T + 5_000), 10_000);
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 500));
    assert_eq!(rig.player.current().unwrap().position_now(T + 5_000), 10_000, "still held");
    assert_eq!(rig.player.state().status, PlayerStatus::Playing, "the player itself still says playing");
    // Leaving the mode while held freezes the clock where the content stands, not a report's worth on.
    let held = Rig::new(queue_of(&["a"]));
    held.player.show();
    held.player.frame_ready(held.player.state().session);
    held.player.queue(QueueOp::Play { index: 0 });
    held.player.report(report("a", ReportedState::Playing, 0, T));
    held.player.report(report("a", ReportedState::Playing, 0, T + 250));
    held.at(T + 2_000);
    held.player.leave();
    assert_eq!(held.player.current().unwrap().position_now(T + 9_000), 0);
    // The content moves again: the clock runs from the report that shows it.
    rig.player.report(report("a", ReportedState::Playing, 10_100, T + 600));
    let np = rig.player.current().unwrap();
    assert!(np.playing);
    assert_eq!(np.position_now(T + 1_600), 11_100);
}

#[test]
fn two_snapshots_taken_together_are_not_a_stall() {
    // A state change's snapshot and the interval's can be taken a few ms apart, at the same position.
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 20));
    assert!(rig.player.current().unwrap().playing);
    // Nor is the same position in another video, or after a pause.
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Paused, 10_000, T + 250));
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 500));
    assert!(rig.player.current().unwrap().playing, "a play from a pause starts where it stood");
}

#[test]
fn each_load_has_its_own_id() {
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.last_load_id(), 1);
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.last_load_id(), 2);
    // A Load that waited for the frame gets its id when it reaches it.
    rig.player.leave();
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.last_load_id(), 3);
}

#[test]
fn a_late_error_of_the_previous_load_never_marks_the_new_item() {
    let rig = playing(&["a", "b", "c"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    let (first, second) = (rig.last_load_id() - 1, rig.last_load_id());
    rig.take();
    // `a`'s error arrives after `b`'s Load: the frame tags it with `a`'s load. Here it names `b` (the
    // id is checked apart): the tag alone drops it.
    rig.player.report(PlayerReport { load_id: first, position_at_ms: T + 100, ..failed("b", 150) });
    assert_eq!(rig.take(), [], "no advance");
    let state = rig.player.state();
    assert_eq!((state.current, state.status.clone(), state.queue[1].unplayable), (Some(1), PlayerStatus::Loading, None));
    // `b`'s own error marks it and the queue goes on.
    rig.player.report(PlayerReport { load_id: second, position_at_ms: T + 200, ..failed("b", 150) });
    assert_eq!(rig.player.state().queue[1].unplayable, Some(Unplayable::EmbedBlocked));
    assert_eq!(rig.take(), [load("c", true, 0)]);
}

#[test]
fn a_late_error_never_marks_the_same_video_played_again() {
    // The same video twice in a row: only the tag tells the loads apart. The frame gives a late error
    // the previous load's tag when the player said nothing since the new load (`yt-frame.js`,
    // `heardSinceLoad`; its test `an_error_is_tagged_with_the_load_whose_video_the_data_names`).
    let rig = playing(&["x", "x", "y"], 0);
    rig.at(T + 1_000);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("x", true, 0)]);
    rig.player.report(PlayerReport { load_id: 1, position_at_ms: T + 1_100, ..failed("x", 101) });
    assert_eq!(rig.take(), []);
    assert_eq!(rig.player.state().queue[1].unplayable, None);
}

/// `b` loaded at `T + 1_000`, from a queue where `a` played.
fn loading_b() -> Rig {
    let rig = playing(&["a", "b", "c"], 0);
    rig.at(T + 1_000);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.take();
    rig
}

#[test]
fn an_engine_that_gives_up_is_the_only_one_to_say_that_a_song_does_not_start() {
    // A slow song buffers past the limit, and then the page puts it at −1 for a moment, as it asks for it again.
    let mut rig = loading_b();
    rig.player.player = rig.player.player.that_gives_up();
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    for (at, state, status) in [(at - 500, ReportedState::Buffering, PlayerStatus::Buffering), (at + 250, ReportedState::Unstarted, PlayerStatus::Loading), (at + 500, ReportedState::Playing, PlayerStatus::Playing)] {
        rig.at(at);
        rig.player.report(report("b", state, 0, at));
        assert_eq!(rig.player.state().status, status);
    }
}

#[test]
fn an_engine_whose_session_says_whose_it_is_tells_the_readers_no_names() {
    let cell = OwnCell::default();
    let player = YouTubePlayer::with_own_cell(queue_of(&["a"]), Arc::new(|_| {}), Arc::new(|_: &Queue| {}), cell.clone()).that_gives_up();
    player.show();
    player.frame_ready(player.state().session);
    player.queue(QueueOp::Play { index: 0 });
    player.report(PlayerReport { load_id: 1, author: Some("Queen".into()), ..report("a", ReportedState::Playing, 0, T) });
    assert_eq!(cell.names(), (None, vec![]), "another app may play the same artist");
}

#[test]
fn a_load_that_stays_unstarted_is_the_anti_bot_screen() {
    // Its second form: −1 and no error. Reports every 250 ms, as the frame sends them.
    let rig = loading_b();
    let mut at = T + 1_000;
    while at < T + 1_000 + UNSTARTED_LIMIT_MS {
        rig.at(at);
        rig.player.report(report("b", ReportedState::Unstarted, 0, at));
        assert_eq!(rig.player.state().status, PlayerStatus::Loading, "{} ms after the Load", at - T - 1_000);
        at += 250;
    }
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Failed { reason: "anti-bot".into() }, "{UNSTARTED_LIMIT_MS} ms after the Load");
    assert_eq!((state.current, rig.take()), (Some(1), vec![]), "it stops where it is, like the first form");
    assert!(state.queue.iter().all(|item| item.unplayable.is_none()), "nothing is marked");
    // Playing it again tries again, with a new limit.
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [load("b", true, 0)]);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at + 250));
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
}

#[test]
fn a_pause_during_a_load_ends_the_unstarted_count_and_a_minimize_does_not() {
    let stuck_from = |rig: &Rig, from: u64, until: u64| {
        let mut at = from;
        while at <= until {
            rig.at(at);
            rig.player.report(report("b", ReportedState::Unstarted, 0, at));
            at += 250;
        }
    };
    // Minimized, the load still has to play: one that stays at −1 is the anti-bot screen there too.
    let rig = loading_b();
    rig.player.set_window(true, true);
    stuck_from(&rig, T + 1_250, T + 750 + UNSTARTED_LIMIT_MS);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    stuck_from(&rig, T + 1_000 + UNSTARTED_LIMIT_MS, T + 1_000 + UNSTARTED_LIMIT_MS);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    // A load that starts while minimized counts from its own `Load`.
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    stuck_from(&rig, T + UNSTARTED_LIMIT_MS, T + UNSTARTED_LIMIT_MS);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    // Paused, no play is wanted: staying at −1 is not the screen, until the person plays again.
    let rig = loading_b();
    assert!(rig.player.act(PlaybackAction::Pause, T + 2_000));
    let played_at = T + 1_000 + 3 * UNSTARTED_LIMIT_MS;
    stuck_from(&rig, T + 2_250, played_at);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    rig.at(played_at);
    assert!(rig.player.act(PlaybackAction::Play, played_at));
    stuck_from(&rig, played_at + UNSTARTED_LIMIT_MS - 1, played_at + UNSTARTED_LIMIT_MS - 1);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    stuck_from(&rig, played_at + UNSTARTED_LIMIT_MS, played_at + UNSTARTED_LIMIT_MS);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
}

#[test]
fn a_cue_never_counts_until_it_is_played() {
    // A cued load (no play wanted) that the screen keeps at −1: the count starts only with a play.
    let rig = Rig::new(Queue { current: Some(1), position_ms: 0, ..queue_of(&["a", "b"]) });
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", false, 0)]);
    let at = T + 2 * UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert!(!matches!(rig.player.state().status, PlayerStatus::Failed { .. }), "cued: no play wanted");
    // Played: the count runs from the play.
    assert!(rig.player.act(PlaybackAction::Play, at));
    assert_eq!(rig.take(), [PlayerCommand::Play]);
    rig.at(at + UNSTARTED_LIMIT_MS);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at + UNSTARTED_LIMIT_MS));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
}

#[test]
fn play_after_a_failure_loads_the_item_again() {
    // A failure ignores every report until the next Load, so a bare Play would leave the clock dead
    // while the video plays: an explicit play after a failure loads the item again.
    let rig = loading_b();
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    rig.take();
    assert!(rig.player.act(PlaybackAction::Play, at + 500));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    rig.at(at + 900);
    rig.player.report(report("b", ReportedState::Playing, 100, at + 900));
    assert_eq!(rig.player.state().status, PlayerStatus::Playing, "the clock is the player's again");
}

#[test]
fn buffering_back_to_unstarted_still_counts_as_unstarted() {
    // The first form's sequence (3, then −1) without its error.
    let rig = loading_b();
    rig.at(T + 1_050);
    rig.player.report(report("b", ReportedState::Buffering, 0, T + 1_050));
    rig.at(T + 1_200);
    rig.player.report(report("b", ReportedState::Unstarted, 0, T + 1_200));
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
}

#[test]
fn a_slow_load_or_a_cue_is_never_the_anti_bot_screen() {
    // Buffering for long (the Mac's 7.2 s, and more) is a slow start, not the screen.
    let rig = loading_b();
    for k in 0..=(3 * UNSTARTED_LIMIT_MS / 250) {
        let at = T + 1_000 + k * 250;
        rig.at(at);
        rig.player.report(report("b", ReportedState::Buffering, 0, at));
    }
    assert_eq!(rig.player.state().status, PlayerStatus::Buffering);
    // A load that started (here cued) and reads −1 later (a stop) is not either.
    let rig = loading_b();
    rig.at(T + 1_100);
    rig.player.report(report("b", ReportedState::Cued, 0, T + 1_100));
    let at = T + 1_000 + 2 * UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
}

#[test]
fn loading_says_whether_the_load_will_play() {
    let loading = |rig: &Rig| {
        let state = rig.player.state();
        (state.status, state.loading_plays)
    };
    // A play: the `Load` waiting for the frame, then sent once it is up, until the video plays.
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true), "the frame is coming up");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", true, 0)]);
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));
    rig.player.report(report("a", ReportedState::Playing, 0, T));
    assert_eq!(loading(&rig), (PlayerStatus::Playing, false), "only while loading");

    // A cue: the queue restored when the mode opens loads without playing; a play asked for meanwhile
    // makes it a play.
    let rig = restored_at_42s();
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", false, 42_000)]);
    assert_eq!(loading(&rig), (PlayerStatus::Loading, false));
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));

    // A minimize while a play loads changes nothing, waiting or sent.
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.set_window(true, true);
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));

    // A pause pressed while the frame comes up holds: the waiting Load becomes a cue, the transport shows
    // ▶, and the frame cues the item once it is ready instead of playing it.
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));
    assert!(rig.player.act(PlaybackAction::Pause, T));
    assert_eq!(loading(&rig), (PlayerStatus::Loading, false), "the pause is not dropped");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", false, 0)], "cued, not played");
    assert_eq!(loading(&rig), (PlayerStatus::Loading, false));
    // A play asked for after it plays again.
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true));

    // A seek while the frame comes up keeps the play.
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert!(rig.player.act(PlaybackAction::Seek(5_000), T));
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true), "a seek is no pause");
}

// The automatic part of the queue, the radio that fills it, the run of songs that do not play, and ads.

/// A queue of `ids` whose last `automatic` are automatic, `current` playing or left there.
fn queue_with(ids: &[&str], automatic: usize, current: Option<usize>) -> Queue {
    Queue { automatic, current, ..queue_of(ids) }
}

/// That queue open, with its item `index` playing at 10 s; commands drained.
fn playing_with(ids: &[&str], automatic: usize, index: usize) -> Rig {
    playing_queue(queue_with(ids, automatic, None), index)
}

fn items(ids: &[&str]) -> Vec<QueueItem> {
    ids.iter().map(|id| item(id)).collect()
}

fn order(queue: &[QueueItem]) -> String {
    queue.iter().map(|item| item.video_id.as_str()).collect::<Vec<_>>().join(" ")
}

/// The queue as `chosen | automatic`, the current one in brackets.
fn drawn(state: &PlayerState) -> String {
    let start = state.queue.len() - state.automatic;
    let mut text = String::new();
    for (index, item) in state.queue.iter().enumerate() {
        if index == start {
            text.push_str("| ");
        }
        text.push_str(&if state.current == Some(index) { format!("[{}] ", item.video_id) } else { format!("{} ", item.video_id) });
    }
    text.trim_end().to_string()
}

#[test]
fn an_added_song_waits_before_the_automatic_ones() {
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    assert_eq!(drawn(&rig.player.add(items(&["c"]), false, false)), "[a] b c | x y");
    assert_eq!(drawn(&rig.player.add(items(&["d", "e"]), true, false)), "[a] d e b c | x y", "next goes right after the current one");
    // With nothing current, the same places.
    let rig = Rig::new(queue_with(&["a", "x"], 1, None));
    assert_eq!(drawn(&rig.player.add(items(&["b"]), false, false)), "a b | x");
    assert_eq!(drawn(&rig.player.add(items(&["c"]), true, false)), "c a b | x");
}

#[test]
fn choosing_a_song_replaces_the_automatic_ones_that_wait() {
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    assert_eq!(drawn(&rig.player.add(items(&["c"]), true, true)), "a [c] b");
    assert_eq!(rig.take(), [load("c", true, 0)]);
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    assert_eq!(drawn(&rig.player.add(items(&["c"]), false, true)), "a b [c]");
    assert_eq!(rig.take(), [load("c", true, 0)]);
    // An automatic song that already plays is not waiting: it stays.
    let rig = playing_with(&["a", "x", "y", "z"], 3, 1);
    assert_eq!(drawn(&rig.player.add(items(&["c"]), true, true)), "a x [c]");
}

#[test]
fn a_list_plays_from_its_first_song_with_the_others_next() {
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    let saves = rig.saves();
    assert_eq!(drawn(&rig.player.play_all(items(&["1", "2", "3"]))), "a [1] 2 3 b");
    assert_eq!(rig.take(), [load("1", true, 0)]);
    assert_eq!(rig.saves(), saves + 1);
    // An empty list changes nothing, the automatic ones included.
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    let saves = rig.saves();
    assert_eq!(drawn(&rig.player.play_all(Vec::new())), "[a] b | x y");
    assert_eq!((rig.take(), rig.saves()), (vec![], saves));
    // With the mode closed it opens it, as any play.
    let rig = Rig::new(Queue::default());
    assert_eq!(drawn(&rig.player.play_all(items(&["1", "2"]))), "[1] 2");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("1", true, 0)]);
}

#[test]
fn only_what_comes_after_the_song_that_plays_is_automatic() {
    let rig = playing_with(&["a", "x", "y", "z"], 3, 0);
    assert_eq!(drawn(&rig.player.queue(QueueOp::Play { index: 2 })), "a x [y] | z");
    assert_eq!(drawn(&rig.player.queue(QueueOp::Play { index: 0 })), "[a] x y | z", "going back does not make them automatic again");
    // The queue reaching one by itself, and Next, are the same.
    let rig = playing_with(&["a", "x", "y"], 2, 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    assert_eq!(drawn(&rig.player.state()), "a [x] | y");
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!(drawn(&rig.player.state()), "a x [y]");
    // So is the one that takes the place of a removed current song.
    let rig = playing_with(&["a", "x", "y"], 2, 0);
    assert_eq!(drawn(&rig.player.queue(QueueOp::Remove { index: 0 })), "[x] | y");
}

#[test]
fn moving_across_the_boundary_changes_what_a_song_is() {
    let moved = |from: usize, to: usize| {
        let rig = playing_with(&["a", "b", "c", "x", "y"], 2, 0);
        drawn(&rig.player.queue(QueueOp::Move { from, to }))
    };
    assert_eq!(moved(3, 1), "[a] x b c | y", "up among the chosen ones: chosen");
    assert_eq!(moved(4, 2), "[a] b y c | x");
    assert_eq!(moved(4, 3), "[a] b c | y x", "within the automatic ones");
    assert_eq!(moved(1, 2), "[a] c b | x y", "within the chosen ones");
    assert_eq!(moved(1, 3), "[a] c | x b y", "down among the automatic ones: automatic");
    assert_eq!(moved(1, 9), "[a] c | x y b", "past the end is the end");
    // The current song never counts, wherever it goes: only what comes after it is automatic.
    assert_eq!(moved(0, 3), "b c x [a] | y");
    assert_eq!(moved(0, 4), "b c x y [a]");
}

#[test]
fn removing_an_automatic_song_leaves_one_less() {
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    assert_eq!(drawn(&rig.player.queue(QueueOp::Remove { index: 2 })), "[a] b | y");
    assert_eq!(drawn(&rig.player.queue(QueueOp::Remove { index: 1 })), "[a] | y");
}

#[test]
fn clearing_the_queue_keeps_the_autoplay_choice() {
    for on in [true, false] {
        let rig = playing_with(&["a", "x"], 1, 0);
        rig.player.set_autoplay(on);
        let state = rig.player.queue(QueueOp::Clear);
        assert_eq!((state.queue.len(), state.automatic, state.autoplay), (0, 0, on));
    }
}

#[test]
fn turning_autoplay_off_takes_the_waiting_automatic_songs_out() {
    let rig = playing_with(&["a", "b", "x", "y"], 2, 0);
    let state = rig.player.set_autoplay(false);
    assert_eq!((drawn(&state).as_str(), state.autoplay), ("[a] b", false));
    assert_eq!(rig.take(), [], "the song goes on");
    let saved = rig.saved.lock().unwrap().last().unwrap().clone();
    assert_eq!((order(&saved.items).as_str(), saved.autoplay), ("a b", false), "remembered");
    assert_eq!(rig.player.take_radio_request(), None);
    let saves = rig.saves();
    rig.player.set_autoplay(false);
    assert_eq!(rig.saves(), saves, "nothing changed");
    assert!(rig.player.set_autoplay(true).autoplay);
    assert_eq!(seed_asked(&rig).as_deref(), Some("b"));
}

#[test]
fn an_older_queue_file_has_autoplay_on_and_nothing_automatic() {
    let old = serde_json::json!({"items": [legacy("a", "innertube"), legacy("b", "innertube")], "current": 0, "positionMs": 5000});
    let (queue, _) = Queue::from_json(old.to_string().as_bytes()).unwrap();
    assert_eq!((queue.autoplay, queue.automatic), (true, 0));
    assert!(Queue::default().autoplay, "and so has a first run, with no file");
    let written = Queue { autoplay: false, ..queue_with(&["a", "b", "x"], 1, Some(0)) };
    assert_eq!(Queue::from_json(&serde_json::to_vec(&written).unwrap()).unwrap(), (written, false));
}

#[test]
fn a_queue_file_that_counts_too_many_automatic_songs_is_cut() {
    let read = |automatic: usize, current: Option<usize>| {
        let file = serde_json::to_vec(&queue_with(&["a", "b", "c"], automatic, current)).unwrap();
        let queue = Queue::from_json(&file).unwrap().0;
        (queue.automatic, queue.current)
    };
    assert_eq!(read(9, None), (3, None));
    assert_eq!(read(9, Some(1)), (1, Some(1)), "never the current one");
    assert_eq!(read(2, Some(0)), (2, Some(0)));
    assert_eq!(read(9, Some(7)), (3, None), "a current index past the end is no current item");
}

#[test]
fn the_history_is_cut_only_when_the_file_is_read() {
    let ids: Vec<String> = (0..HISTORY_MAX + 60).map(|n| format!("v{n}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let current = HISTORY_MAX + 50;
    let rig = playing_with(&ids, 3, current);
    assert_eq!(rig.player.state().queue.len(), ids.len(), "never while the app runs");
    let file = serde_json::to_vec(rig.saved.lock().unwrap().last().unwrap()).unwrap();
    let (queue, _) = Queue::from_json(&file).unwrap();
    assert_eq!((queue.current, queue.items.len(), queue.automatic), (Some(HISTORY_MAX), ids.len() - 50, 3));
    assert_eq!(queue.items[HISTORY_MAX].video_id, format!("v{current}"), "the same song is the current one");
    assert_eq!(queue.items[0].video_id, "v50", "the oldest went");
}

#[test]
fn the_radio_is_asked_for_when_few_automatic_songs_are_left() {
    // Four left is few; the seed is the queue's last song, even an automatic one.
    let rig = playing_with(&["a", "1", "2", "3", "4"], RADIO_LOW - 1, 0);
    assert_eq!(rig.player.state().radio, RadioStatus::Idle);
    assert_eq!(seed_asked(&rig).as_deref(), Some("4"));
    assert_eq!(rig.player.state().radio, RadioStatus::Loading);
    assert_eq!(rig.player.take_radio_request(), None, "one request at a time for a seed");
    // Five is enough, until the queue moves on.
    let rig = playing_with(&["a", "1", "2", "3", "4", "5"], RADIO_LOW, 0);
    assert_eq!(rig.player.take_radio_request(), None);
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!(seed_asked(&rig).as_deref(), Some("5"));
    // Chosen songs waiting are no reason not to.
    let rig = playing(&["a", "b", "c", "d", "e", "f", "g"], 0);
    assert_eq!(seed_asked(&rig).as_deref(), Some("g"));
}

#[test]
fn the_radio_is_not_asked_for_with_the_mode_closed_or_nothing_in_the_queue() {
    let rig = Rig::new(queue_with(&["a"], 0, Some(0)));
    assert_eq!(rig.player.take_radio_request(), None, "closed");
    rig.player.show();
    assert_eq!(rig.player.take_radio_request(), None, "nobody can answer yet");
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(seed_asked(&rig).as_deref(), Some("a"));
    let rig = Rig::new(Queue::default());
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.player.take_radio_request(), None, "no seed");
}

#[test]
fn the_radio_brings_a_batch_of_songs_the_queue_does_not_have() {
    let rig = playing(&["a", "b"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    let saves = rig.saves();
    let ids: Vec<String> = (0..40).map(|n| format!("r{n}")).collect();
    let mut answer = items(&["a", "r0", "b"]);
    answer.extend(ids.iter().map(|id| item(id)));
    rig.player.radio(request, Ok(answer));
    let state = rig.player.state();
    assert_eq!((state.queue.len(), state.automatic, state.radio), (2 + RADIO_BATCH, RADIO_BATCH, RadioStatus::Idle));
    let expected: Vec<&str> = ["a", "b"].into_iter().chain(ids.iter().take(RADIO_BATCH).map(String::as_str)).collect();
    assert_eq!(order(&state.queue), expected.join(" "), "the repeats, of the queue and within the answer, do not count");
    assert_eq!(rig.saves(), saves + 1);
    assert_eq!(rig.take(), [], "the song goes on");
    assert_eq!(rig.player.take_radio_request(), None, "enough now");
}

#[test]
fn an_answer_for_a_song_that_is_no_longer_the_last_is_dropped() {
    let rig = playing(&["a", "b"], 0);
    let b = rig.player.take_radio_request().unwrap();
    assert_eq!(b.seed, "b");
    rig.player.add(items(&["c"]), false, false);
    assert_eq!(rig.player.state().radio, RadioStatus::Idle, "nothing asked for c yet");
    let c = rig.player.take_radio_request().unwrap();
    assert_eq!(c.seed, "c");
    rig.player.radio(b.id, Ok(items(&["r1"])));
    assert_eq!((drawn(&rig.player.state()).as_str(), rig.player.state().radio), ("[a] b c", RadioStatus::Loading), "c's request is still on its way");
    rig.player.radio(b.id, Err(()));
    assert_eq!(rig.player.state().radio, RadioStatus::Loading);
    rig.player.radio(c.id, Ok(items(&["r2"])));
    assert_eq!(drawn(&rig.player.state()), "[a] b c | r2");
    // Dropped before the new request was made, and the song is the last again: it is asked for again.
    let rig = playing(&["a", "b"], 0);
    let b = rig.player.take_radio_request().unwrap();
    assert_eq!(b.seed, "b");
    rig.player.add(items(&["c"]), false, false);
    rig.player.radio(b.id, Ok(items(&["r1"])));
    rig.player.queue(QueueOp::Remove { index: 2 });
    assert_eq!(seed_asked(&rig).as_deref(), Some("b"));
}

#[test]
fn a_radio_that_fails_is_asked_again_after_a_while() {
    let rig = playing(&["a"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.at(T + 1_000);
    rig.player.radio(request, Err(()));
    assert_eq!(rig.player.state().radio, RadioStatus::Failed);
    rig.at(T + 1_000 + RADIO_RETRY_MS - 1);
    assert_eq!(rig.player.take_radio_request(), None);
    rig.at(T + 1_000 + RADIO_RETRY_MS);
    assert_eq!(seed_asked(&rig).as_deref(), Some("a"));
    assert_eq!(rig.player.state().radio, RadioStatus::Loading);
}

#[test]
fn a_radio_with_nothing_new_is_not_asked_again_for_the_same_song() {
    let rig = playing(&["a", "b"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.player.radio(request, Ok(items(&["a", "b"])));
    assert_eq!((rig.player.state().radio, rig.player.state().automatic), (RadioStatus::Empty, 0));
    rig.at(T + 10 * RADIO_RETRY_MS);
    assert_eq!(rig.player.take_radio_request(), None);
    rig.player.add(items(&["c"]), false, false);
    assert_eq!(seed_asked(&rig).as_deref(), Some("c"), "another song, another radio");
}

#[test]
fn a_radio_that_comes_after_the_queue_ended_plays() {
    let ended = |minimized: bool| {
        let rig = playing(&["a"], 0);
        let request = rig.player.take_radio_request().unwrap().id;
        rig.player.set_window(true, minimized);
        rig.player.report(report("a", ReportedState::Ended, 200_000, T));
        assert_eq!(rig.player.state().status, PlayerStatus::Ended);
        (rig, request)
    };
    for minimized in [false, true] {
        let (rig, request) = ended(minimized);
        rig.player.radio(request, Ok(items(&["r1", "r2"])));
        assert_eq!(rig.take(), [load("r1", true, 0)]);
        assert_eq!(drawn(&rig.player.state()), "a [r1] | r2");
    }
    // The person left meanwhile: nothing plays, and no window shows up.
    let (rig, request) = ended(false);
    rig.player.leave();
    rig.take();
    rig.player.radio(request, Ok(items(&["r1"])));
    assert_eq!(rig.take(), []);
}

#[test]
fn a_radio_on_its_way_when_autoplay_goes_off_adds_nothing() {
    let rig = playing(&["a"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    assert_eq!(rig.player.set_autoplay(false).radio, RadioStatus::Idle);
    rig.player.radio(request, Ok(items(&["r1"])));
    assert_eq!(drawn(&rig.player.state()), "[a]");
}

/// The page that owed the answer goes with the mode: the song is asked for again when it reopens.
#[test]
fn closing_the_mode_forgets_the_radio_on_its_way() {
    for close in [YouTubePlayer::leave as fn(&YouTubePlayer), YouTubePlayer::hide] {
        let rig = playing(&["a"], 0);
        assert_eq!(seed_asked(&rig).as_deref(), Some("a"));
        close(&rig.player);
        assert_eq!(rig.player.state().radio, RadioStatus::Idle);
        rig.player.show();
        rig.player.frame_ready(rig.player.state().session);
        assert_eq!(seed_asked(&rig).as_deref(), Some("a"));
    }
}

/// The answer to a request nobody waits for any more is never taken for the one to the next request of the
/// same song: neither its failure nor its songs.
#[test]
fn a_late_answer_is_not_the_one_to_a_new_request_for_the_same_song() {
    type Act = fn(&YouTubePlayer);
    let forget: [(&str, Act); 3] = [
        ("hide", |player| player.hide()),
        ("leave", |player| player.leave()),
        ("autoplay", |player| drop(player.set_autoplay(false))),
    ];
    for (name, forget) in forget {
        for late in [Err(()), Ok(items(&["old"]))] {
            let rig = playing(&["a"], 0);
            let first = rig.player.take_radio_request().unwrap();
            forget(&rig.player);
            rig.player.set_autoplay(true);
            rig.player.show();
            rig.player.frame_ready(rig.player.state().session);
            let second = rig.player.take_radio_request().unwrap();
            assert_eq!((first.seed.as_str(), second.seed.as_str()), ("a", "a"));
            rig.player.radio(first.id, late);
            assert_eq!(rig.player.state().radio, RadioStatus::Loading, "{name}: the second is still on its way");
            rig.player.radio(second.id, Ok(items(&["r1", "r2"])));
            assert_eq!(drawn(&rig.player.state()), "[a] | r1 r2", "{name}");
        }
    }
}

/// What a radio had to offer depends on what the queue held: an emptied queue asks again.
#[test]
fn an_emptied_queue_forgets_the_radio() {
    let clear: fn(&YouTubePlayer) = |player| drop(player.queue(QueueOp::Clear));
    let one_by_one: fn(&YouTubePlayer) = |player| (0..3).for_each(|_| drop(player.queue(QueueOp::Remove { index: 0 })));
    for (name, empty) in [("clear", clear), ("one by one", one_by_one)] {
        let rig = playing(&["r1", "r2", "a"], 2);
        let request = rig.player.take_radio_request().unwrap().id;
        rig.player.radio(request, Ok(items(&["r1", "r2"])));
        assert_eq!(rig.player.state().radio, RadioStatus::Empty);
        empty(&rig.player);
        let state = rig.player.add(items(&["a"]), false, true);
        assert_eq!((drawn(&state).as_str(), state.radio), ("[a]", RadioStatus::Idle), "{name}");
        assert_eq!(seed_asked(&rig).as_deref(), Some("a"), "{name}");
    }
}

/// These songs turn out not to play, one after the other as the queue reaches them.
fn fail_all(rig: &Rig, ids: &[&str]) {
    for id in ids {
        rig.player.report(failed(id, 150));
    }
}

const UNPLAYABLE_RUN: &str = "unplayable-run";

#[test]
fn five_songs_in_a_row_that_do_not_play_stop_the_queue() {
    let rig = playing(&["a", "1", "2", "3", "4", "5", "6"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.take();
    fail_all(&rig, &["1", "2", "3", "4", "5"]);
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Failed { reason: UNPLAYABLE_RUN.into() });
    assert_eq!(state.current, Some(5), "stopped at the fifth, marked like the others");
    assert_eq!(state.queue.iter().filter(|item| item.unplayable.is_some()).count(), MARKS_IN_A_ROW);
    assert_eq!(rig.take(), [load("2", true, 0), load("3", true, 0), load("4", true, 0), load("5", true, 0)], "and 6 is never tried");
    assert_eq!(rig.player.take_radio_request(), None, "nor is a radio asked for");
    // Whatever the person does next counts again from zero.
    rig.player.queue(QueueOp::Play { index: 6 });
    assert_eq!(rig.take(), [load("6", true, 0)]);
    assert_eq!(seed_asked(&rig).as_deref(), Some("6"));
}

#[test]
fn a_song_that_plays_ends_the_run() {
    let rig = playing(&["1", "2", "3", "4", "5", "6", "7"], 0);
    rig.player.queue(QueueOp::Play { index: 0 });
    fail_all(&rig, &["1", "2", "3", "4"]);
    rig.player.report(report("5", ReportedState::Playing, 0, T));
    fail_all(&rig, &["5", "6"]);
    assert_eq!(rig.player.state().current, Some(6), "two in a row since 5 played");
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
}

/// A radio of songs that do not play is a run too: the count goes on through the end of the queue.
#[test]
fn a_run_goes_on_through_the_radio() {
    let rig = playing(&["1", "2", "3"], 0);
    rig.player.queue(QueueOp::Play { index: 0 });
    fail_all(&rig, &["1", "2", "3"]);
    assert_eq!(rig.player.state().status, PlayerStatus::Ended);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.player.radio(request, Ok(items(&["4", "5", "6"])));
    fail_all(&rig, &["4", "5"]);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: UNPLAYABLE_RUN.into() });
}

#[test]
fn anything_the_person_does_zeroes_the_run() {
    type Act = fn(&YouTubePlayer);
    let actions: [(&str, Act); 6] = [
        ("add", |player| drop(player.add(items(&["n"]), false, false))),
        ("play_all", |player| drop(player.play_all(items(&["n", "m"])))),
        ("queue", |player| drop(player.queue(QueueOp::Move { from: 6, to: 5 }))),
        ("autoplay", |player| drop(player.set_autoplay(true))),
        ("next", |player| assert!(player.act(PlaybackAction::Next, T))),
        ("show", |player| player.show()),
    ];
    for (name, act) in actions {
        let rig = playing(&["1", "2", "3", "4", "5", "6", "7", "8"], 0);
        rig.player.queue(QueueOp::Play { index: 0 });
        fail_all(&rig, &["1", "2", "3", "4"]);
        act(&rig.player);
        let current = rig.player.state();
        rig.player.report(failed(&current.queue[current.current.unwrap()].video_id, 150));
        assert_eq!(rig.player.state().status, PlayerStatus::Loading, "{name}: the fifth is the first again");
    }
}

/// Nothing plays without a play: a song only cued (the queue restored when the mode opens) that turns out
/// not to play is marked, and the next one is cued in its place.
#[test]
fn a_cued_song_that_does_not_play_never_starts_the_next_one() {
    let rig = Rig::new(queue_with(&["a", "b"], 0, Some(0)));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(failed("a", 150));
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", false, 0), load("b", false, 0)]);
    // Once the person plays, the next ones play.
    assert!(rig.player.act(PlaybackAction::Play, T));
    let mut rest = rig.take();
    rig.player.add(items(&["c"]), false, false);
    rig.player.report(failed("b", 150));
    rest.extend(rig.take());
    assert_eq!(rest, [PlayerCommand::Play, load("c", true, 0)]);
}

fn ad(state: ReportedState, position_ms: u64, at_ms: u64) -> PlayerReport {
    // What the ad says of itself: its length, its advertiser, its place.
    PlayerReport { ad: true, duration_ms: Some(15_000), title: Some("Buy".into()), author: Some("Advertiser".into()), ..report("a", state, position_ms, at_ms) }
}

#[test]
fn an_ad_holds_the_clock_where_the_song_is() {
    let rig = playing(&["a", "b"], 0);
    for k in 1..=8u64 {
        rig.at(T + k * 250);
        rig.player.report(ad(ReportedState::Playing, k * 250, T + k * 250));
        let np = rig.player.current().unwrap();
        assert_eq!((np.playing, np.position_now(T + 60_000), np.duration_ms), (false, 10_250, Some(200_000)));
    }
    let state = rig.player.state();
    assert!(state.ad);
    assert_eq!(state.status, PlayerStatus::Playing, "the player plays: the transport shows pause");
    assert_eq!(rig.take(), []);
    // The song goes on: its first report moves the clock at once, even at the very place it was held.
    rig.player.report(report("a", ReportedState::Playing, 10_250, T + 2_250));
    assert!(!rig.player.state().ad);
    let np = rig.player.current().unwrap();
    assert_eq!((np.playing, np.position_now(T + 3_250)), (true, 11_250));
}

#[test]
fn an_ads_end_is_not_the_songs() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(ad(ReportedState::Ended, 15_000, T + 250));
    assert_eq!(rig.take(), [], "b does not play");
    assert_eq!((rig.player.state().current, rig.player.state().status), (Some(0), PlayerStatus::Buffering));
}

/// An ad before a restored song: the song is still where it was left, and nothing of the ad stays on it.
#[test]
fn an_ad_before_the_song_keeps_its_place_and_its_data() {
    let mut queue = Queue { current: Some(0), position_ms: 42_000, ..queue_of(&["a"]) };
    queue.items[0] = stale("a");
    let rig = Rig::new(queue);
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    assert_eq!(rig.player.current().unwrap().position_now(T + 9_000), 42_000);
    rig.player.report(report("a", ReportedState::Buffering, 0, T + 500));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000, "the 0 before the song starts is still not its place");
    let item = &rig.player.state().queue[0];
    assert_eq!((item.title.as_deref(), item.channel.as_deref()), (None, None));
    // The mode left in the middle of an ad: the song's place, and no ad any more.
    rig.player.report(ad(ReportedState::Playing, 9_000, T + 750));
    rig.at(T + 5_000);
    rig.player.leave();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 42_000);
    assert!(!rig.player.state().ad);
}

/// An ad says nothing about the song: it neither clears a mark nor ends a run, and one that holds −1 is not
/// the anti-bot screen, whose count starts again after it.
#[test]
fn an_ad_is_no_proof_that_the_song_plays_nor_that_it_does_not() {
    let rig = playing(&["a", "1", "2", "3", "4"], 1);
    rig.player.queue(QueueOp::Move { from: 0, to: 4 });
    rig.player.queue(QueueOp::Play { index: 0 });
    fail_all(&rig, &["1", "2", "3", "4"]);
    rig.player.report(ad(ReportedState::Playing, 0, T));
    fail_all(&rig, &["a"]);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: UNPLAYABLE_RUN.into() });

    let rig = playing(&["b", "a"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    let after = T + 2 * UNSTARTED_LIMIT_MS;
    rig.at(after);
    rig.player.report(ad(ReportedState::Unstarted, 0, after));
    assert_eq!((rig.player.state().status, rig.player.state().loading_plays), (PlayerStatus::Loading, true));
    rig.at(after + UNSTARTED_LIMIT_MS);
    rig.player.report(report("a", ReportedState::Unstarted, 0, after + UNSTARTED_LIMIT_MS));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
}

/// A pre-roll that plays is not the song starting: the anti-bot screen after it is still seen.
#[test]
fn a_pre_roll_that_plays_does_not_end_the_unstarted_count() {
    let rig = playing(&["b", "a"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    let send = |report: PlayerReport| {
        rig.at(report.position_at_ms);
        rig.player.report(report);
        rig.player.state().status
    };
    send(ad(ReportedState::Playing, 0, T + 500));
    assert_eq!(send(ad(ReportedState::Playing, 14_000, T + 14_500)), PlayerStatus::Playing);
    assert_eq!(send(ad(ReportedState::Ended, 15_000, T + 15_000)), PlayerStatus::Buffering);
    assert_eq!(send(report("a", ReportedState::Unstarted, 0, T + 15_250)), PlayerStatus::Loading);
    assert_eq!(send(report("a", ReportedState::Unstarted, 0, T + 14_999 + UNSTARTED_LIMIT_MS)), PlayerStatus::Loading, "the count starts again after the ad");
    let stopped = send(report("a", ReportedState::Unstarted, 0, T + 15_000 + UNSTARTED_LIMIT_MS));
    assert_eq!(stopped, PlayerStatus::Failed { reason: "anti-bot".into() });
}

#[test]
fn an_ad_that_plays_does_not_end_a_failure() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    let failure = rig.player.state().status;
    assert!(matches!(failure, PlayerStatus::Failed { .. }));
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    assert_eq!(rig.player.state().status, failure);
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 500));
    assert_eq!(rig.player.state().status, PlayerStatus::Playing, "the song does");
}

/// An ad is never skipped nor played again from its start; the song keeps its place under it.
#[test]
fn an_ad_is_never_seeked() {
    let rig = Rig::new(Queue { current: Some(0), position_ms: 42_000, ..queue_of(&["a", "b"]) });
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.take();
    assert!(!rig.player.act(PlaybackAction::Seek(120_000), T + 300));
    assert!(!rig.player.act(PlaybackAction::Previous, T + 300), "the first song: it would go back to its start");
    assert_eq!(rig.take(), []);
    rig.player.report(report("a", ReportedState::Buffering, 0, T + 500));
    assert_eq!(rig.player.current().unwrap().position_ms, 42_000);
    assert!(rig.player.act(PlaybackAction::Seek(120_000), T + 600), "the ad is over");
    assert_eq!(rig.take(), [PlayerCommand::Seek { position_ms: 120_000 }]);
    // The other actions hold during an ad.
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 750));
    for action in [PlaybackAction::Pause, PlaybackAction::Play, PlaybackAction::Next] {
        assert!(rig.player.act(action, T + 800));
    }
    assert_eq!(rig.take(), [PlayerCommand::Pause, PlayerCommand::Play, load("b", true, 0)]);
    rig.player.report(PlayerReport { video_id: "b".into(), ..ad(ReportedState::Playing, 1_000, T + 1_000) });
    assert!(rig.player.state().ad);
    assert!(rig.player.act(PlaybackAction::Previous, T + 1_100));
    assert_eq!(rig.take(), [load("a", true, 0)], "the song before is another song, not a seek");
}

/// A failure drops what an ad says of the song, never that there is an ad: it is not seeked then either.
#[test]
fn an_ad_during_a_failure_is_not_seeked() {
    let played = playing(&["a", "b"], 0);
    let never_played = Rig::new(queue_of(&["a", "b"]));
    never_played.player.queue(QueueOp::Play { index: 0 });
    never_played.player.frame_ready(never_played.player.state().session);
    for rig in [played, never_played] {
        rig.player.report(failed("a", 153));
        rig.take();
        rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
        assert!(rig.player.state().ad);
        assert!(!rig.player.act(PlaybackAction::Seek(120_000), T + 300));
        assert!(!rig.player.act(PlaybackAction::Previous, T + 300));
        assert_eq!(rig.take(), []);
        // Playing the song again loads it: that ad is gone.
        assert!(rig.player.act(PlaybackAction::Play, T + 400));
        assert!(!rig.player.state().ad);
    }
}

/// An ad that plays is not the person playing the song.
#[test]
fn an_ad_that_plays_never_makes_the_next_song_play() {
    let rig = Rig::new(queue_with(&["a", "b"], 0, Some(0)));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.take();
    rig.player.report(ad(ReportedState::Playing, 0, T + 250));
    rig.player.report(PlayerReport { position_at_ms: T + 500, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("b", false, 0)], "only cued");
    let rig = playing(&["a", "b"], 0);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    rig.take();
    rig.player.report(ad(ReportedState::Playing, 0, T + 2_000));
    rig.player.report(PlayerReport { position_at_ms: T + 2_250, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("b", false, 0)], "paused");
}

/// An ad that runs at another speed says nothing about the song's.
#[test]
fn an_ads_speed_is_not_the_songs() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(PlayerReport { rate_permille: Some(1_250), ..report("a", ReportedState::Playing, 10_000, T + 250) });
    rig.player.report(PlayerReport { rate_permille: Some(2_000), ..ad(ReportedState::Playing, 0, T + 500) });
    assert_eq!(rig.player.current().unwrap().rate_permille, Some(1_250));
}

/// An ad that breaks neither marks the song nor stops the queue.
#[test]
fn an_ads_error_is_not_the_songs() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(PlayerReport { error: Some(5), ..ad(ReportedState::Playing, 0, T + 750) });
    rig.player.report(PlayerReport { error: Some(150), error_code: Some("auth".into()), ..ad(ReportedState::Playing, 0, T + 1_000) });
    let state = rig.player.state();
    assert_eq!((state.current, state.queue[0].unplayable, state.status), (Some(0), None, PlayerStatus::Playing));
    assert_eq!(rig.take(), []);
}

/// Removing a song that buffers without a play wanted (only cued, or paused) cues the next one.
#[test]
fn removing_a_song_that_buffers_unasked_never_starts_the_next_one() {
    let rig = Rig::new(queue_with(&["a", "b"], 0, Some(0)));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(report("a", ReportedState::Buffering, 0, T));
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a", false, 0), load("b", false, 0)]);

    let rig = playing(&["a", "b", "c"], 0);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    rig.player.report(report("a", ReportedState::Buffering, 10_000, T + 250));
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [PlayerCommand::Pause, load("b", false, 0)]);
    // One that buffers in the middle of playing goes on with the next.
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("b", ReportedState::Buffering, 0, T + 500));
    rig.take();
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("c", true, 0)]);
}

/// A PLAYING read before the pause got to the player is not the person playing it again.
#[test]
fn a_playing_read_just_after_a_pause_does_not_undo_it() {
    let paused = || {
        let rig = playing(&["a", "b"], 0);
        assert!(rig.player.act(PlaybackAction::Pause, T));
        rig.player.report(report("a", ReportedState::Playing, 10_100, T + 100));
        rig.take();
        rig
    };
    let rig = paused();
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", false, 0)]);
    let rig = paused();
    rig.player.report(report("a", ReportedState::Paused, 10_100, T + 350));
    rig.player.report(PlayerReport { position_at_ms: T + 600, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("b", false, 0)]);
    // It still plays well after: it was played again in the player itself.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Playing, 12_000, T + 2_000));
    rig.player.report(PlayerReport { position_at_ms: T + 2_250, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

/// Paused in the player itself (its own button, the system's media keys): as paused as from Linea.
#[test]
fn a_song_paused_in_the_player_never_starts_the_next_one() {
    let paused = || {
        let rig = playing(&["a", "b", "c"], 0);
        rig.player.report(report("a", ReportedState::Paused, 15_000, T + 5_000));
        rig
    };
    let error = |at_ms: u64| PlayerReport { position_at_ms: at_ms, ..failed("a", 150) };
    let rig = paused();
    rig.player.report(error(T + 6_000));
    assert_eq!(rig.take(), [load("b", false, 0)]);
    let rig = paused();
    rig.player.report(report("a", ReportedState::Buffering, 90_000, T + 6_000)); // seeked there
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", false, 0)]);
    // Played again, there or from Linea, the queue goes on.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Playing, 15_000, T + 6_000));
    rig.player.report(error(T + 7_000));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    let rig = paused();
    assert!(rig.player.act(PlaybackAction::Play, T + 6_000));
    rig.player.report(error(T + 7_000));
    assert_eq!(rig.take(), [PlayerCommand::Play, load("b", true, 0)]);
}

#[test]
fn a_song_paused_in_the_player_while_it_buffers_is_paused_too() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(report("a", ReportedState::Buffering, 15_000, T + 5_000));
    rig.player.report(report("a", ReportedState::Paused, 15_000, T + 5_250));
    rig.player.report(PlayerReport { position_at_ms: T + 6_000, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("b", false, 0)]);
}

/// A load that never started is not a song the person paused: its play is still wanted.
#[test]
fn a_load_that_reads_paused_before_it_starts_keeps_its_play() {
    let rig = playing(&["b", "a", "c"], 0);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.take();
    for (state, at_ms) in [(ReportedState::Unstarted, 100), (ReportedState::Buffering, 200), (ReportedState::Paused, 300)] {
        rig.player.report(report("a", state, 0, T + at_ms));
    }
    rig.player.report(PlayerReport { position_at_ms: T + 400, ..failed("a", 150) });
    assert_eq!(rig.take(), [load("c", true, 0)]);
}

/// A browser pauses a video that reaches its end before it says it ended: nobody asked for that pause.
#[test]
fn the_pause_before_the_end_does_not_stop_the_queue() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(report("a", ReportedState::Paused, 200_000, T + 190_000));
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 190_004));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    // The same at the end of the queue, with the radio still to come.
    let rig = playing(&["a"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.player.report(report("a", ReportedState::Paused, 200_000, T + 190_000));
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 190_004));
    rig.player.radio(request, Ok(items(&["r1"])));
    assert_eq!(rig.take(), [load("r1", true, 0)]);
}

/// How a song stops being the current one: the next one plays (`play`) or is only cued.
fn each_way_out(name: &str, rig: impl Fn() -> Rig, at_ms: u64, play: bool, ended_too: bool) {
    let error = rig();
    error.take();
    error.player.report(PlayerReport { position_at_ms: at_ms, ..failed("a", 150) });
    assert_eq!(error.take(), [load("b", play, 0)], "{name}: an error");
    let removed = rig();
    removed.take();
    removed.player.report(report("a", ReportedState::Buffering, 90_000, at_ms));
    removed.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(removed.take(), [load("b", play, 0)], "{name}: seeked and removed");
    if ended_too {
        let ended = rig();
        ended.take();
        ended.player.report(report("a", ReportedState::Ended, 200_000, at_ms));
        assert_eq!(ended.take(), [load("b", play, 0)], "{name}: its end");
    }
}

/// The player confirmed the pause: a PLAYING after it is the person's, however soon.
#[test]
fn played_again_in_the_player_right_after_a_pause_goes_on() {
    let resumed = || {
        let rig = playing(&["a", "b"], 0);
        assert!(rig.player.act(PlaybackAction::Pause, T));
        rig.player.report(report("a", ReportedState::Paused, 199_500, T + 200));
        rig.player.report(report("a", ReportedState::Playing, 199_500, T + 500));
        rig
    };
    each_way_out("resumed", resumed, T + 800, true, true);
    let with_an_ad = || {
        let rig = resumed();
        rig.player.report(ad(ReportedState::Playing, 0, T + 600));
        rig.player.report(ad(ReportedState::Ended, 15_000, T + 15_600));
        rig
    };
    each_way_out("with an ad after it", with_an_ad, T + 15_700, true, true);
}

/// The mode closed and opened again at once: the pause (or stop) of the closing says nothing of the new load.
#[test]
fn played_in_the_player_right_after_a_reopening_goes_on() {
    for close in [YouTubePlayer::leave as fn(&YouTubePlayer), YouTubePlayer::hide] {
        let reopened = || {
            let rig = playing(&["a", "b"], 0);
            close(&rig.player);
            rig.at(T + 200);
            rig.player.show();
            rig.player.frame_ready(rig.player.state().session);
            rig.player.report(report("a", ReportedState::Cued, 0, T + 300));
            rig.player.report(report("a", ReportedState::Playing, 10_000, T + 500));
            rig
        };
        each_way_out("reopened", reopened, T + 800, true, true);
    }
}

/// A pause is a pause with an ad around it too, whichever comes first.
#[test]
fn a_pause_in_the_player_holds_around_an_ad() {
    let after = |ended: bool| {
        move || {
            let rig = playing(&["a", "b"], 0);
            rig.player.report(ad(ReportedState::Playing, 5_000, T + 30_000));
            if ended {
                rig.player.report(ad(ReportedState::Ended, 15_000, T + 45_000));
            }
            rig.player.report(report("a", ReportedState::Paused, 30_000, T + 45_250));
            rig.player.report(report("a", ReportedState::Paused, 30_000, T + 45_500));
            rig
        }
    };
    each_way_out("after an ad", after(false), T + 46_000, false, false);
    each_way_out("after an ad that said it ended", after(true), T + 46_000, false, false);
    let before = |paused_again: bool| {
        move || {
            let rig = playing(&["a", "b"], 0);
            rig.player.report(report("a", ReportedState::Paused, 30_000, T + 20_000));
            rig.player.report(ad(ReportedState::Playing, 0, T + 20_250));
            if paused_again {
                rig.player.report(report("a", ReportedState::Paused, 30_000, T + 20_500));
            }
            rig
        }
    };
    each_way_out("before an ad", before(false), T + 21_000, false, false);
    each_way_out("before and after an ad", before(true), T + 21_000, false, false);
}

/// Pause then Play from Linea: the PAUSED of the first, read late, does not undo the second.
#[test]
fn a_pause_read_late_does_not_undo_a_play() {
    let rig = || {
        let rig = playing(&["a", "b"], 0);
        assert!(rig.player.act(PlaybackAction::Pause, T));
        rig.at(T + 100);
        assert!(rig.player.act(PlaybackAction::Play, T + 100));
        rig.player.report(report("a", ReportedState::Paused, 10_100, T + 150));
        rig
    };
    each_way_out("late", rig, T + 200, true, true);
}

/// The end of a song nobody listens to any more: it was paused in the player, and later seeked to its end there.
#[test]
fn the_end_of_a_song_paused_a_while_ago_never_starts_the_next_one() {
    let rig = playing(&["a", "b"], 0);
    for k in 0..=8 {
        rig.player.report(report("a", ReportedState::Paused, 30_000, T + 20_000 + k * 250));
    }
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 22_250));
    assert_eq!(rig.take(), [load("b", false, 0)]);
    // An ad after the last second of the song, between the browser's pause and the end, changes nothing, even
    // with the song read paused once more after it.
    for paused_again in [false, true] {
        let rig = playing(&["a", "b"], 0);
        rig.player.report(report("a", ReportedState::Paused, 200_000, T + 190_000));
        rig.player.report(ad(ReportedState::Playing, 0, T + 190_100));
        rig.player.report(ad(ReportedState::Playing, 14_000, T + 204_100));
        if paused_again {
            rig.player.report(report("a", ReportedState::Paused, 200_000, T + 204_350));
        }
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + 204_500));
        assert_eq!(rig.take(), [load("b", true, 0)], "paused again: {paused_again}");
    }
}

/// A late error of an earlier load is not about what plays now, not even about its ad.
#[test]
fn a_late_error_of_an_earlier_load_changes_nothing() {
    for (about_an_ad, now_an_ad) in [(false, true), (true, false)] {
        let rig = playing(&["a", "b"], 0);
        rig.player.queue(QueueOp::Play { index: 0 });
        let now = match now_an_ad {
            true => ad(ReportedState::Playing, 0, T + 200),
            false => report("a", ReportedState::Playing, 1_000, T + 200),
        };
        rig.player.report(now);
        let before = (rig.player.state(), rig.player.current());
        rig.take();
        rig.player.report(PlayerReport { ad: about_an_ad, position_at_ms: T + 300, load_id: 1, ..failed("a", 150) });
        assert_eq!((rig.player.state(), rig.player.current()), before);
        assert_eq!(rig.player.act(PlaybackAction::Seek(5_000), T + 300), !now_an_ad);
    }
}

/// The clock stops where the song is when the ad comes in, not where it was last read.
#[test]
fn an_ad_never_moves_the_clock_back() {
    let rig = playing(&["a", "b"], 0);
    let shown = rig.player.current().unwrap().position_now(T + 5_000);
    for k in 0..4 {
        rig.player.report(ad(ReportedState::Playing, k * 250, T + 5_000 + k * 250));
        assert_eq!((rig.player.current().unwrap().position_now(T + 60_000), shown), (15_000, 15_000));
    }
    // A song that was not moving has nowhere to go on to.
    let rig = playing(&["a", "b"], 0);
    rig.player.report(report("a", ReportedState::Buffering, 12_000, T + 1_000));
    rig.player.report(ad(ReportedState::Playing, 0, T + 5_000));
    assert_eq!(rig.player.current().unwrap().position_ms, 12_000);
}

/// What a radio had to offer was only what the queue lacked: a song that leaves may be offered again.
#[test]
fn a_song_that_leaves_the_queue_forgets_an_empty_radio() {
    let empty = |queue: Queue, current: usize, answer: &[&str]| {
        let rig = playing_queue(queue, current);
        let request = rig.player.take_radio_request().unwrap().id;
        rig.player.radio(request, Ok(items(answer)));
        assert_eq!(rig.player.state().radio, RadioStatus::Empty);
        rig
    };
    let rig = empty(queue_of(&["r1", "r2", "a"]), 2, &["r1", "r2"]);
    rig.player.queue(QueueOp::Move { from: 0, to: 1 });
    assert_eq!(rig.player.state().radio, RadioStatus::Empty, "none left");
    assert_eq!(rig.player.queue(QueueOp::Remove { index: 0 }).radio, RadioStatus::Idle);
    assert_eq!(seed_asked(&rig).as_deref(), Some("a"));
    // The automatic ones that wait leave when another song is played.
    let rig = empty(queue_with(&["a", "y", "x"], 2, Some(0)), 0, &["y"]);
    let state = rig.player.add(items(&["x"]), false, true);
    assert_eq!((drawn(&state).as_str(), state.radio), ("a [x]", RadioStatus::Idle));
    assert_eq!(seed_asked(&rig).as_deref(), Some("x"));
    // A failure still waits for its time.
    let rig = playing(&["b", "a"], 1);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.player.radio(request, Err(()));
    assert_eq!(rig.player.queue(QueueOp::Remove { index: 0 }).radio, RadioStatus::Failed);
}

/// Removing the current song asks what the person wants, not what the player last read.
#[test]
fn removing_a_song_asked_to_play_plays_the_next_whatever_was_read() {
    let removed = |rig: &Rig| {
        rig.take();
        rig.player.queue(QueueOp::Remove { index: 0 });
        rig.take()
    };
    let paused = || {
        let rig = playing(&["a", "b"], 0);
        assert!(rig.player.act(PlaybackAction::Pause, T));
        rig
    };
    // Pause, Play, and the PAUSED of the first read late.
    let rig = paused();
    rig.at(T + 100);
    assert!(rig.player.act(PlaybackAction::Play, T + 100));
    rig.player.report(report("a", ReportedState::Paused, 10_100, T + 150));
    assert_eq!(removed(&rig), [load("b", true, 0)], "a late PAUSED");
    // A play over the paused song, before it plays.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Paused, 10_100, T + 150));
    rig.at(T + 5_000);
    assert!(rig.player.act(PlaybackAction::Play, T + 5_000));
    assert_eq!(removed(&rig), [load("b", true, 0)], "over a paused song");
    // A load that reads PAUSED before it plays.
    let rig = playing(&["x", "a", "b"], 0);
    rig.player.queue(QueueOp::Remove { index: 0 });
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("a", ReportedState::Paused, 0, T + 300));
    assert_eq!(removed(&rig), [load("b", true, 0)], "a load read paused");
    // Paused, and nothing since: only cued.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Paused, 10_100, T + 150));
    assert_eq!(removed(&rig), [load("b", false, 0)], "paused");
}

/// The same with the play still waiting for the frame, however the song was left.
#[test]
fn removing_a_song_asked_to_play_before_the_frame_is_up_plays_the_next() {
    type Leave = fn(&YouTubePlayer);
    let left: [(&str, Leave); 4] = [
        ("hidden", |player| player.hide()),
        ("left", |player| player.leave()),
        ("failed and left", |player| {
            player.report(failed("a", 153));
            player.leave();
        }),
        ("ended and left", |player| {
            player.queue(QueueOp::Remove { index: 1 });
            player.report(report("a", ReportedState::Ended, 200_000, T));
            player.leave();
            player.add(items(&["b"]), false, false);
        }),
    ];
    for (name, leave) in left {
        for play in [true, false] {
            let rig = playing(&["a", "b"], 0);
            leave(&rig.player);
            if play {
                assert!(rig.player.act(PlaybackAction::Play, T));
                assert_eq!((rig.player.state().status, rig.player.state().loading_plays), (PlayerStatus::Loading, true), "{name}");
            } else {
                rig.player.show();
            }
            rig.player.queue(QueueOp::Remove { index: 0 });
            rig.take();
            rig.player.frame_ready(rig.player.state().session);
            assert_eq!(rig.take(), [load("b", play, 0)], "{name}, play: {play}");
        }
    }
}

/// A play over a song that ended plays it again: until it does, the queue is not at its end any more.
#[test]
fn a_song_asked_to_play_again_after_its_end_goes_on() {
    let ended = || {
        let rig = playing(&["a"], 0);
        let request = rig.player.take_radio_request().unwrap().id;
        rig.player.report(report("a", ReportedState::Ended, 200_000, T));
        assert_eq!(rig.player.state().status, PlayerStatus::Ended);
        (rig, request)
    };
    let (rig, _) = ended();
    rig.player.add(items(&["b"]), false, false);
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [PlayerCommand::Play, load("b", true, 0)]);
    let (rig, request) = ended();
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.player.radio(request, Ok(items(&["r1"])));
    assert_eq!(rig.take(), [PlayerCommand::Play], "the radio does not take the place of the song played again");
    assert_eq!(drawn(&rig.player.state()), "[a] | r1");
}

/// The frame says ENDED every 250 ms until the play gets to the video: that is the end of the run before.
#[test]
fn the_end_before_a_replay_does_not_end_the_replay() {
    let played_again = |others: &[&str]| {
        let rig = playing(&["a"], 0);
        let request = rig.player.take_radio_request().unwrap().id;
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + 190_000));
        if !others.is_empty() {
            rig.player.add(items(others), false, false);
        }
        rig.at(T + 195_000);
        assert!(rig.player.act(PlaybackAction::Play, T + 195_000));
        rig.take();
        // On its way when the play was pressed, and the timer's before the video changes.
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + 194_950));
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + 195_050));
        (rig, request)
    };
    let (rig, request) = played_again(&[]);
    assert_eq!((rig.player.state().status, rig.player.state().loading_plays), (PlayerStatus::Loading, true));
    rig.player.radio(request, Ok(items(&["r1"])));
    assert_eq!(rig.take(), [], "the radio waits for its end");
    // It plays, and its own end counts, however soon.
    rig.player.report(report("a", ReportedState::Playing, 0, T + 195_200));
    rig.player.report(ended_again("a", T + 195_400));
    assert_eq!(rig.take(), [load("r1", true, 0)]);
    // With another song waiting: it is not skipped to.
    let (rig, _) = played_again(&["b"]);
    assert_eq!(rig.take(), []);
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", true, 0)]);
    // The player that never leaves its end: once the play had its time, it is the end.
    let (rig, _) = played_again(&["b"]);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 195_000 + 1_000));
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

/// Going back into a song that ended plays it again too: its end before that is not a new one.
#[test]
fn the_end_before_a_seek_into_an_ended_song_does_not_end_it_again() {
    for action in [PlaybackAction::Seek(50_000), PlaybackAction::Previous] {
        let back = || {
            let rig = playing(&["a"], 0);
            let request = rig.player.take_radio_request().unwrap().id;
            rig.player.report(report("a", ReportedState::Ended, 200_000, T + 190_000));
            rig.at(T + 195_000);
            assert!(rig.player.act(action, T + 195_000));
            assert!(matches!(rig.take()[..], [PlayerCommand::Seek { .. }]));
            rig.player.report(report("a", ReportedState::Ended, 200_000, T + 195_050));
            rig.player.radio(request, Ok(items(&["r1"])));
            assert_eq!(rig.take(), [], "{action:?}: the radio waits for its end");
            rig
        };
        let rig = back();
        rig.player.report(report("a", ReportedState::Playing, 50_000, T + 195_200));
        rig.player.report(ended_again("a", T + 195_900));
        assert_eq!(rig.take(), [load("r1", true, 0)], "{action:?}: its own end");
        let rig = back();
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + 196_000));
        assert_eq!(rig.take(), [load("r1", true, 0)], "{action:?}: it never left its end");
    }
}

/// The same video loaded again: the end of its run before, read after the `Load`, is not the new one's.
#[test]
fn the_end_before_the_same_video_is_loaded_again_does_not_end_it() {
    let rig = playing(&["x", "x", "y"], 0);
    rig.at(T + 1_000);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("x", true, 0)]);
    rig.player.report(PlayerReport { load_id: 1, ..report("x", ReportedState::Ended, 200_000, T + 1_050) });
    assert_eq!((rig.take(), rig.player.state().current), (vec![], Some(1)));
    rig.player.report(report("x", ReportedState::Buffering, 0, T + 1_100));
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_200));
    assert_eq!(rig.take(), [load("y", true, 0)], "the second copy's own end");
}

/// A play over the next song, chosen with the mode closed: its cue waits for the frame, and plays.
#[test]
fn a_play_over_a_cue_that_waits_for_the_frame_plays_it() {
    let rig = playing(&["a", "b", "c"], 0);
    rig.player.leave();
    assert!(rig.player.act(PlaybackAction::Next, T));
    assert_eq!((rig.player.state().status, rig.player.state().current), (PlayerStatus::Paused, Some(1)));
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!((rig.player.state().status, rig.player.state().loading_plays), (PlayerStatus::Loading, true));
    rig.player.queue(QueueOp::Remove { index: 1 });
    rig.take();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("c", true, 0)]);
}

/// An end, or a failure, is where the queue stopped: removing that song only cues the next one.
#[test]
fn removing_a_song_that_ended_or_failed_only_cues_the_next() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", false, 0)]);
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    rig.player.add(items(&["b"]), false, false);
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!(rig.take(), [load("b", false, 0)]);
}

/// Going back into a song that ended paused, and it plays: it is a song that plays, at once.
#[test]
fn a_song_that_plays_after_a_seek_from_its_end_goes_on() {
    for action in [PlaybackAction::Seek(199_700), PlaybackAction::Previous] {
        let back = || {
            let rig = playing(&["a"], 0);
            assert!(rig.player.act(PlaybackAction::Pause, T));
            rig.player.report(report("a", ReportedState::Paused, 100_000, T + 200));
            rig.player.report(report("a", ReportedState::Ended, 200_000, T + 5_000));
            rig.player.add(items(&["b"]), false, false);
            rig.at(T + 10_000);
            assert!(rig.player.act(action, T + 10_000));
            rig.player.report(report("a", ReportedState::Playing, 199_700, T + 10_200));
            rig
        };
        each_way_out(&format!("{action:?}"), back, T + 10_500, true, false);
        let rig = back();
        rig.take();
        rig.player.report(ended_again("a", T + 10_500));
        assert_eq!(rig.take(), [load("b", true, 0)], "{action:?}: its own end, however soon");
    }
}

/// A song that ended and then stays paused is a paused song, whoever took it off its end.
#[test]
fn a_song_that_stays_paused_after_its_end_never_starts_the_next_one() {
    for state in [ReportedState::Paused, ReportedState::Cued] {
        for action in [None, Some(PlaybackAction::Seek(30_000)), Some(PlaybackAction::Previous), Some(PlaybackAction::Play)] {
            let paused = || {
                let rig = playing(&["a"], 0);
                rig.player.report(report("a", ReportedState::Ended, 200_000, T));
                rig.player.add(items(&["b"]), false, false);
                rig.at(T + 5_000);
                if let Some(action) = action {
                    assert!(rig.player.act(action, T + 5_000));
                }
                for k in 1..=12 {
                    rig.player.report(report("a", state, 30_000, T + 5_000 + k * 250));
                }
                rig
            };
            each_way_out(&format!("{state:?} after {action:?}"), paused, T + 60_000, false, false);
        }
    }
}

/// A load that waited for the frame is one load: its end is its own, however short the song.
#[test]
fn a_short_song_that_waited_for_the_frame_ends_as_any_other() {
    let short = |rig: &Rig| {
        rig.at(T + 100);
        rig.player.frame_ready(rig.player.state().session);
        rig.take();
        rig.player.report(report("a", ReportedState::Cued, 0, T + 300));
        rig.player.report(report("a", ReportedState::Ended, 400, T + 500));
        rig.take()
    };
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(short(&rig), [load("b", true, 0)], "the first load of the app");
    for close in [YouTubePlayer::leave as fn(&YouTubePlayer), YouTubePlayer::hide] {
        let rig = playing(&["a", "b"], 0);
        close(&rig.player);
        assert!(rig.player.act(PlaybackAction::Play, T));
        assert_eq!(short(&rig), [load("b", true, 0)], "the same song, in the next frame");
    }
}

/// The last song cannot play: the queue is at its end, whatever is asked of that song or read of its error
/// screen, and the radio goes on from there. Only the song playing after all says otherwise.
#[test]
fn a_last_song_that_cannot_play_leaves_the_queue_at_its_end() {
    for started in [true, false] {
        for action in [None, Some(PlaybackAction::Seek(0)), Some(PlaybackAction::Previous), Some(PlaybackAction::Play)] {
            let marked = || {
                let rig = playing(&["x", "a"], 0);
                rig.player.queue(QueueOp::Play { index: 1 });
                rig.player.queue(QueueOp::Remove { index: 0 });
                let request = rig.player.take_radio_request().unwrap().id;
                if started {
                    rig.player.report(report("a", ReportedState::Playing, 0, T + 200));
                }
                rig.player.report(PlayerReport { position_at_ms: T + 300, ..failed("a", 5) });
                if let Some(action) = action {
                    assert!(rig.player.act(action, T + 400));
                }
                for at in [T + 500, T + 750, T + 1_000 + UNSTARTED_LIMIT_MS] {
                    rig.at(at);
                    rig.player.report(report("a", ReportedState::Unstarted, 0, at));
                    assert_eq!(rig.player.state().status, PlayerStatus::Ended, "started: {started}, {action:?}");
                }
                rig.take();
                (rig, request)
            };
            let (rig, request) = marked();
            rig.player.radio(request, Ok(items(&["r1"])));
            assert_eq!(rig.take(), [load("r1", true, 0)], "started: {started}, {action:?}");
            let (rig, _) = marked();
            rig.player.report(report("a", ReportedState::Playing, 0, T + 20_000));
            assert_eq!((rig.player.state().status, rig.player.state().queue[0].unplayable), (PlayerStatus::Playing, None));
        }
    }
}

/// The frame says ENDED every 250 ms: a song added after the end waits for a play.
#[test]
fn an_end_counts_once() {
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    rig.player.add(items(&["b"]), false, false);
    for k in 1..=8 {
        rig.at(T + k * 250);
        rig.player.report(report("a", ReportedState::Ended, 200_000, T + k * 250));
    }
    assert_eq!((rig.take(), rig.player.state().status), (vec![], PlayerStatus::Ended));
    // An ENDED that is no end of this load: none was counted.
    let rig = playing(&["a", "b"], 0);
    rig.player.report(PlayerReport { ends: 0, ..report("a", ReportedState::Ended, 200_000, T + 250) });
    assert_eq!((rig.take(), rig.player.state().status), (vec![], PlayerStatus::Playing));
}

/// The next song may be the same video: removing the current one still goes on to it.
#[test]
fn removing_the_first_of_two_copies_goes_on_to_the_second() {
    for play in [true, false] {
        let rig = playing(&["x", "x"], 0);
        if !play {
            assert!(rig.player.act(PlaybackAction::Pause, T));
        }
        rig.take();
        rig.player.queue(QueueOp::Remove { index: 0 });
        assert_eq!(rig.take(), [load("x", play, 0)]);
    }
    // Another one leaves: the current one goes on where it is.
    let rig = playing(&["x", "x"], 1);
    rig.player.queue(QueueOp::Remove { index: 0 });
    assert_eq!((rig.take(), rig.player.state().status), (vec![], PlayerStatus::Playing));
}

/// An ad before the song played again takes none of the time it has to leave its end.
#[test]
fn an_ad_before_a_replay_does_not_make_the_old_end_a_new_one() {
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    rig.player.add(items(&["b"]), false, false);
    assert!(rig.player.act(PlaybackAction::Play, T));
    rig.take();
    rig.player.report(ad(ReportedState::Playing, 0, T + 100));
    rig.player.report(ad(ReportedState::Playing, 14_900, T + 15_000));
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 15_250));
    assert_eq!(rig.take(), []);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 16_000));
    assert_eq!(rig.take(), [load("b", true, 0)], "it never left its end");
}

/// An ad after the last song's end: the queue is still at its end, during the ad and after it.
#[test]
fn an_ad_after_the_end_leaves_the_queue_at_its_end() {
    for during in [true, false] {
        let rig = playing(&["a"], 0);
        let request = rig.player.take_radio_request().unwrap().id;
        let said = |report: PlayerReport| {
            rig.player.report(report);
            assert_eq!(rig.player.state().status, PlayerStatus::Ended, "radio during the ad: {during}");
        };
        said(report("a", ReportedState::Ended, 200_000, T));
        said(ad(ReportedState::Playing, 0, T + 250));
        said(ad(ReportedState::Playing, 5_000, T + 5_250));
        assert!(rig.player.state().ad);
        if !during {
            said(report("a", ReportedState::Ended, 200_000, T + 15_250));
        }
        rig.player.radio(request, Ok(items(&["r1"])));
        assert_eq!(rig.take(), [load("r1", true, 0)]);
    }
}

/// What the player still says of the load before is dropped, whatever it says, also of the same video.
#[test]
fn a_report_of_an_earlier_load_changes_nothing() {
    use ReportedState::*;
    for play in [true, false] {
        for states in [vec![Playing, Ended], vec![Paused, Ended], vec![Buffering], vec![Cued], vec![Unstarted]] {
            let rig = playing(&["x", "x", "y"], 0);
            if !play {
                assert!(rig.player.act(PlaybackAction::Pause, T));
            }
            rig.player.queue(if play { QueueOp::Play { index: 1 } } else { QueueOp::Remove { index: 0 } });
            rig.take();
            let before = (rig.player.state(), rig.player.current());
            for (k, &state) in states.iter().enumerate() {
                rig.player.report(PlayerReport { load_id: 1, ..report("x", state, 200_000, T + 10 + k as u64) });
            }
            assert_eq!((rig.player.state(), rig.player.current()), before, "{states:?}, play: {play}");
            assert_eq!(rig.take(), []);
        }
    }
}

#[test]
fn the_new_fields_use_the_wire_names() {
    let rig = playing_with(&["a", "x"], 1, 0);
    let state = serde_json::to_value(rig.player.state()).unwrap();
    assert_eq!((&state["autoplay"], &state["automatic"], &state["radio"], &state["ad"]), (&true.into(), &1.into(), &"idle".into(), &false.into()));
    let report: PlayerReport = serde_json::from_value(serde_json::json!({"videoId": "a", "state": "playing", "positionMs": 1, "positionAtMs": 2})).unwrap();
    assert!(!report.ad, "a report that does not say is of no ad");
    assert_eq!((report.load_id, report.ends), (0, 0), "nor of any load, nor of an end");
    let report: PlayerReport = serde_json::from_value(serde_json::json!({"videoId": "a", "state": "ended", "positionMs": 1, "positionAtMs": 2, "loadId": 7, "ends": 2})).unwrap();
    assert_eq!((report.load_id, report.ends), (7, 2));
    for (status, name) in [(RadioStatus::Idle, "idle"), (RadioStatus::Loading, "loading"), (RadioStatus::Empty, "empty"), (RadioStatus::Failed, "failed")] {
        assert_eq!(serde_json::to_value(status).unwrap(), name);
    }
}

fn failed_for(reason: &str) -> PlayerStatus {
    PlayerStatus::Failed { reason: reason.into() }
}

/// What the engine asks before it takes a silent page for a dead one.
#[test]
fn the_song_is_wanted_playing_from_the_play_to_the_pause_its_end_or_a_failure() {
    let rig = Rig::new(Queue { current: Some(0), ..queue_of(&["a"]) });
    assert!(!rig.player.wants().plays);
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert!(!rig.player.wants().plays, "cued where it was left");
    rig.player.act(PlaybackAction::Play, T);
    assert!(rig.player.wants().plays, "before it sounds");
    rig.player.act(PlaybackAction::Pause, T);
    assert!(!rig.player.wants().plays);
    let rig = playing(&["a"], 0);
    assert!(rig.player.wants().plays);
    rig.at(T + 5_000);
    rig.player.report(report("a", ReportedState::Paused, 5_000, T + 5_000));
    assert!(!rig.player.wants().plays, "paused by the page itself");
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    assert!(!rig.player.wants().plays);
    let rig = playing(&["a"], 0);
    rig.player.fail(Some(rig.last_id()), "ytmusic-crashed");
    assert!(!rig.player.wants().plays);
}

/// The audio of its page is worth listening to from then on.
#[test]
fn the_player_is_on_its_song_before_the_engine_has_it_and_only_in_its_mode() {
    let rig = Rig::new(Queue { current: Some(0), ..queue_of(&["a", "b"]) });
    assert!(!rig.player.is_on("a"));
    rig.player.show();
    assert!(rig.player.is_on("a"));
    assert!(!rig.player.is_on("b"));
    rig.player.act(PlaybackAction::Next, T);
    assert!(rig.player.is_on("b"));
    assert!(!rig.player.is_on("a"));
}

#[test]
fn a_song_is_loading_until_the_engine_has_it_even_to_wait() {
    let rig = Rig::new(Queue { current: Some(0), ..queue_of(&["a"]) });
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!((rig.player.wants().loading, rig.player.wants().plays), (true, false));
    rig.player.report(PlayerReport { load_id: rig.last_id(), ..report("a", ReportedState::Cued, 0, T) });
    assert!(!rig.player.wants().loading);
    let rig = Rig::new(Queue { current: Some(0), ..queue_of(&["a"]) });
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.leave();
    assert!(!rig.player.wants().loading, "nobody is there");
}

#[test]
fn an_engine_that_fails_stops_the_song_where_it_last_was_and_a_play_goes_on_from_there() {
    let rig = playing(&["a", "b"], 0);
    let session = rig.player.state().session;
    rig.at(T + 10_000);
    rig.player.fail(Some(rig.last_id()), "ytmusic-crashed");
    let state = rig.player.state();
    assert_eq!((state.status, state.current, state.frame_ready), (failed_for("ytmusic-crashed"), Some(0), false));
    assert!(state.queue.iter().all(|item| item.unplayable.is_none()), "nothing is marked");
    let now = rig.player.current().unwrap();
    assert_eq!((now.position_ms, now.playing), (10_000, false), "not 10 s ahead: the player died with its last word");
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 10_000);
    // Nobody waits for it, and one that comes up by itself starts nothing.
    assert_eq!(rig.player.wants().awaits, None);
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), []);
    // "Try again": it is waited for, and the song goes on.
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!((rig.player.wants().awaits, rig.player.state().status), (Some(session), PlayerStatus::Loading));
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), [load("a", true, 10_000)]);
    assert_eq!(rig.player.wants().awaits, None);
}

#[test]
fn a_failure_that_is_over_goes_on_by_itself_unless_the_person_paused() {
    let failed = || {
        let rig = playing(&["a"], 0);
        rig.at(T + 10_000);
        rig.player.fail(Some(rig.last_id()), "ytmusic-offline");
        rig.take();
        rig
    };
    let rig = failed();
    let (session, orders) = (rig.player.state().session, rig.player.wants().orders);
    rig.player.go_on();
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    let wants = rig.player.wants();
    assert_eq!((wants.awaits, wants.plays, wants.orders), (Some(session), true, orders), "nobody ordered it");
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), [load("a", true, 10_000)]);
    rig.player.go_on();
    assert_eq!(rig.take(), [], "nothing had failed");
    let rig = failed();
    rig.player.act(PlaybackAction::Pause, T + 11_000);
    rig.player.go_on();
    assert_eq!(rig.player.wants().awaits, None);
    let rig = failed();
    rig.player.leave();
    rig.player.go_on();
    assert_eq!(rig.player.wants().awaits, None);
}

#[test]
fn an_engine_that_never_came_up_fails_too() {
    let queue = Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) };
    let rig = Rig::new(queue);
    assert_eq!(rig.player.wants().awaits, None, "the mode is closed");
    rig.player.show();
    let session = rig.player.state().session;
    assert_eq!(rig.player.wants().awaits, Some(session));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.fail(None, "ytmusic-offline");
    assert_eq!((rig.player.state().status, rig.player.wants().awaits), (failed_for("ytmusic-offline"), None));
    rig.player.fail(None, "ytmusic-changed");
    assert_eq!(rig.player.state().status, failed_for("ytmusic-offline"), "one failure is told once");
    // Another song is another try.
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.player.wants().awaits, Some(session));
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", true, 0)]);
    // And so is another stay.
    rig.player.fail(Some(rig.last_id()), "ytmusic-changed");
    rig.player.leave();
    rig.player.show();
    assert_eq!(rig.player.wants().awaits, Some(session + 1));
}

#[test]
fn an_engine_that_fails_with_nothing_to_play_says_nothing() {
    let rig = Rig::new(Queue::default());
    rig.player.show();
    rig.player.fail(None, "ytmusic-offline");
    assert_eq!((rig.player.state().status, rig.player.wants().awaits), (PlayerStatus::Idle, None));
    rig.player.add(vec![item("a")], false, true);
    assert!(rig.player.wants().awaits.is_some(), "the song asks for it again");
}

#[test]
fn a_failure_of_another_load_is_dropped() {
    let rig = playing(&["a", "b"], 0);
    let old = rig.last_id();
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.fail(Some(old), "ytmusic-refused");
    rig.player.fail(None, "ytmusic-offline");
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    rig.player.leave();
    rig.take();
    rig.player.fail(Some(old + 1), "ytmusic-refused");
    assert_eq!(rig.player.state().status, PlayerStatus::Paused, "the mode is closed: nobody listens");
}

#[test]
fn a_load_the_player_lost_is_made_again_from_where_the_song_was() {
    let rig = playing(&["a", "b"], 0);
    let lost = rig.last_id();
    rig.at(T + 6_000);
    rig.player.reload(lost);
    assert_eq!(rig.take(), [load("a", true, 10_000)]);
    rig.player.reload(lost);
    assert_eq!(rig.take(), [], "once");
    // Paused, it waits there.
    rig.player.report(report("a", ReportedState::Playing, 10_000, T + 6_000));
    rig.player.act(PlaybackAction::Pause, T);
    rig.player.report(report("a", ReportedState::Paused, 12_000, T + 8_000));
    rig.take();
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 12_000)]);
}

#[test]
fn a_player_lost_at_the_end_of_the_queue_waits_at_the_songs_start() {
    let rig = playing(&["a"], 0);
    let mut end = report("a", ReportedState::Ended, 200_000, T + 1_000);
    end.ends = 1;
    rig.player.report(end);
    assert_eq!(rig.player.state().status, PlayerStatus::Ended);
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 0)]);
}

#[test]
fn a_seek_the_player_never_did_holds_through_its_loss() {
    // Paused: the clock is there at once, and the song comes back there.
    let paused = || {
        let rig = playing(&["a", "b"], 0);
        rig.player.act(PlaybackAction::Pause, T);
        rig.player.report(report("a", ReportedState::Paused, 12_000, T + 100));
        rig.at(T + 1_000);
        assert!(rig.player.act(PlaybackAction::Seek(45_000), T));
        rig.take();
        rig
    };
    let rig = paused();
    assert_eq!(rig.player.current().unwrap().position_ms, 45_000);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 45_000);
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 45_000)]);
    // Read before the seek, a report says nothing of it.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Paused, 12_000, T + 900));
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 45_000)]);
    // Lost again before it is there, and once more.
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 45_000)]);
    // Read after it, the player's word is what counts.
    let rig = paused();
    rig.player.report(report("a", ReportedState::Paused, 44_800, T + 1_100));
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", false, 44_800)]);
    // Playing, with the page on its way back; and a failure keeps the place too.
    let rig = playing(&["a", "b"], 0);
    rig.player.reload(rig.last_id());
    rig.at(T + 1_000);
    rig.player.act(PlaybackAction::Seek(45_000), T);
    rig.take();
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", true, 45_000)]);
    rig.player.act(PlaybackAction::Seek(50_000), T);
    rig.player.fail(Some(rig.last_id()), "ytmusic-crashed");
    rig.player.act(PlaybackAction::Play, T);
    rig.take();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", true, 50_000)]);
}

#[test]
fn a_seek_before_the_player_is_there_is_where_it_starts() {
    let rig = Rig::new(Queue { current: Some(0), position_ms: 12_000, ..queue_of(&["a"]) });
    rig.player.show();
    assert!(rig.player.act(PlaybackAction::Seek(45_000), T));
    assert_eq!(rig.player.current().unwrap().position_ms, 45_000);
    rig.player.act(PlaybackAction::Play, T);
    rig.player.act(PlaybackAction::Seek(50_000), T);
    rig.take();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", true, 50_000)]);
}

#[test]
fn a_song_played_again_from_its_end_starts_over_even_if_its_player_goes() {
    let rig = playing(&["a"], 0);
    let mut end = report("a", ReportedState::Ended, 200_000, T + 1_000);
    end.ends = 1;
    rig.player.report(end);
    rig.at(T + 5_000);
    rig.player.act(PlaybackAction::Play, T);
    rig.take();
    rig.player.reload(rig.last_id());
    assert_eq!(rig.take(), [load("a", true, 0)]);
}

#[test]
fn each_wait_for_the_engine_is_told_once_as_it_starts() {
    let mut rig = Rig::new(queue_of(&["a", "b"]));
    let waits = Arc::new(AtomicU64::new(0));
    let told = waits.clone();
    rig.player.player = rig.player.player.whose_wait_is_told_to(Arc::new(move || {
        told.fetch_add(1, Ordering::SeqCst);
    }));
    let waits = || waits.swap(0, Ordering::SeqCst);
    let ready = |rig: &Rig| rig.player.frame_ready(rig.player.state().session);
    rig.player.state();
    assert_eq!(waits(), 0);
    rig.player.show();
    rig.player.state();
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(waits(), 1, "the mode opened");
    ready(&rig);
    assert_eq!(waits(), 0);
    // After a failure no order leaves, and it is waited for again: a play, or another song.
    for again in [|rig: &Rig| assert!(rig.player.act(PlaybackAction::Play, T)), |rig: &Rig| drop(rig.player.queue(QueueOp::Play { index: 1 }))] {
        rig.player.fail(Some(rig.last_id()), "ytmusic-crashed");
        assert_eq!(waits(), 0);
        rig.take();
        again(&rig);
        assert_eq!((waits(), rig.take()), (1, vec![]));
        ready(&rig);
    }
    // Closed, a play opens the mode again; so does another stay.
    rig.player.hide();
    assert_eq!(waits(), 0);
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(waits(), 1);
    rig.player.leave();
    rig.player.show();
    assert_eq!(waits(), 1);
}

#[test]
fn an_order_is_the_persons_or_the_queues_and_never_a_reload() {
    let rig = playing(&["a", "b"], 0);
    let mut before = rig.player.wants().orders;
    let mut ordered = |rig: &Rig| rig.player.wants().orders - std::mem::replace(&mut before, rig.player.wants().orders);
    rig.player.reload(rig.last_id());
    rig.player.act(PlaybackAction::Pause, T);
    rig.player.act(PlaybackAction::Seek(5_000), T);
    assert_eq!(ordered(&rig), 0);
    rig.player.act(PlaybackAction::Play, T);
    assert_eq!(ordered(&rig), 1);
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(ordered(&rig), 1);
    assert!(rig.player.wants().shown);
    rig.player.leave();
    assert!(!rig.player.wants().shown);
}

// The two recordings of a song: its own and its clip.

/// The song `id`, whose clip is `<id>-clip`, 30 s longer.
fn with_clip(id: &str) -> QueueItem {
    let clip = item(&format!("{id}-clip"));
    let pair = Pair { video_id: clip.video_id, kind: ResultKind::Video, duration_ms: Some(230_000), thumbnail_url: clip.thumbnail_url, segments: vec![] };
    QueueItem { pair: Some(pair), ..item(id) }
}

fn paired(ids: &[&str]) -> Queue {
    Queue { items: ids.iter().map(|id| with_clip(id)).collect(), ..Queue::default() }
}

/// `a` plays at 10 s, at `T`, in the song's own recording.
fn playing_paired(ids: &[&str]) -> Rig {
    let rig = playing_queue(paired(ids), 0);
    rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [], "it is that one already");
    rig
}

#[test]
fn the_song_goes_on_in_its_clip_and_back_from_the_same_point() {
    let rig = playing_paired(&["a", "b"]);
    rig.at(T + 5_000);
    let state = rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), [load("a-clip", true, 15_000)]);
    let turned = &state.queue[0];
    assert_eq!((state.current, turned.title.as_deref(), turned.duration_ms), (Some(0), Some("title a"), Some(230_000)), "the same song of the queue");
    assert_eq!(turned.thumbnail_url, item("a-clip").thumbnail_url);
    assert_eq!(turned.pair.as_ref().map(|pair| (pair.video_id.as_str(), pair.kind)), Some(("a", ResultKind::Song)));
    assert_eq!(rig.player.current().unwrap().position_ms, 15_000, "nothing jumps while it loads");
    let saved = rig.saved.lock().unwrap().last().unwrap().clone();
    assert_eq!((saved.items[0].video_id.as_str(), saved.position_ms), ("a-clip", 15_000));
    // Asked for again, as any other setting saved does: nothing.
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), []);
    rig.player.report(report("a-clip", ReportedState::Playing, 15_000, T + 6_000));
    rig.at(T + 8_000);
    let state = rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [load("a", true, 17_000)]);
    assert_eq!(state.queue[0], with_clip("a"), "as it was");
}

#[test]
fn a_paused_song_turns_and_stays_paused() {
    let rig = playing_paired(&["a"]);
    rig.player.act(PlaybackAction::Pause, T);
    rig.player.report(report("a", ReportedState::Paused, 10_000, T + 250));
    rig.take();
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), [load("a-clip", false, 10_000)]);
}

#[test]
fn a_seek_the_player_has_not_answered_is_where_the_other_recording_starts() {
    let rig = playing_paired(&["a"]);
    rig.player.act(PlaybackAction::Seek(90_000), T);
    rig.take();
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), [load("a-clip", true, 90_000)]);
}

#[test]
fn a_shorter_recording_starts_before_its_end() {
    let rig = playing_paired(&["a"]);
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(report("a-clip", ReportedState::Playing, 220_000, T));
    rig.take();
    rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [load("a", true, 200_000 - END_ROOM_MS)]);
}

#[test]
fn the_next_songs_play_in_the_chosen_recording_and_one_with_no_other_as_it_is() {
    let mut queue = paired(&["a", "b"]);
    queue.items.push(item("c"));
    let rig = playing_queue(queue, 0);
    rig.player.set_recording(ResultKind::Video);
    rig.take();
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.take(), [load("b-clip", true, 0)]);
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.take(), [load("c", true, 0)]);
    rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [], "c has no other");
    rig.player.act(PlaybackAction::Previous, T);
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn an_ad_is_not_skipped_and_the_song_turns_after_it() {
    let rig = playing_paired(&["a"]);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(ad(ReportedState::Playing, 1_250, T + 500));
    assert_eq!(rig.take(), []);
    rig.player.report(report("a", ReportedState::Playing, 10_250, T + 750));
    assert!(matches!(&rig.take()[..], [PlayerCommand::Load { video_id, play: true, start_ms: 10_250..=10_300, .. }] if video_id == "a-clip"));
    // Changed and changed back over an ad: nothing turns, and the song goes on.
    let rig = playing_paired(&["a"]);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.player.set_recording(ResultKind::Video);
    rig.player.set_recording(ResultKind::Song);
    rig.player.report(report("a", ReportedState::Playing, 10_250, T + 500));
    assert_eq!(rig.take(), []);
    assert!(rig.player.current().unwrap().playing);
}

/// The mode left over an ad: what opens it again has the recording chosen by then.
#[test]
fn a_choice_an_ad_held_back_is_kept_when_the_mode_closes() {
    let rig = playing_paired(&["a"]);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.player.set_recording(ResultKind::Video);
    rig.player.leave();
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert!(rig.take().contains(&load("a-clip", false, 10_250)));
}

#[test]
fn before_the_player_is_there_the_load_that_waits_is_the_other_recording() {
    let rig = Rig::new(paired(&["a"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a-clip", true, 0)]);
}

/// As the app starts: the choice is told to a player whose mode is closed. Nothing is asked for, and the song is where it
/// was left.
#[test]
fn with_the_mode_closed_a_choice_loads_nothing() {
    let rig = Rig::new(Queue { current: Some(0), position_ms: 42_000, ..paired(&["a"]) });
    let orders = rig.player.wants().orders;
    rig.player.set_recording(ResultKind::Video);
    assert_eq!((rig.take(), rig.player.wants().orders), (vec![], orders));
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [PlayerCommand::Show, load("a-clip", false, 42_000)]);
}

#[test]
fn a_song_that_ended_waits_at_the_start_of_its_other_recording() {
    let rig = playing_paired(&["a"]);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 250));
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.take(), [load("a-clip", false, 0)]);
}

/// A mark is of one recording: the other may play.
#[test]
fn a_song_marked_in_one_recording_is_tried_in_the_other() {
    let rig = playing_paired(&["a", "b"]);
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(failed("a-clip", 101));
    assert!(rig.player.state().queue[0].unplayable.is_some());
    rig.take();
    assert_eq!(rig.player.set_recording(ResultKind::Song).queue[0], with_clip("a"));
}

#[test]
fn a_radio_on_its_way_is_still_of_the_song_that_turned_and_never_repeats_it() {
    let rig = playing_paired(&["a"]);
    let request = rig.player.take_radio_request().unwrap();
    assert_eq!(request.seed, "a");
    rig.player.set_recording(ResultKind::Video);
    assert_eq!(rig.player.take_radio_request(), None, "one song, one radio");
    let clip_alone = QueueItem { pair: None, ..item("b-clip") };
    rig.player.radio(request.id, Ok(vec![item("a"), item("a-clip"), with_clip("b"), clip_alone, item("c")]));
    assert_eq!(drawn(&rig.player.state()), "[a-clip] | b c");
}

// The other recordings of the songs that came with none.

fn pairs_asked(rig: &Rig) -> Option<Vec<String>> {
    rig.player.take_pairs_request().map(|request| request.video_ids)
}

#[test]
fn the_pairs_of_the_song_that_plays_and_of_the_ones_after_it_are_asked_for_once() {
    let mut queue = paired(&["a", "b", "c"]);
    queue.items.extend(["d", "e", "d"].map(item));
    queue.items[0].pair = None;
    queue.items[1].pair = None;
    let rig = playing_queue(queue, 1);
    let request = rig.player.take_pairs_request().unwrap();
    assert_eq!(request.video_ids, ["b", "d", "e"], "not the one gone by, nor the one that has it, and each once");
    assert_eq!(pairs_asked(&rig), None, "one request at a time");
    rig.player.pairs(request.id, Ok(vec![with_clip("d"), item("b")]));
    let state = rig.player.state();
    assert_eq!([&state.queue[3], &state.queue[5]], [&with_clip("d"); 2]);
    assert_eq!([&state.queue[1], &state.queue[4]].map(|item| item.pair.is_some()), [false; 2]);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().items, state.queue);
    assert_eq!(pairs_asked(&rig), None, "the others have none");
    rig.player.add(vec![item("f")], false, false);
    assert_eq!(pairs_asked(&rig), Some(vec!["f".into()]));
}

#[test]
fn no_pair_is_asked_for_before_the_player_is_there_nor_too_many_at_once() {
    let ids: Vec<String> = (0..PAIRS_BATCH + 3).map(|n| format!("s{n}")).collect();
    let rig = Rig::new(Queue { items: ids.iter().map(|id| item(id)).collect(), current: Some(0), ..Queue::default() });
    assert_eq!(pairs_asked(&rig), None, "closed");
    rig.player.show();
    assert_eq!(pairs_asked(&rig), None, "nobody can answer yet");
    rig.player.frame_ready(rig.player.state().session);
    let first = rig.player.take_pairs_request().unwrap();
    assert_eq!(first.video_ids, ids[..PAIRS_BATCH]);
    rig.player.pairs(first.id, Ok(vec![]));
    assert_eq!(pairs_asked(&rig).unwrap(), ids[PAIRS_BATCH..]);
}

#[test]
fn pairs_that_did_not_come_are_asked_for_again_later_and_a_late_answer_is_dropped() {
    let rig = playing(&["a"], 0);
    let first = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(first.id, Err(()));
    rig.at(T + RADIO_RETRY_MS - 1);
    assert_eq!(pairs_asked(&rig), None);
    rig.at(T + RADIO_RETRY_MS);
    let second = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(first.id, Ok(vec![with_clip("a")]));
    assert_eq!(rig.player.state().queue[0].pair, None);
    rig.player.pairs(second.id, Ok(vec![with_clip("a")]));
    assert_eq!(rig.player.state().queue[0], with_clip("a"));
}

/// A radio asked for with no account may bring a song and its clip apart: once they are known for one, it plays once.
#[test]
fn an_automatic_song_that_is_the_other_recording_of_one_before_it_goes() {
    // `b-clip` waits by hand, and `a-clip`, `c` and `c-clip` came with the radio.
    let mut queue = queue_of(&["a", "b", "b-clip", "a-clip", "c", "d", "c-clip"]);
    queue.automatic = 4;
    let rig = playing_queue(queue.clone(), 0);
    let answer = |rig: &Rig| {
        let request = rig.player.take_pairs_request().unwrap();
        rig.player.pairs(request.id, Ok(["a", "b", "c"].map(with_clip).to_vec()));
    };
    answer(&rig);
    assert_eq!(drawn(&rig.player.state()), "[a] b b-clip | c d");
    assert_eq!(rig.take(), [], "what plays goes on");
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().automatic, 2);
    // The clip came first: it stays, and its song goes.
    let mut first = queue_of(&["x", "a-clip", "a"]);
    first.automatic = 2;
    let rig = playing_queue(first, 0);
    answer(&rig);
    assert_eq!(drawn(&rig.player.state()), "[x] | a-clip");
    // One that plays, or has played, is no automatic one any more.
    let rig = playing_queue(queue, 3);
    answer(&rig);
    assert_eq!(drawn(&rig.player.state()), "a b b-clip [a-clip] | c d");
}

/// A clip in the queue is given as the other recording of its song.
#[test]
fn a_clips_pair_is_its_song() {
    let rig = playing(&["a-clip"], 0);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Ok(vec![with_mapped_clip()]));
    let pair = rig.player.state().queue[0].pair.clone().unwrap();
    assert_eq!((pair.video_id.as_str(), pair.kind, pair.segments[0]), ("a", ResultKind::Song, segment(12_000, 0, 60_000)));
    assert_eq!(rig.take(), []);
}

/// The choice is of the songs to come: what plays goes on, until its button is pressed.
#[test]
fn a_pair_that_comes_late_never_changes_what_plays_and_a_press_does() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_recording(ResultKind::Video);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Ok(vec![with_clip("a"), with_clip("b")]));
    rig.player.report(report("a", ReportedState::Playing, 10_250, T + 250));
    rig.at(T + 250);
    // What else is saved with the choice says it again.
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(report("a", ReportedState::Playing, 10_500, T + 500));
    assert_eq!(rig.take(), []);
    rig.at(T + 500);
    rig.player.press_recording(ResultKind::Video);
    assert_eq!(rig.take(), [load("a-clip", true, 10_500)]);
    rig.player.press_recording(ResultKind::Video);
    assert_eq!(rig.take(), [], "it is that one already");
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.take(), [load("b-clip", true, 0)]);
}

/// The page went, or came back, with the same song: it is still not the person who turns it.
#[test]
fn a_song_whose_pair_came_late_is_loaded_again_as_it_was_until_the_press() {
    let late = || {
        let rig = playing(&["a", "b"], 0);
        rig.player.set_recording(ResultKind::Video);
        let request = rig.player.take_pairs_request().unwrap();
        rig.player.pairs(request.id, Ok(vec![with_clip("a"), with_clip("b")]));
        rig
    };
    let loaded = |rig: &Rig| rig.take().into_iter().filter_map(|command| if let PlayerCommand::Load { video_id, .. } = command { Some(video_id) } else { None }).collect::<Vec<_>>();
    type Goes = fn(&Rig);
    let again: [(&str, Goes); 4] = [
        ("reloaded", |rig| rig.player.reload(rig.last_id())),
        ("the network came back", |rig| {
            rig.player.fail(Some(rig.last_id()), "network");
            rig.player.go_on();
            rig.player.frame_ready(rig.player.state().session);
        }),
        ("the mode was left", |rig| {
            rig.player.leave();
            rig.player.show();
            rig.player.frame_ready(rig.player.state().session);
        }),
        ("played after a failure", |rig| {
            rig.player.report(failed("a", 153));
            rig.player.act(PlaybackAction::Play, T);
        }),
    ];
    for (what, goes) in again {
        let rig = late();
        goes(&rig);
        assert_eq!(loaded(&rig), ["a"], "{what}");
        rig.player.press_recording(ResultKind::Video);
        assert_eq!(loaded(&rig), ["a-clip"], "{what}, and pressed");
    }
    // The one that takes its place, with the mode closed, is another song.
    let rig = late();
    rig.player.leave();
    rig.player.hide();
    rig.player.queue(QueueOp::Remove { index: 0 });
    rig.take();
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(loaded(&rig), ["b-clip"]);
}

#[test]
fn a_press_over_an_ad_waits_for_its_end_and_a_choice_alone_does_not_turn_a_late_pair() {
    let pressed = |presses: bool| {
        let rig = playing(&["a"], 0);
        rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
        rig.player.set_recording(ResultKind::Video);
        let request = rig.player.take_pairs_request().unwrap();
        rig.player.pairs(request.id, Ok(vec![with_clip("a")]));
        if presses {
            rig.player.press_recording(ResultKind::Video);
        }
        rig.player.report(ad(ReportedState::Playing, 1_250, T + 500));
        assert_eq!(rig.take(), []);
        rig.player.report(report("a", ReportedState::Playing, 10_250, T + 750));
        rig.take().len()
    };
    assert_eq!([true, false].map(pressed), [1, 0]);
}

/// Another song came over the ad: it was not the one the button was pressed for.
#[test]
fn a_press_held_by_an_ad_is_not_of_the_next_song() {
    let mut queue = paired(&["a"]);
    queue.items.push(item("b"));
    let rig = playing_queue(queue, 0);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.player.press_recording(ResultKind::Video);
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.take(), [load("b", true, 0)]);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Ok(vec![with_clip("b")]));
    rig.player.report(report("b", ReportedState::Playing, 250, T + 500));
    assert_eq!(rig.take(), []);
}

#[test]
fn a_queue_of_before_there_were_pairs_is_read_and_written_the_same() {
    let old = r#"{"videoId":"a","title":"t","channel":"c","durationMs":1,"thumbnailUrl":null,"unplayable":null,"from":"innertube"}"#;
    let item: QueueItem = serde_json::from_str(old).unwrap();
    assert_eq!(item.pair, None);
    assert!(!serde_json::to_string(&item).unwrap().contains("pair"));
    assert!(!serde_json::to_string(&with_clip("a")).unwrap().contains("segments"));
    let paired = with_mapped_clip();
    let wire = serde_json::to_string(&paired).unwrap();
    assert!(wire.contains(r#""pair":{"videoId":"a-clip","kind":"video""#), "{wire}");
    assert_eq!(serde_json::from_str::<QueueItem>(&wire).unwrap(), paired);
}

fn segment(own_ms: u64, pair_ms: u64, length_ms: u64) -> Segment {
    Segment { own_ms, pair_ms, length_ms }
}

/// `a`, whose clip opens with 12 s of its own, and has a scene of 20 s of its own at 72 s and another at 152 s.
fn with_mapped_clip() -> QueueItem {
    let mut item = with_clip("a");
    item.pair.as_mut().unwrap().segments = vec![segment(0, 12_000, 60_000), segment(60_000, 92_000, 60_000), segment(120_000, 172_000, 50_000)];
    item
}

#[test]
fn a_point_of_one_stretch_is_that_far_into_the_other_recordings() {
    let mut pair = with_clip("a").pair.unwrap();
    pair.segments = vec![segment(5_000, 17_000, 100_000)];
    let at = |position_ms| super::source::same_point(position_ms, &pair, None);
    assert_eq!([at(5_000), at(40_000), at(104_999)], [17_000, 52_000, 116_999]);
    // Before it and after it, the same time.
    assert_eq!([at(4_999), at(105_000), at(150_000)], [4_999, 105_000, 150_000]);
    // One not started starts at the start, with the clip's opening.
    pair.segments = vec![segment(0, 17_000, 100_000)];
    assert_eq!([0, 1].map(|position_ms| super::source::same_point(position_ms, &pair, None)), [0, 17_001]);
}

/// Measured: a song of 162 s whose clip, of 230 s, has a scene of its own before, between and after its three stretches.
#[test]
fn a_real_map_of_three_stretches_goes_there_and_back() {
    let mut song = with_clip("a");
    song.duration_ms = Some(162_000);
    let pair = song.pair.as_mut().unwrap();
    pair.duration_ms = Some(230_000);
    pair.segments = vec![segment(0, 48_834, 60_420), segment(60_421, 111_493, 62_567), segment(124_500, 187_975, 29_948)];
    let mut clip = song.clone();
    assert!(clip.turn());
    let to = |item: &QueueItem, position_ms| super::source::same_point(position_ms, item.pair.as_ref().unwrap(), None);
    for (in_song, in_clip) in [(1, 48_835), (60_419, 109_253), (60_421, 111_493), (122_987, 174_059), (124_500, 187_975), (154_447, 217_922)] {
        assert_eq!((to(&song, in_song), to(&clip, in_clip)), (in_clip, in_song));
    }
    // Where only one of them has something, the other is at the same time, and never past its end.
    assert_eq!([20_000, 110_000, 180_000, 225_000].map(|at| to(&clip, at)), [20_000, 110_000, 160_000, 160_000]);
    assert_eq!([60_420, 123_500, 158_000].map(|at| to(&song, at)), [60_420, 123_500, 158_000]);
}

#[test]
fn a_map_never_goes_past_the_other_recordings_end() {
    let mut pair = with_clip("a").pair.unwrap();
    pair.segments = vec![segment(0, 200_000, 100_000), segment(100_000, u64::MAX, 100_000)];
    let at = |position_ms| super::source::same_point(position_ms, &pair, None);
    assert_eq!([at(10_000), at(60_000), at(150_000)], [210_000, 230_000 - END_ROOM_MS, 230_000 - END_ROOM_MS]);
}

#[test]
fn with_no_map_the_other_recording_goes_on_at_the_same_time() {
    let pair = with_clip("a").pair.unwrap();
    assert_eq!([0, 90_000, 229_000].map(|position_ms| super::source::same_point(position_ms, &pair, None)), [0, 90_000, 230_000 - END_ROOM_MS]);
}

#[test]
fn past_the_clips_own_scenes_the_song_and_the_clip_are_at_the_same_point_of_it() {
    let rig = playing_queue(Queue { items: vec![with_mapped_clip()], ..Queue::default() }, 0);
    let there_and_back = |song_ms, clip_ms| {
        rig.player.report(report("a", ReportedState::Playing, song_ms, T));
        rig.take();
        rig.player.set_recording(ResultKind::Video);
        assert_eq!(rig.take(), [load("a-clip", true, clip_ms)]);
        rig.player.report(report("a-clip", ReportedState::Playing, clip_ms, T));
        let state = rig.player.set_recording(ResultKind::Song);
        assert_eq!(rig.take(), [load("a", true, song_ms)]);
        assert_eq!(state.queue[0], with_mapped_clip(), "as it was");
    };
    there_and_back(10_000, 22_000);
    there_and_back(90_000, 122_000);
    there_and_back(130_000, 182_000);
    // A scene only the clip has: the song is at the same time.
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(report("a-clip", ReportedState::Playing, 80_000, T));
    rig.take();
    rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [load("a", true, 80_000)]);
}

#[test]
fn the_song_that_plays_chosen_again_starts_again() {
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Playing, 60_000, T + 250));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.take(), [load("a", true, 0)]);
}
