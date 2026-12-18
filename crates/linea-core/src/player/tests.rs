use super::*;
use crate::playback::{NowPlayingSource, PlaybackAction};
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
        from: ItemSource::Innertube,
        artists: Vec::new(),
    }
}

fn stale(id: &str) -> QueueItem {
    QueueItem { title: None, channel: None, duration_ms: None, thumbnail_url: None, from: ItemSource::Player, ..item(id) }
}

fn queue_of(ids: &[&str]) -> Queue {
    Queue { items: ids.iter().map(|id| item(id)).collect(), current: None, position_ms: 0 }
}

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
        load_id: None,
        title: None,
        author: None,
    }
}

fn failed(id: &str, code: u16) -> PlayerReport {
    PlayerReport { error: Some(code), ..report(id, ReportedState::Unstarted, 0, T) }
}

/// A `Load` as [`Rig::take`] shows it: its `load_id` is checked apart (`each_load_has_its_own_id`).
fn load(id: &str, play: bool, start_ms: u64) -> PlayerCommand {
    PlayerCommand::Load { video_id: id.into(), play, start_ms, load_id: 0 }
}

/// A player with a sink and a persist that record what they get, on a wall clock at `T` until moved.
struct Rig {
    player: YouTubePlayer,
    commands: Arc<Mutex<Vec<SessionCommand>>>,
    saved: Arc<Mutex<Vec<Queue>>>,
    clock: Arc<AtomicU64>,
}

impl Rig {
    fn new(queue: Queue) -> Self {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let saved = Arc::new(Mutex::new(Vec::new()));
        let clock = Arc::new(AtomicU64::new(T));
        let (sent, kept, now) = (commands.clone(), saved.clone(), clock.clone());
        let player = YouTubePlayer::with_own_cell(
            queue,
            Arc::new(move |command| sent.lock().unwrap().push(command)),
            Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())),
            OwnCell::default(),
        )
        .with_clock(Arc::new(move || now.load(Ordering::SeqCst)));
        Self { player, commands, saved, clock }
    }

    /// Moves the wall clock to `ms`.
    fn at(&self, ms: u64) {
        self.clock.store(ms, Ordering::SeqCst);
    }

    /// The commands sent since the last call, each `Load`'s `load_id` set to 0 ([`load`]).
    fn take(&self) -> Vec<PlayerCommand> {
        self.take_stamped().into_iter().map(|sent| sent.command).collect()
    }

    /// The same, with the stay each was decided in.
    fn take_stamped(&self) -> Vec<SessionCommand> {
        let mut commands = std::mem::take(&mut *self.commands.lock().unwrap());
        for sent in &mut commands {
            if let PlayerCommand::Load { load_id, .. } = &mut sent.command {
                *load_id = 0;
            }
        }
        commands
    }

    /// The `load_id` of the last `Load` sent, without taking the commands.
    fn last_load_id(&self) -> u64 {
        self.commands.lock().unwrap().iter().rev().find_map(|c| match &c.command {
            PlayerCommand::Load { load_id, .. } => Some(*load_id),
            _ => None,
        }).expect("a Load was sent")
    }

    fn saves(&self) -> usize {
        self.saved.lock().unwrap().len()
    }

    fn loads(&self) -> usize {
        self.commands.lock().unwrap().iter().filter(|c| matches!(c.command, PlayerCommand::Load { .. })).count()
    }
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
fn minimizing_pauses() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    assert!(rig.player.state().shown);
    assert!(!rig.player.state().visible);
}

#[test]
fn play_after_minimize_does_not_wait_for_the_frame() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    rig.take();
    assert!(rig.player.act(PlaybackAction::Play, T));
    assert_eq!(rig.take(), [PlayerCommand::Show, PlayerCommand::Play]);
    assert!(rig.player.state().visible);
    rig.player.set_window(true, true);
    rig.take();
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [PlayerCommand::Show, load("b", true, 0)]);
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
fn ended_while_hidden_never_plays() {
    let rig = playing(&["a", "b"], 0);
    rig.player.set_window(true, true);
    rig.take();
    rig.player.report(report("a", ReportedState::Ended, 200_000, T));
    assert_eq!(rig.take(), [load("b", false, 0)]);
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
    assert!(rig.player.current().is_none(), "no report of b yet");
    assert_eq!(rig.take(), [], "a's end does not advance b");
    assert_eq!(rig.player.state().current, Some(1));
    rig.player.report(report("b", ReportedState::Playing, 1_000, T + 300));
    assert_eq!(rig.player.current().unwrap().video_id.as_deref(), Some("b"));
}

#[test]
fn the_players_title_fills_a_stale_item() {
    let queue = Queue { items: vec![stale("a")], current: None, position_ms: 0 };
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
    player.report(PlayerReport { author: Some("  Ed Sheeran ".into()), ..report("a", ReportedState::Playing, 0, T) });
    assert_eq!(cell.names().0.as_deref(), Some("Ed Sheeran"));
    player.leave();
    player.hide();
    assert_eq!(cell.names().0.as_deref(), Some("Ed Sheeran"), "leaving and hiding keep it");
    player.report(PlayerReport { author: Some("Someone else".into()), ..report("b", ReportedState::Playing, 0, T) });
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
    let sink: Arc<dyn Fn(SessionCommand) + Send + Sync> = Arc::new(move |sent| {
        if sent.command == PlayerCommand::Show && block.load(Ordering::SeqCst) {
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
    player.report(report("a", ReportedState::Playing, 60_000, T));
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
    let sink: Arc<dyn Fn(SessionCommand) + Send + Sync> = Arc::new(move |sent| {
        if sent.command == PlayerCommand::Stop {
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
    player.report(report("a", ReportedState::Playing, 60_000, T + 1_000));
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
    let sink: Arc<dyn Fn(SessionCommand) + Send + Sync> = Arc::new(move |sent| {
        if matches!(sent.command, PlayerCommand::Seek { .. }) {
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
    player.report(report("a", ReportedState::Playing, 60_000, T + 1_000));
    // Another thread is delivering a Seek, and its sink has not returned.
    let seeking = { let player = player.clone(); std::thread::spawn(move || player.act(PlaybackAction::Seek(70_000), T)) };
    entered.recv().unwrap();
    player.quit();
    assert_eq!(saved.lock().unwrap().last().unwrap().position_ms, 60_000, "on disk when quit returns");
    release_tx.send(()).unwrap();
    seeking.join().unwrap();
    assert_eq!(saved.lock().unwrap().last().unwrap().position_ms, 60_000, "and still the last save");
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
    player.report(PlayerReport { author: Some("EdSheeranVEVO".into()), ..report("a", ReportedState::Playing, 0, T) });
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
    player.report(PlayerReport { author: Some("Artist A - Topic".into()), ..report("a", ReportedState::Playing, 0, T) });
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
fn minimizing_while_failed_pauses() {
    // A failed video may still start (a late start, or YouTube's own play): minimizing pauses it
    // whatever the status says.
    let rig = loading_b();
    let at = T + 1_000 + UNSTARTED_LIMIT_MS;
    rig.at(at);
    rig.player.report(report("b", ReportedState::Unstarted, 0, at));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "anti-bot".into() });
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    // It starts anyway while minimized: the guard pauses it again.
    rig.at(at + 2_000);
    rig.player.report(report("b", ReportedState::Playing, 0, at + 2_000));
    assert_eq!(rig.take(), [PlayerCommand::Pause], "never plays minimized");
    // After a player error too.
    let rig = playing(&["a"], 0);
    rig.player.report(failed("a", 153));
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    // And with nothing playing (paused): one Pause, harmless.
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Paused, 10_000, T + 100));
    rig.take();
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
}

#[test]
fn a_stale_report_never_skips_a_repeated_video() {
    let rig = playing(&["x", "x", "y"], 0);
    rig.at(T + 1_000);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("x", true, 0)]);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 900));
    assert_eq!(rig.take(), [], "read before the second copy's Load: about the first copy");
    assert_eq!(rig.player.state().current, Some(1));
    rig.player.report(report("x", ReportedState::Playing, 0, T + 1_200));
    assert_eq!(rig.player.current().unwrap().position_ms, 0);
}

#[test]
fn playing_while_minimized_is_paused() {
    let rig = playing(&["a"], 0);
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    rig.player.report(report("a", ReportedState::Playing, 11_000, T + 1_000));
    assert_eq!(rig.take(), [PlayerCommand::Pause], "a Load that crossed the minimize started it");
    rig.player.set_window(true, false);
    rig.player.report(report("a", ReportedState::Playing, 12_000, T + 2_000));
    assert_eq!(rig.take(), [], "visible again: it may play");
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
    // The window minimizes while it is being shown: its event reaches the player from inside the sink.
    let commands = Arc::new(Mutex::new(Vec::new()));
    let me: Arc<OnceLock<Weak<YouTubePlayer>>> = Arc::new(OnceLock::new());
    let (sent, slot) = (commands.clone(), me.clone());
    let sink = Arc::new(move |stamped: SessionCommand| {
        let shown = stamped.command == PlayerCommand::Show;
        sent.lock().unwrap().push(stamped.command);
        if let Some(player) = slot.get().and_then(Weak::upgrade).filter(|_| shown) {
            player.set_window(true, true);
        }
    });
    let player = Arc::new(
        YouTubePlayer::with_own_cell(queue_of(&["a"]), sink, Arc::new(|_: &Queue| {}), OwnCell::default()).with_clock(Arc::new(|| T)),
    );
    me.set(Arc::downgrade(&player)).ok();
    player.show();
    player.frame_ready(player.state().session);
    commands.lock().unwrap().clear();
    player.queue(QueueOp::Play { index: 0 });
    let first = PlayerCommand::Load { video_id: "a".into(), play: true, start_ms: 0, load_id: 1 };
    assert_eq!(*commands.lock().unwrap(), [PlayerCommand::Show, first, PlayerCommand::Pause], "the Pause decided during Show goes after the Load");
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
    rig.player.set_window(true, true); // minimized: the waiting Load becomes a cue
    rig.player.set_window(true, false);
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
    rig.player.report(PlayerReport { load_id: Some(first), position_at_ms: T + 100, ..failed("b", 150) });
    assert_eq!(rig.take(), [], "no advance");
    let state = rig.player.state();
    assert_eq!((state.current, state.status.clone(), state.queue[1].unplayable), (Some(1), PlayerStatus::Loading, None));
    // `b`'s own error marks it and the queue goes on.
    rig.player.report(PlayerReport { load_id: Some(second), position_at_ms: T + 200, ..failed("b", 150) });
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
    rig.player.report(PlayerReport { load_id: Some(1), position_at_ms: T + 1_100, ..failed("x", 101) });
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
fn a_minimize_during_a_load_ends_the_unstarted_count() {
    // The count runs only while a play is wanted in sight: minimizing pauses the load, and a paused
    // load that stays at −1 is not the anti-bot screen.
    let rig = loading_b();
    rig.at(T + 1_250);
    rig.player.report(report("b", ReportedState::Unstarted, 0, T + 1_250));
    rig.at(T + 2_000);
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    let mut at = T + 2_250;
    while at <= T + 1_000 + 3 * UNSTARTED_LIMIT_MS {
        rig.at(at);
        rig.player.report(report("b", ReportedState::Unstarted, 0, at));
        assert!(!matches!(rig.player.state().status, PlayerStatus::Failed { .. }), "{} ms after the Load, minimized", at - T - 1_000);
        at += 250;
    }
    // Back in sight, the person plays: the count starts again from that play.
    rig.player.set_window(true, false);
    let played_at = at;
    rig.at(played_at);
    assert!(rig.player.act(PlaybackAction::Play, played_at));
    assert_eq!(rig.take(), [PlayerCommand::Play]);
    rig.at(played_at + UNSTARTED_LIMIT_MS - 1);
    rig.player.report(report("b", ReportedState::Unstarted, 0, played_at + UNSTARTED_LIMIT_MS - 1));
    assert_eq!(rig.player.state().status, PlayerStatus::Loading);
    rig.at(played_at + UNSTARTED_LIMIT_MS);
    rig.player.report(report("b", ReportedState::Unstarted, 0, played_at + UNSTARTED_LIMIT_MS));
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

/// Signing in or out of YouTube frames a new player without leaving the mode: the clock freezes, the
/// stay changes, and the new frame plays the item from where it was.
#[test]
fn reframe_starts_a_new_stay_where_the_video_was() {
    let rig = playing(&["a", "b"], 0);
    let before = rig.player.state();
    rig.at(T + 5_000);
    rig.player.reframe();
    assert_eq!(rig.take(), [PlayerCommand::Pause], "only the old frame's pause: the new one is not there yet");
    let state = rig.player.state();
    assert!(state.shown && state.visible && !state.frame_ready, "the mode stays open");
    assert_eq!(state.session, before.session + 1, "a new stay: the page frames a new player");
    assert_eq!(state.status, PlayerStatus::Loading);
    let np = rig.player.current().expect("the paused clock stays");
    assert!(!np.playing);
    assert_eq!(np.position_now(T + 60_000), 15_000);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().position_ms, 15_000, "the position is saved");
    // The old frame's late ready and reports count no more.
    rig.player.frame_ready(before.session);
    rig.player.report(report("a", ReportedState::Playing, 16_000, T + 6_000));
    assert_eq!(rig.take(), []);
    assert!(!rig.player.current().unwrap().playing);
    rig.player.frame_ready(state.session);
    assert_eq!(rig.take(), [load("a", true, 15_000)]);
}

#[test]
fn reframe_keeps_a_paused_video_paused() {
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Paused, 12_000, T + 1_000));
    rig.at(T + 9_000);
    rig.player.reframe();
    rig.take();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", false, 12_000)]);
}

#[test]
fn reframe_while_the_frame_comes_up_keeps_the_waiting_load() {
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    let session = rig.player.state().session;
    rig.player.reframe();
    assert_eq!(rig.take(), []);
    assert_eq!(rig.player.state().session, session + 1);
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), [], "the frame of the old stay");
    rig.player.frame_ready(session + 1);
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn reframe_with_the_mode_closed_does_nothing() {
    let rig = playing(&["a"], 0);
    rig.player.leave();
    rig.take();
    let (state, saves) = (rig.player.state(), rig.saves());
    rig.player.reframe();
    assert_eq!(rig.take(), []);
    assert_eq!(rig.player.state(), state);
    assert_eq!(rig.saves(), saves);
}

#[test]
fn reframe_while_minimized_never_plays_out_of_sight() {
    let rig = playing(&["a"], 0);
    rig.player.set_window(true, true);
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    rig.player.reframe();
    assert_eq!(rig.take(), [PlayerCommand::Pause]);
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.take(), [load("a", false, 10_000)], "cued, and the window is not shown");
}

/// Every command leaves stamped with the stay it was decided in: the `Pause` of `reframe` goes to the
/// frame that is going, never to the next one, whichever thread delivers it and whenever the page
/// learns of the new stay.
#[test]
fn reframe_stamps_the_old_frames_pause_with_the_old_stay() {
    let rig = playing(&["a"], 0);
    let old = rig.player.state().session;
    rig.player.reframe();
    let new = rig.player.state().session;
    assert_eq!(rig.take_stamped(), [SessionCommand { session: old, command: PlayerCommand::Pause }]);
    rig.player.frame_ready(new);
    assert_eq!(rig.take_stamped(), [SessionCommand { session: new, command: load("a", true, 10_000) }]);
    assert!(rig.player.act(PlaybackAction::Pause, T));
    assert_eq!(rig.take_stamped(), [SessionCommand { session: new, command: PlayerCommand::Pause }]);
}

#[test]
fn a_session_command_is_its_command_with_the_stay() {
    let pause = serde_json::to_value(SessionCommand { session: 3, command: PlayerCommand::Pause }).unwrap();
    assert_eq!(pause, serde_json::json!({ "session": 3, "command": "pause" }));
    let load = serde_json::to_value(SessionCommand { session: 4, command: PlayerCommand::Load { video_id: "a".into(), play: true, start_ms: 5, load_id: 2 } }).unwrap();
    assert_eq!(load, serde_json::json!({ "session": 4, "command": "load", "videoId": "a", "play": true, "startMs": 5, "loadId": 2 }));
}

/// Signing out takes the frame down before the data goes: the page frames nothing and no `ready`
/// counts until `reframe`, which frames again where the video was.
#[test]
fn unframe_holds_the_frame_down_until_reframe() {
    let rig = playing(&["a", "b"], 0);
    let old = rig.player.state().session;
    rig.at(T + 2_000);
    let request = rig.player.unframe();
    assert_eq!(rig.take_stamped(), [SessionCommand { session: old, command: PlayerCommand::Pause }]);
    let state = rig.player.state();
    assert!(state.shown && !state.framed && !state.frame_ready);
    assert_eq!(state.session, old + 1, "the mode is open: a new stay, whose page has no frame");
    assert_eq!(state.unframes, request, "the request the page answers");
    assert_eq!(rig.player.current().unwrap().position_now(T + 60_000), 12_000, "the clock froze");
    rig.player.frame_ready(state.session);
    rig.player.frame_ready(old);
    assert_eq!(rig.take(), [], "no frame counts while unframed");
    assert!(!rig.player.state().frame_ready);
    assert!(rig.player.act(PlaybackAction::Seek(1_000), T));
    assert!(rig.take().is_empty(), "nothing reaches a frame that is not there");
    assert!(rig.player.unframe() > request, "again: a request of its own");
    assert_eq!(rig.player.state().session, old + 1, "nothing more to take down: the same stay");
    rig.player.reframe();
    let framed = rig.player.state();
    assert!(framed.framed && framed.session == old + 2);
    assert_eq!(rig.take(), []);
    rig.player.frame_ready(framed.session);
    assert_eq!(rig.take(), [load("a", true, 12_000)], "playing in sight before: plays from where it was");
}

/// Signing out waits for the page's answer for the request `unframe` gave, or a later one: the mode
/// closed and opened again meanwhile is still unframed, and its page answers the same request.
#[test]
fn unframe_gives_a_request_a_later_answer_may_follow() {
    let rig = playing(&["a"], 0);
    let request = rig.player.unframe();
    rig.player.leave();
    rig.player.show();
    let state = rig.player.state();
    assert!(state.shown && !state.framed);
    assert_eq!(state.unframes, request, "reopened, still the same request");
    assert!(rig.player.unframe() > request);
}

/// Two sign-outs with the mode closed, a `reframe` between and no state published in between: each
/// `unframe` is a request of its own, so the state the page renders for the second differs from the
/// first's in the number it answers, even though the stay and `framed` read the same.
#[test]
fn two_unframes_around_a_reframe_are_two_requests_with_the_mode_closed() {
    let rig = playing(&["a"], 0);
    rig.player.leave();
    let first = rig.player.unframe();
    let before = rig.player.state();
    rig.player.reframe();
    let second = rig.player.unframe();
    let after = rig.player.state();
    assert!(second > first);
    assert_eq!((before.session, before.framed), (after.session, after.framed), "nothing else tells them apart");
    assert_eq!((before.unframes, after.unframes), (first, second));
    let rig = playing(&["a"], 0);
    let first = rig.player.unframe();
    rig.player.reframe();
    let second = rig.player.unframe();
    assert!(second > first, "with the mode open too");
    assert_eq!(rig.player.state().unframes, second);
}

#[test]
fn unframe_with_the_mode_closed_only_holds_the_next_frame() {
    let rig = playing(&["a"], 0);
    rig.player.leave();
    rig.take();
    let session = rig.player.state().session;
    let request = rig.player.unframe();
    assert!(!rig.player.state().framed);
    assert_eq!(rig.player.state().session, session, "closed: nothing to bump, its page renders the closed mode");
    assert_eq!(rig.player.state().unframes, request);
    rig.player.show();
    let opened = rig.player.state().session;
    assert_eq!(rig.take(), [PlayerCommand::Show]);
    rig.player.frame_ready(opened);
    assert_eq!(rig.take(), [], "opened while unframed: no frame yet");
    rig.player.reframe();
    let state = rig.player.state();
    assert!(state.framed && state.session == opened + 1 && opened == session + 1);
    rig.player.frame_ready(state.session);
    assert_eq!(rig.take().len(), 1, "the frame of the new stay gets the item");
}
