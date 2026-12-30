use super::*;
use crate::playback::{Loudness, NowPlayingSource, PlaybackAction};
use crate::youtube::Segment;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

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
    }
}

fn stale(id: &str) -> QueueItem {
    QueueItem { title: None, channel: None, duration_ms: None, thumbnail_url: None, from: ItemSource::Player, ..item(id) }
}

fn queue_of(ids: &[&str]) -> Queue {
    Queue { items: ids.iter().map(|id| item(id)).collect(), ..Queue::default() }
}

/// A report as the engine sends it, of its load's first end when it is an ENDED. Its load is the last one sent
/// ([`Framed::report`]), unless the test names another.
fn report(id: &str, state: ReportedState, position_ms: u64, at_ms: u64) -> PlayerReport {
    PlayerReport {
        video_id: id.into(),
        state,
        position_ms,
        position_at_ms: at_ms,
        duration_ms: Some(200_000),
        error: None,
        rate_permille: None,
        load_id: 0,
        ends: u64::from(state == ReportedState::Ended),
        title: None,
        author: None,
        ad: false,
        clip: None,
        picture: None,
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
        let player = YouTubePlayer::new(
            queue,
            Arc::new(move |command| {
                if let PlayerCommand::Load { load_id, .. } = &command {
                    loaded.store(*load_id, Ordering::SeqCst);
                }
                sent.lock().unwrap().push(command);
            }),
            Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())),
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

/// The mode open, the engine ready, item `index` playing at 10 s reported at `T`; commands drained.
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
    assert_eq!(rig.take(), [], "nothing reaches the engine before it is ready");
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
    assert_eq!(rig.take(), [], "nothing reaches the engine");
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
fn an_error_nobody_knows_stops_instead_of_skipping_every_video() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    assert_eq!(rig.take(), []);
    let state = rig.player.state();
    assert_eq!(state.status, PlayerStatus::Failed { reason: "player-error-153".into() });
    assert_eq!(state.current, Some(0));
    assert_eq!(state.queue[0].unplayable, None, "it never marks the song");
    rig.player.leave();
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-error-153".into() }, "leaving keeps a failure");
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
fn commands_and_ops_use_the_wire_names() {
    let wire = serde_json::to_value(load("a", true, 1_500)).unwrap();
    assert_eq!(wire, serde_json::json!({"command": "load", "videoId": "a", "play": true, "startMs": 1_500, "loadId": 0}));
    assert_eq!(serde_json::to_value(PlayerCommand::Seek { position_ms: 3 }).unwrap(), serde_json::json!({"command": "seek", "positionMs": 3}));
    let op: QueueOp = serde_json::from_value(serde_json::json!({"op": "move", "from": 0, "to": 2})).unwrap();
    assert_eq!(op, QueueOp::Move { from: 0, to: 2 });
    // Adding is no queue op: only `YouTubePlayer::add` takes items, from `SearchResult::into_item`.
    let add = serde_json::json!({"op": "add", "items": [], "next": false});
    assert!(serde_json::from_value::<QueueOp>(add).is_err());
    let status = serde_json::to_value(PlayerStatus::Failed { reason: "player-error-153".into() }).unwrap();
    assert_eq!(status, serde_json::json!({"status": "failed", "reason": "player-error-153"}));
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
    assert_eq!(error_rule(150), ErrorRule::Mark(Unplayable::EmbedBlocked));
    assert_eq!(error_rule(7), ErrorRule::Stop("player-error-7".into()));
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
        YouTubePlayer::new(queue_of(&["a", "b"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())))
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
        YouTubePlayer::new(queue_of(&["a", "b"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())))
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
        YouTubePlayer::new(queue_of(&["a"]), sink, Arc::new(move |queue: &Queue| kept.lock().unwrap().push(queue.clone())))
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
fn a_failure_stays_until_the_next_load_or_a_playing_report() {
    let rig = playing(&["a", "b"], 0);
    rig.player.report(failed("a", 153));
    rig.player.report(report("a", ReportedState::Unstarted, 0, T + 250));
    rig.player.report(report("a", ReportedState::Cued, 0, T + 500));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-error-153".into() });
    let np = rig.player.current().unwrap();
    assert!(!np.playing, "a failed item has no running clock");
    assert_eq!(np.position_now(T + 60_000), 10_000);
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.player.state().status, PlayerStatus::Loading, "a new Load ends the failure");
    rig.player.report(failed("a", 7));
    rig.player.report(report("a", ReportedState::Paused, 0, T + 600));
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: "player-error-7".into() });
    assert_eq!(rig.player.state().queue[0].unplayable, None, "an unknown code never marks the video");
    // The person presses YouTube's own play in the engine, and it plays: PLAYING disproves the failure.
    rig.player.report(report("a", ReportedState::Playing, 0, T + 750));
    assert_eq!(rig.player.state().status, PlayerStatus::Playing);
    rig.player.report(failed("a", 7));
    rig.player.frame_ready(rig.player.state().session);
    rig.player.leave();
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rig.player.state().status, PlayerStatus::Loading, "the engine's Load ends it too");
}

#[test]
fn a_failure_ends_while_minimized_as_in_sight() {
    // A failed video may still start (a late start): it plays minimized, and the failure is over.
    let rig = loading_b();
    let at = T + 1_250;
    rig.at(at);
    rig.player.report(failed("b", 7));
    assert!(matches!(rig.player.state().status, PlayerStatus::Failed { .. }));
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
fn a_seek_while_cued_shows_at_once() {
    let rig = Rig::new(Queue { current: Some(0), ..queue_of(&["a"]) });
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.report(report("a", ReportedState::Cued, 0, T));
    assert!(rig.player.act(PlaybackAction::Seek(34_500), T + 100));
    let np = rig.player.current().unwrap();
    assert_eq!((np.playing, np.position_ms), (false, 34_500));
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
    let player = Arc::new(YouTubePlayer::new(queue_of(&["a"]), sink, persist).with_clock(Arc::new(|| T)));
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
    assert_eq!(rig.take(), [], "nothing reaches the engine");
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

/// A restored queue at 42 s on `b`, the mode closed, the engine not up.
fn restored_at_42s() -> Rig {
    Rig::new(Queue { current: Some(1), position_ms: 42_000, ..queue_of(&["a", "b"]) })
}

#[test]
fn a_zero_read_before_a_resumed_play_keeps_the_position() {
    let rig = restored_at_42s();
    assert!(rig.player.act(PlaybackAction::Play, T), "play before the engine opens the mode");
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
    // A Load that waited for the engine gets its id when it reaches it.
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
    // `a`'s error arrives after `b`'s Load: the engine tags it with `a`'s load. Here it names `b` (the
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
    // The same video twice in a row: only the tag tells the loads apart. A late error comes with the
    // tag of the load it is of.
    let rig = playing(&["x", "x", "y"], 0);
    rig.at(T + 1_000);
    rig.player.report(report("x", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("x", true, 0)]);
    rig.player.report(PlayerReport { load_id: 1, position_at_ms: T + 1_100, ..failed("x", 101) });
    assert_eq!(rig.take(), []);
    assert_eq!(rig.player.state().queue[1].unplayable, None);
}

/// However long a song takes, only the engine says that it does not start (`fail`).
#[test]
fn a_song_that_does_not_start_is_loading_until_the_engine_says_otherwise() {
    let rig = loading_b();
    let at = T + 60_000;
    for (at, state, status) in [(at, ReportedState::Buffering, PlayerStatus::Buffering), (at + 250, ReportedState::Unstarted, PlayerStatus::Loading), (at + 500, ReportedState::Playing, PlayerStatus::Playing)] {
        rig.at(at);
        rig.player.report(report("b", state, 0, at));
        assert_eq!(rig.player.state().status, status);
    }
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
fn play_after_a_failure_loads_the_item_again() {
    // A failure ignores every report until the next Load, so a bare Play would leave the clock dead
    // while the video plays: an explicit play after a failure loads the item again.
    let rig = loading_b();
    let at = T + 1_250;
    rig.at(at);
    rig.player.report(failed("b", 7));
    assert!(matches!(rig.player.state().status, PlayerStatus::Failed { .. }));
    rig.take();
    assert!(rig.player.act(PlaybackAction::Play, at + 500));
    assert_eq!(rig.take(), [load("b", true, 0)]);
    rig.at(at + 900);
    rig.player.report(report("b", ReportedState::Playing, 100, at + 900));
    assert_eq!(rig.player.state().status, PlayerStatus::Playing, "the clock is the player's again");
}

#[test]
fn loading_says_whether_the_load_will_play() {
    let loading = |rig: &Rig| {
        let state = rig.player.state();
        (state.status, state.loading_plays)
    };
    // A play: the `Load` waiting for the engine, then sent once it is up, until the video plays.
    let rig = Rig::new(queue_of(&["a", "b"]));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(loading(&rig), (PlayerStatus::Loading, true), "the engine is coming up");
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

    // A pause pressed while the engine comes up holds: the waiting Load becomes a cue, the transport shows
    // ▶, and the engine cues the item once it is ready instead of playing it.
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

    // A seek while the engine comes up keeps the play.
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
fn what_a_page_took_with_it_is_asked_of_the_next_one_at_once() {
    // Its failure is known before the page is known to be gone, or after.
    for before in [true, false] {
        let rig = playing(&["a"], 0);
        let (radio, pairs) = (rig.player.take_radio_request().unwrap().id, rig.player.take_pairs_request().unwrap().id);
        let fails = || {
            rig.player.radio(radio, Err(()));
            rig.player.pairs(pairs, Err(()));
        };
        if before {
            fails();
        }
        rig.player.asks_anew();
        if !before {
            fails();
        }
        assert_eq!(seed_asked(&rig).as_deref(), Some("a"), "known before: {before}");
        assert_eq!(pairs_asked(&rig).unwrap(), ["a"], "known before: {before}");
    }
    // What was answered stays so.
    let rig = playing(&["a"], 0);
    let request = rig.player.take_radio_request().unwrap().id;
    rig.player.radio(request, Ok(vec![]));
    rig.player.asks_anew();
    assert_eq!(rig.player.take_radio_request(), None);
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

/// Whether the song has a clip is the page's word, of the item that plays alone.
#[test]
fn the_state_says_whether_the_current_song_has_a_clip() {
    let rig = playing(&["a", "b"], 0);
    let clip = || rig.player.state().clip;
    assert_eq!(clip(), None);
    let song = |clip: Option<bool>, at_ms: u64| PlayerReport { clip, ..report("a", ReportedState::Playing, 10_000, at_ms) };
    rig.player.report(song(Some(false), T + 250));
    assert_eq!(clip(), Some(false));
    // A reading before the page knows, as one right after a new load of the same song, takes nothing back; nor does an ad.
    rig.player.report(song(None, T + 500));
    rig.player.report(ad(ReportedState::Playing, 0, T + 750));
    assert_eq!(clip(), Some(false));
    // One of another load, or of another song, says nothing of this one.
    rig.player.report(PlayerReport { load_id: 99, ..song(Some(true), T + 1_000) });
    assert_eq!(clip(), Some(false));
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(clip(), None);
    assert!(!serde_json::to_string(&rig.player.state()).unwrap().contains("clip"));
}

/// And the shape of its picture, by the same rule.
#[test]
fn the_state_has_the_size_of_the_current_clips_picture() {
    let rig = playing(&["a", "b"], 0);
    let picture = || rig.player.state().picture;
    let clip = |picture: Option<[u32; 2]>, at_ms: u64| PlayerReport { picture, ..report("a", ReportedState::Playing, 10_000, at_ms) };
    assert_eq!(picture(), None);
    rig.player.report(clip(Some([640, 480]), T + 250));
    rig.player.report(clip(None, T + 500));
    rig.player.report(ad(ReportedState::Playing, 0, T + 750));
    assert_eq!(picture(), Some([640, 480]));
    rig.player.queue(QueueOp::Play { index: 1 });
    assert_eq!(picture(), None, "another song's");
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

/// An ad says nothing about the song: it neither clears a mark nor ends a run.
#[test]
fn an_ad_is_no_proof_that_the_song_plays() {
    let rig = playing(&["a", "1", "2", "3", "4"], 1);
    rig.player.queue(QueueOp::Move { from: 0, to: 4 });
    rig.player.queue(QueueOp::Play { index: 0 });
    fail_all(&rig, &["1", "2", "3", "4"]);
    rig.player.report(ad(ReportedState::Playing, 0, T));
    fail_all(&rig, &["a"]);
    assert_eq!(rig.player.state().status, PlayerStatus::Failed { reason: UNPLAYABLE_RUN.into() });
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
    rig.player.report(PlayerReport { error: Some(150), ..ad(ReportedState::Playing, 0, T + 1_000) });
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

/// The same with the play still waiting for the engine, however the song was left.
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

/// A play over the next song, chosen with the mode closed: its cue waits for the engine, and plays.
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

/// A load that waited for the engine is one load: its end is its own, however short the song.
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
                for at in [T + 500, T + 750, T + 11_000] {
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

/// YouTube asked for the person's consent before it gave any page: the song chosen meanwhile plays once they answered.
#[test]
fn a_song_whose_engine_never_came_up_goes_on_too_once_what_held_it_is_over() {
    let rig = Rig::new(Queue::default());
    rig.player.add(vec![item("a")], false, true);
    let session = rig.player.state().session;
    rig.player.fail(None, "ytmusic-consent");
    assert_eq!((rig.player.state().status, rig.player.wants().awaits), (failed_for("ytmusic-consent"), None));
    rig.take();
    rig.player.go_on();
    assert_eq!((rig.player.state().status, rig.player.wants().awaits), (PlayerStatus::Loading, Some(session)));
    rig.player.frame_ready(session);
    assert_eq!(rig.take(), [load("a", true, 0)]);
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

/// A list that is still being read plays unless the person moved on meanwhile.
#[test]
fn the_person_moves_on_with_an_order_a_closed_window_or_a_mode_left_and_never_by_the_queue() {
    type Does = fn(&Rig);
    let moves = |does: Does, rig: Rig| {
        let before = rig.player.wants().moved_on;
        does(&rig);
        rig.player.wants().moved_on > before
    };
    // Nothing of the player is alive: closing the window stops nothing, and still says so.
    let idle = || Rig::new(queue_of(&["a", "b"]));
    for (does, name) in [(|rig: &Rig| rig.player.hide()) as Does, |rig| rig.player.set_window(false, false), |rig| rig.player.leave()].into_iter().zip(["hidden", "seen hidden", "left"]) {
        assert!(moves(does, idle()), "{name}, idle");
        assert!(moves(does, playing(&["a", "b"], 0)), "{name}, playing");
    }
    assert!(moves(|rig| drop(rig.player.queue(QueueOp::Play { index: 1 })), playing(&["a", "b"], 0)));
    assert!(moves(|rig| assert!(rig.player.act(PlaybackAction::Play, T)), playing(&["a", "b"], 0)));
    assert!(!moves(|rig| rig.player.set_window(true, true), playing(&["a", "b"], 0)), "minimized");
    assert!(!moves(|rig| assert!(rig.player.act(PlaybackAction::Pause, T)), playing(&["a", "b"], 0)));
    let ends: Does = |rig| {
        rig.player.report(report("a", ReportedState::Ended, 200_000, T));
        assert_eq!(rig.player.state().current, Some(1));
    };
    assert!(!moves(ends, playing(&["a", "b"], 0)), "the song ended, and the queue went on");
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

/// What the engine is told to have ready is what it is asked for next, whatever was done to the queue meanwhile.
#[test]
fn the_next_id_is_the_one_the_next_load_asks_for() {
    type Does = fn(&Rig);
    let queue = || {
        let mut queue = paired(&["a", "b"]);
        queue.items.extend([item("c"), stale("d")]);
        queue
    };
    for (does, next) in [
        ((|_| {}) as Does, Some("b")),
        (|rig| drop(rig.player.set_recording(ResultKind::Video)), Some("b-clip")),
        (|rig| drop(rig.player.queue(QueueOp::Remove { index: 1 })), Some("c")),
        (|rig| drop(rig.player.queue(QueueOp::Move { from: 2, to: 1 })), Some("c")),
        (|rig| drop(rig.player.add(vec![item("n")], true, false)), Some("n")),
        (|rig| drop(rig.player.queue(QueueOp::Play { index: 2 })), Some("d")),
        (|rig| drop(rig.player.queue(QueueOp::Play { index: 3 })), None),
    ] {
        let rig = playing_queue(queue(), 0);
        does(&rig);
        assert_eq!(rig.player.next_id().as_deref(), next);
        rig.take();
        rig.player.act(PlaybackAction::Next, T);
        assert_eq!(rig.take(), next.map(|id| load(id, true, 0)).into_iter().collect::<Vec<_>>());
    }
    assert_eq!(Rig::new(Queue::default()).player.next_id(), None);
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

/// The ad that held the turn back came after the song's end, which is read again when it is over.
#[test]
fn a_song_that_ended_before_the_ad_turns_after_it_too() {
    let rig = playing_paired(&["a"]);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 250));
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 500));
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(ad(ReportedState::Playing, 1_250, T + 750));
    assert_eq!(rig.take(), []);
    rig.player.report(report("a", ReportedState::Ended, 200_000, T + 1_000));
    assert_eq!(rig.take(), [load("a-clip", false, 0)]);
}

/// The engine fails amid the ad: nothing else will say that it is over.
#[test]
fn a_failure_amid_an_ad_leaves_the_song_in_the_recording_chosen() {
    let rig = playing_paired(&["a"]);
    rig.player.report(ad(ReportedState::Playing, 1_000, T + 250));
    rig.player.set_recording(ResultKind::Video);
    rig.player.fail(Some(rig.last_id()), "ytmusic-offline");
    let state = rig.player.state();
    assert_eq!(state.queue[state.current.unwrap()].video_id, "a-clip");
    assert!(matches!(state.status, PlayerStatus::Failed { .. }) && !state.ad);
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

// The search for the other recording of a song YouTube Music said it has none of.

/// `ids` play, the first one at 10 s, and YouTube Music gave none of them another recording.
fn playing_lone(ids: &[&str]) -> Rig {
    let rig = playing(ids, 0);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Ok(ids.iter().map(|id| item(id)).collect()));
    rig
}

fn searched(rig: &Rig) -> Option<String> {
    rig.player.take_pair_search().map(|search| search.video_id)
}

#[test]
fn a_song_is_searched_for_only_once_youtube_music_said_it_has_no_other_recording() {
    let rig = playing(&["a", "b", "c"], 0);
    assert_eq!(rig.player.take_pair_search(), None, "not asked yet");
    let request = rig.player.take_pairs_request().unwrap();
    assert_eq!(rig.player.take_pair_search(), None, "on its way");
    // `a` has one, `b` is described with none, and nothing is said of `c`.
    let named = QueueItem { title: Some("Its name".into()), channel: Some("Its artist".into()), ..item("b") };
    rig.player.pairs(request.id, Ok(vec![with_clip("a"), named]));
    let search = rig.player.take_pair_search().unwrap();
    assert_eq!((search.video_id.as_str(), search.title.as_str(), search.artist.as_str()), ("b", "Its name", "Its artist"), "by the names YouTube Music gave");
    assert_eq!(rig.player.take_pair_search(), None, "one at a time");
    rig.player.pair_found(search.id, Ok(with_clip("b").pair));
    let state = rig.player.state();
    assert_eq!([0, 1, 2].map(|at| state.queue[at].pair.clone()), [with_clip("a").pair, with_clip("b").pair, None]);
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().items, state.queue);
    assert_eq!(rig.player.take_pair_search(), None);
    // Pairs that did not come say nothing of any.
    let rig = playing(&["a"], 0);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Err(()));
    assert_eq!(rig.player.take_pair_search(), None);
}

#[test]
fn only_the_song_that_plays_and_the_next_ones_are_searched_for_and_each_once() {
    let ids: Vec<String> = (0..PAIR_SEARCH_AHEAD + 4).map(|n| format!("s{n}")).collect();
    let rig = playing_lone(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let all = |rig: &Rig| {
        std::iter::from_fn(|| {
            let search = rig.player.take_pair_search()?;
            rig.player.pair_found(search.id, Ok(None));
            Some(search.video_id)
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(all(&rig), ids[..=PAIR_SEARCH_AHEAD]);
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.player.take_pair_search(), None, "not while the song is on its way");
    rig.player.report(report("s1", ReportedState::Playing, 250, T + 250));
    assert_eq!(all(&rig), ids[PAIR_SEARCH_AHEAD + 1..PAIR_SEARCH_AHEAD + 2]);
    assert_eq!(pairs_asked(&rig), None, "nor is YouTube Music asked again");
}

#[test]
fn a_search_that_failed_is_made_again_later_and_a_late_answer_is_dropped() {
    let rig = playing_lone(&["a"]);
    let first = rig.player.take_pair_search().unwrap();
    rig.player.pair_found(first.id, Err(()));
    rig.at(T + RADIO_RETRY_MS - 1);
    assert_eq!(searched(&rig), None);
    rig.at(T + RADIO_RETRY_MS);
    let second = rig.player.take_pair_search().unwrap();
    assert_eq!(second.video_id, "a", "no answer is not that there is none");
    rig.player.pair_found(first.id, Ok(with_clip("a").pair));
    assert_eq!(rig.player.state().queue[0].pair, None);
    rig.player.pair_found(second.id, Ok(with_clip("a").pair));
    assert_eq!(rig.player.state().queue[0], with_clip("a"));
}

#[test]
fn a_song_whose_search_never_answers_does_not_hold_the_others() {
    let rig = playing_lone(&["a", "b"]);
    let mut asked = Vec::new();
    for tries in 1..=4 {
        let search = rig.player.take_pair_search().unwrap();
        rig.player.pair_found(search.id, if search.video_id == "a" { Err(()) } else { Ok(None) });
        asked.push(search.video_id);
        rig.at(T + tries * RADIO_RETRY_MS);
    }
    assert_eq!(asked, ["a", "b", "a", "a"]);
}

#[test]
fn a_clip_the_search_found_never_changes_what_plays_and_a_press_does() {
    let rig = playing_lone(&["a", "b"]);
    rig.player.set_recording(ResultKind::Video);
    for _ in 0..2 {
        let search = rig.player.take_pair_search().unwrap();
        rig.player.pair_found(search.id, Ok(with_clip(&search.video_id).pair));
    }
    rig.player.report(report("a", ReportedState::Playing, 10_250, T + 250));
    rig.player.set_recording(ResultKind::Video);
    rig.player.reload(rig.last_id());
    assert!(matches!(&rig.take()[..], [PlayerCommand::Load { video_id, .. }] if video_id == "a"), "loaded again, as it was");
    rig.player.press_recording(ResultKind::Video);
    assert!(matches!(&rig.take()[..], [PlayerCommand::Load { video_id, .. }] if video_id == "a-clip"));
    rig.player.act(PlaybackAction::Next, T);
    assert_eq!(rig.take(), [load("b-clip", true, 0)]);
}

/// The song comes back to the queue, or its clip came with the radio.
#[test]
fn a_clip_the_search_found_is_known_from_then_on() {
    let mut queue = queue_of(&["a", "a-clip", "b"]);
    queue.automatic = 2;
    let rig = playing_queue(queue, 0);
    let request = rig.player.take_pairs_request().unwrap();
    rig.player.pairs(request.id, Ok(["a", "a-clip", "b"].map(item).to_vec()));
    let search = rig.player.take_pair_search().unwrap();
    rig.player.pair_found(search.id, Ok(with_clip("a").pair));
    assert_eq!(drawn(&rig.player.state()), "[a] | b", "it plays once");
    let search = rig.player.take_pair_search().unwrap();
    rig.player.pair_found(search.id, Ok(None));
    rig.player.add(vec![item("a")], true, false);
    assert_eq!(rig.player.take_pair_search(), None);
    assert_eq!(rig.player.state().queue.iter().filter(|item| item.pair == with_clip("a").pair).count(), 2);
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
    // Before it, its start; after it, as far from its end.
    assert_eq!([at(1), at(4_999), at(105_000), at(150_000)], [17_000, 17_000, 117_000, 162_000]);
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
    // Where only one of them has something, the other is at the start of what comes next, and never past its end.
    assert_eq!([20_000, 110_000, 180_000, 225_000].map(|at| to(&clip, at)), [0, 60_421, 124_500, 160_000]);
    assert_eq!([60_420, 123_500, 158_000].map(|at| to(&song, at)), [111_493, 187_975, 221_475]);

    // The lyrics follow, with a line every half second, also where only one has it: in order, and never behind after a turn.
    let reached = |times: &[u64], at| times.iter().rposition(|time| *time <= at);
    for (from, other, end) in [(&song, &clip, 160_000), (&clip, &song, 223_000)] {
        let own: Vec<u64> = (0..end).step_by(500).collect();
        let there: Vec<u64> = own.iter().map(|time| other.pair.as_ref().unwrap().line_in_own(*time).unwrap()).collect();
        assert!(there.is_sorted());
        for at in (100..end).step_by(100) {
            assert!(reached(&there, to(from, at)) >= reached(&own, at), "a turn at {at}");
        }
    }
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
    // A scene only the clip has: the song goes on from the end of it.
    rig.player.set_recording(ResultKind::Video);
    rig.player.report(report("a-clip", ReportedState::Playing, 80_000, T));
    rig.take();
    rig.player.set_recording(ResultKind::Song);
    assert_eq!(rig.take(), [load("a", true, 60_000)]);
}

#[test]
fn the_song_that_plays_chosen_again_starts_again() {
    let rig = playing(&["a"], 0);
    rig.player.report(report("a", ReportedState::Playing, 60_000, T + 250));
    rig.player.queue(QueueOp::Play { index: 0 });
    assert_eq!(rig.take(), [load("a", true, 0)]);
}

#[test]
fn the_volume_goes_to_the_engine_and_the_queue_file_keeps_the_last_one_heard() {
    let rig = Rig::new(Queue { volume: 60, ..queue_of(&["a"]) });
    assert_eq!((rig.player.volume(), rig.player.wants().volume), (Some(Loudness::At(60)), Some(60)));
    rig.at(T + 1_000);
    assert!(rig.player.set_volume(35));
    assert_eq!(rig.take(), [PlayerCommand::Volume { percent: 35 }], "with no page too: whoever has one decides");
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().volume, 35);
    assert!(rig.player.set_volume(0));
    assert_eq!((rig.player.volume(), rig.player.wants().volume), (Some(Loudness::At(0)), Some(0)));
    rig.player.quit();
    let saved = rig.saved.lock().unwrap().last().unwrap().clone();
    assert_eq!(YouTubePlayer::new(saved, Arc::new(|_| {}), Arc::new(|_: &Queue| {})).volume(), Some(Loudness::At(35)), "it never opens silent");
}

#[test]
fn a_drag_of_the_volume_is_not_a_save_for_each_step() {
    let rig = Rig::new(queue_of(&["a"]));
    let saves = rig.saves();
    for step in 0..50 {
        rig.at(T + 1_000 + u64::from(step) * 10);
        rig.player.set_volume(90 - step);
    }
    assert_eq!(rig.saves(), saves + 1);
    rig.player.quit();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().volume, 41);
}

#[test]
fn a_volume_changed_in_the_page_is_the_players_and_is_no_order() {
    let rig = Rig::new(queue_of(&["a"]));
    let before = rig.player.wants();
    rig.player.sounds_at(20);
    assert_eq!(rig.player.wants(), Wants { volume: Some(20), ..before });
    assert_eq!(rig.take(), []);
    rig.player.set_volume(200);
    assert_eq!(rig.player.volume(), Some(Loudness::At(100)));
    rig.player.sounds_at(0);
    assert_eq!(rig.player.volume(), Some(Loudness::At(0)));
}

#[test]
fn a_queue_file_with_no_volume_or_a_strange_one_is_at_full_and_clearing_keeps_it() {
    let read = |volume: serde_json::Value| Queue::from_json(serde_json::json!({ "items": [], "volume": volume }).to_string().as_bytes()).unwrap().0.volume;
    assert_eq!([read(0.into()), read(101.into()), read((-3).into()), read("loud".into()), read(7.into())], [100, 100, 100, 100, 7]);
    assert_eq!(Queue::from_json(b"{}").unwrap().0.volume, 100);
    let mut queue = Queue { volume: 7, ..queue_of(&["a"]) };
    queue.apply(&QueueOp::Clear);
    assert_eq!(queue.volume, 7);
}

// What the account thinks of the song.

/// Asks for the rating of the song that plays, and gives it.
fn rated(rig: &Rig, rating: Rating) {
    let request = rig.player.take_rating_request().expect("the rating is asked for");
    rig.player.rating(request.id, Ok(Some(rating)));
}

fn rating_asked(rig: &Rig) -> Option<String> {
    rig.player.take_rating_request().map(|request| request.video_id)
}

fn shown(rig: &Rig) -> Option<Rating> {
    rig.player.state().rating
}

#[test]
fn the_rating_is_asked_for_once_as_a_song_comes_to_play() {
    let rig = Rig::new(queue_of(&["a", "b"]));
    assert_eq!(rating_asked(&rig), None, "closed");
    rig.player.show();
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.frame_ready(rig.player.state().session);
    assert_eq!(rating_asked(&rig), None, "the engine does not have the song yet");
    rig.player.report(report("a", ReportedState::Playing, 0, T));
    let request = rig.player.take_rating_request().unwrap();
    assert_eq!((request.video_id.as_str(), rating_asked(&rig), shown(&rig)), ("a", None, None));
    rig.player.rating(request.id, Ok(Some(Rating::Liked)));
    assert_eq!((rating_asked(&rig), shown(&rig)), (None, Some(Rating::Liked)));
    assert_eq!(serde_json::to_value(rig.player.state()).unwrap()["rating"], "liked");
    // The next one has its own, and back at the first it is shown at once, and asked for again: it may have changed elsewhere.
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.report(report("b", ReportedState::Playing, 0, T));
    assert_eq!(shown(&rig), None);
    rated(&rig, Rating::None);
    assert_eq!(shown(&rig), Some(Rating::None));
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("a", ReportedState::Playing, 0, T));
    assert_eq!(shown(&rig), Some(Rating::Liked));
    rated(&rig, Rating::Disliked);
    assert_eq!(shown(&rig), Some(Rating::Disliked));
    // With the mode closed nothing says whose it is.
    rig.player.leave();
    assert_eq!((shown(&rig), rating_asked(&rig)), (None, None));
}

#[test]
fn a_rating_that_did_not_come_is_asked_for_later_and_one_of_a_song_gone_by_is_dropped() {
    let rig = playing(&["a", "b"], 0);
    let first = rig.player.take_rating_request().unwrap();
    rig.player.rating(first.id, Err(()));
    rig.at(T + RADIO_RETRY_MS - 1);
    assert_eq!(rating_asked(&rig), None);
    rig.at(T + RADIO_RETRY_MS);
    let second = rig.player.take_rating_request().unwrap();
    assert_eq!([first.id, second.id].map(|id| rig.player.waits_for_rating(id)), [false, true]);
    rig.player.rating(first.id, Ok(Some(Rating::Liked)));
    assert_eq!(shown(&rig), None, "a late answer");
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.report(report("b", ReportedState::Playing, 0, T));
    let of_b = rig.player.take_rating_request().unwrap();
    assert_eq!((of_b.video_id.as_str(), rig.player.waits_for_rating(second.id)), ("b", false));
    rig.player.rating(second.id, Ok(Some(Rating::Liked)));
    assert_eq!(shown(&rig), None);
    // One that YouTube Music takes no rating of has none, and is not asked for again.
    rig.player.rating(of_b.id, Ok(None));
    rig.at(T + 2 * RADIO_RETRY_MS);
    assert_eq!((shown(&rig), rating_asked(&rig)), (None, None));
    assert_eq!(rig.player.press_rating("b", RatingButton::Like), None);
}

#[test]
fn each_press_changes_the_rating_at_once_and_the_same_one_again_takes_it_back() {
    use {Rating::*, RatingButton::*};
    let rig = playing(&["a"], 0);
    assert_eq!(rig.player.press_rating("a", Like), Option::None, "not known yet");
    for (was, button, is) in [(None, Like, Liked), (Liked, Like, None), (None, Dislike, Disliked), (Disliked, Dislike, None), (Liked, Dislike, Disliked), (Disliked, Like, Liked)] {
        let rig = playing(&["a"], 0);
        rated(&rig, was);
        let change = rig.player.press_rating("a", button).unwrap();
        assert_eq!((change.video_id.as_str(), change.rating, shown(&rig)), ("a", is, Some(is)), "{was:?}, {button:?}");
        assert!(!rig.player.rating_changed(&change, true));
        assert_eq!((shown(&rig), rating_asked(&rig)), (Some(is), Option::None));
    }
}

/// Paused or playing, `a` was just disliked, with `b` after it: `(rig, change)`, the fade's order taken.
fn leaving(state: ReportedState) -> (Rig, RatingChange) {
    let rig = Rig::new(Queue { volume: 62, ..queue_of(&["a", "b"]) });
    rig.player.show();
    rig.player.frame_ready(rig.player.state().session);
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("a", ReportedState::Playing, 10_000, T));
    if state == ReportedState::Paused {
        rig.player.act(PlaybackAction::Pause, T);
        rig.player.report(report("a", ReportedState::Paused, 10_000, T + 100));
    }
    rated(&rig, Rating::None);
    rig.take();
    let change = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    assert_eq!(rig.take(), [PlayerCommand::Fade { ms: LEAVES_AFTER_MS }]);
    assert_eq!((rig.player.state().leaving_to, rig.player.leaves(&change)), (Some(1), true));
    (rig, change)
}

/// No fade is ever the volume: neither the one shown, nor the one the page is told, nor the one kept.
fn as_loud_as_before(rig: &Rig) {
    assert_eq!((rig.player.volume(), rig.player.wants().volume), (Some(Loudness::At(62)), Some(62)));
    rig.player.quit();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().volume, 62);
}

#[test]
fn a_song_disliked_fades_out_and_the_next_one_comes_in_its_place() {
    let (rig, change) = leaving(ReportedState::Playing);
    let moved_on = rig.player.wants().moved_on;
    assert!(!rig.player.rating_changed(&change, true));
    assert_eq!((rig.take(), rig.player.state().leaving_to), (vec![], Some(1)), "the change made, it still has its time");
    rig.player.leave_song(&change);
    assert_eq!(rig.take(), [load("b", true, 0)], "a load is always heard in full");
    let state = rig.player.state();
    assert_eq!((state.current, state.leaving_to, rig.player.wants().moved_on), (Some(1), None, moved_on));
    rig.player.leave_song(&change);
    assert_eq!(rig.take(), [], "once");
    as_loud_as_before(&rig);
}

#[test]
fn a_paused_song_disliked_gives_its_place_and_the_next_one_waits_paused() {
    let (rig, change) = leaving(ReportedState::Paused);
    rig.player.leave_song(&change);
    assert_eq!(rig.take(), [load("b", false, 0)]);
    assert!(!rig.player.wants().plays);
    // Paused as it was leaving: it leaves all the same.
    let (rig, change) = leaving(ReportedState::Playing);
    rig.player.act(PlaybackAction::Pause, T);
    assert_eq!((rig.take(), rig.player.leaves(&change)), (vec![PlayerCommand::Pause], true));
    rig.player.leave_song(&change);
    assert_eq!(rig.take(), [load("b", false, 0)]);
    as_loud_as_before(&rig);
}

#[test]
fn a_song_that_is_leaving_is_kept_by_whatever_takes_the_dislike_back() {
    type Keeps = fn(&Rig, &RatingChange);
    let keeps: [(&str, Keeps, Rating); 5] = [
        ("dislike again", |rig, _| { rig.player.press_rating("a", RatingButton::Dislike); }, Rating::None),
        ("like", |rig, _| { rig.player.press_rating("a", RatingButton::Like); }, Rating::Liked),
        ("refused", |rig, change| assert!(rig.player.rating_changed(change, false)), Rating::None),
        ("an ad", |rig, _| rig.player.report(PlayerReport { ad: true, ..report("a", ReportedState::Playing, 0, T + 500) }), Rating::Disliked),
        ("nothing after it", |rig, _| { rig.player.queue(QueueOp::Remove { index: 1 }); }, Rating::Disliked),
    ];
    for (how, keep, is) in keeps {
        let (rig, change) = leaving(ReportedState::Playing);
        keep(&rig, &change);
        assert_eq!((rig.take(), shown(&rig)), (vec![PlayerCommand::Fade { ms: 0 }], Some(is)), "{how}");
        assert_eq!((rig.player.leaves(&change), rig.player.state().leaving_to), (false, None), "{how}");
        rig.player.leave_song(&change);
        assert_eq!((rig.take(), rig.player.state().current), (vec![], Some(0)), "{how}");
        as_loud_as_before(&rig);
    }
}

#[test]
fn a_song_kept_and_disliked_again_has_all_its_time_again() {
    let (rig, first) = leaving(ReportedState::Playing);
    rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    let last = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    assert_eq!(rig.take(), [PlayerCommand::Fade { ms: 0 }, PlayerCommand::Fade { ms: LEAVES_AFTER_MS }]);
    rig.player.leave_song(&first);
    assert_eq!(rig.take(), []);
    rig.player.leave_song(&last);
    assert_eq!(rig.take(), [load("b", true, 0)]);
}

#[test]
fn a_song_that_goes_by_itself_or_by_the_person_as_it_leaves_goes_once() {
    type Goes = fn(&Rig);
    let goes: [(&str, Goes, &[&str], usize); 4] = [
        ("its end", |rig| rig.player.report(report("a", ReportedState::Ended, 200_000, T + 500)), &["b"], 1),
        ("next", |rig| { rig.player.act(PlaybackAction::Next, T); }, &["b"], 1),
        ("itself again", |rig| { rig.player.queue(QueueOp::Play { index: 0 }); }, &["a"], 0),
        ("another added", |rig| { rig.player.add(vec![item("c")], true, true); }, &["c"], 1),
    ];
    for (how, go, loaded, current) in goes {
        let (rig, change) = leaving(ReportedState::Playing);
        go(&rig);
        assert_eq!(rig.take(), loaded.iter().map(|id| load(id, true, 0)).collect::<Vec<_>>(), "{how}");
        rig.player.leave_song(&change);
        assert_eq!((rig.take(), rig.player.state().current, rig.player.state().leaving_to), (vec![], Some(current), None), "{how}");
        as_loud_as_before(&rig);
    }
}

#[test]
fn a_song_that_leaves_as_the_player_closes_or_fails_does_not_go_on_leaving() {
    type Closes = fn(&Rig);
    let closes: [(&str, Closes); 4] = [
        ("hidden", |rig| rig.player.hide()),
        ("left", |rig| rig.player.leave()),
        ("failed", |rig| rig.player.fail(Some(rig.last_id()), "ytmusic-crashed")),
        ("the session over", |rig| rig.player.forget_ratings()),
    ];
    for (how, close) in closes {
        let (rig, change) = leaving(ReportedState::Playing);
        close(&rig);
        assert_eq!(rig.take().last(), Some(&PlayerCommand::Fade { ms: 0 }), "{how}");
        rig.player.leave_song(&change);
        assert_eq!((rig.take(), rig.player.state().current), (vec![], Some(0)), "{how}");
        as_loud_as_before(&rig);
    }
}

#[test]
fn a_volume_changed_as_the_song_leaves_is_the_persons_and_the_song_still_leaves() {
    let (rig, change) = leaving(ReportedState::Playing);
    rig.at(T + 1_500);
    rig.player.set_volume(30);
    assert_eq!((rig.take(), rig.player.leaves(&change)), (vec![PlayerCommand::Volume { percent: 30 }], true));
    rig.player.leave_song(&change);
    assert_eq!(rig.player.volume(), Some(Loudness::At(30)));
    rig.player.quit();
    assert_eq!(rig.saved.lock().unwrap().last().unwrap().volume, 30);
}

#[test]
fn a_dislike_with_nothing_to_go_to_or_of_what_does_not_play_is_only_a_dislike() {
    // The last one.
    let rig = playing(&["a", "b"], 1);
    rated(&rig, Rating::None);
    let before = rig.player.state();
    let change = rig.player.press_rating("b", RatingButton::Dislike).unwrap();
    assert!(!rig.player.leaves(&change));
    rig.player.leave_song(&change);
    assert_eq!((rig.take(), rig.player.state()), (vec![], PlayerState { rating: Some(Rating::Disliked), ..before }));
    // One gone by.
    let rig = playing(&["a", "b", "c"], 0);
    rated(&rig, Rating::None);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.take();
    let change = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    assert_eq!((rig.player.leaves(&change), rig.take()), (false, vec![]));
    // An ad over it.
    let rig = playing(&["a", "b"], 0);
    rated(&rig, Rating::None);
    rig.player.report(PlayerReport { ad: true, ..report("a", ReportedState::Playing, 0, T + 500) });
    let change = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    assert_eq!((rig.player.leaves(&change), rig.take()), (false, vec![]));
}

/// From song to song like and dislike stay where they are, and a press before the rating is known is taken.
#[test]
fn with_an_account_every_song_can_be_rated_but_what_youtube_music_takes_no_rating_of() {
    let rates = |rig: &Rig| rig.player.state().rates;
    let rig = playing(&["a", "b"], 0);
    assert!(!rates(&rig), "nobody said there is an account");
    rig.player.signed_in();
    assert_eq!((rates(&rig), shown(&rig)), (true, None));
    assert_eq!(serde_json::to_value(rig.player.state()).unwrap()["rates"], true);
    rig.player.queue(QueueOp::Play { index: 1 });
    assert!(rates(&rig), "before the page has it");
    assert_eq!(rig.player.press_rating("a", RatingButton::Like), None, "one that does not play, and nobody said");
    let change = rig.player.press_rating("b", RatingButton::Like).unwrap();
    assert_eq!((change.rating, shown(&rig)), (Rating::Liked, Some(Rating::Liked)));
    rig.player.report(report("b", ReportedState::Playing, 0, T));
    assert_eq!(rating_asked(&rig), None, "the change says what it is");
    // Taken by none.
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("a", ReportedState::Playing, 0, T));
    let request = rig.player.take_rating_request().unwrap();
    rig.player.rating(request.id, Ok(None));
    assert_eq!((rates(&rig), rig.player.press_rating("a", RatingButton::Like)), (false, None));
    // YouTube Music says the session is over, and the page still thinks there is one.
    rig.player.queue(QueueOp::Play { index: 1 });
    assert!(rates(&rig));
    rig.player.forget_ratings();
    rig.player.signed_in();
    assert!(!rates(&rig));
    // Another page, with an account.
    rig.player.asks_anew();
    assert!(!rates(&rig));
    rig.player.signed_in();
    assert!(rates(&rig));
    rig.player.leave();
    assert!(!rates(&rig));
}

#[test]
fn a_change_that_failed_is_told_and_the_rating_is_the_one_there_was_and_asked_for_again() {
    let rig = playing(&["a"], 0);
    rated(&rig, Rating::Liked);
    let change = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
    assert_eq!(rating_asked(&rig), None, "the change says what it is");
    assert!(rig.player.rating_changed(&change, false));
    assert_eq!(shown(&rig), Some(Rating::Liked));
    // It may have been made all the same.
    rated(&rig, Rating::Disliked);
    assert_eq!(shown(&rig), Some(Rating::Disliked));
}

#[test]
fn of_two_presses_the_last_one_counts() {
    let twice = |first_made: bool, last_made: bool| {
        let rig = playing(&["a"], 0);
        rated(&rig, Rating::None);
        let first = rig.player.press_rating("a", RatingButton::Like).unwrap();
        let last = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
        assert_eq!([&first, &last].map(|change| rig.player.wants_rating(change)), [false, true]);
        assert!(!rig.player.rating_changed(&first, first_made), "nobody asks for it any more");
        assert_eq!(shown(&rig), Some(Rating::Disliked));
        assert_eq!(rig.player.rating_changed(&last, last_made), !last_made);
        shown(&rig).unwrap()
    };
    assert_eq!(twice(true, true), Rating::Disliked);
    assert_eq!(twice(false, true), Rating::Disliked);
    assert_eq!(twice(true, false), Rating::Liked, "what YouTube Music said last");
    assert_eq!(twice(false, false), Rating::None);
}

#[test]
fn a_song_that_changes_as_its_rating_does_keeps_its_own() {
    for made in [true, false] {
        let rig = playing(&["a", "b"], 0);
        rated(&rig, Rating::None);
        let change = rig.player.press_rating("a", RatingButton::Like).unwrap();
        rig.player.queue(QueueOp::Play { index: 1 });
        rig.player.report(report("b", ReportedState::Playing, 0, T));
        rated(&rig, Rating::Disliked);
        assert_eq!(rig.player.rating_changed(&change, made), !made, "told, whatever plays by then");
        assert_eq!(shown(&rig), Some(Rating::Disliked));
        // Pressed as the next song came: it is still of the one the person saw.
        let late = rig.player.press_rating("a", RatingButton::Dislike).unwrap();
        assert_eq!((late.video_id.as_str(), late.rating, shown(&rig)), ("a", Rating::Disliked, Some(Rating::Disliked)));
        rig.player.rating_changed(&late, false);
        rig.player.queue(QueueOp::Play { index: 0 });
        assert_eq!(shown(&rig), Some(if made { Rating::Liked } else { Rating::None }));
    }
}

#[test]
fn an_answer_from_before_the_press_changes_nothing() {
    let rig = playing(&["a", "b"], 0);
    rated(&rig, Rating::None);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.report(report("b", ReportedState::Playing, 0, T));
    rated(&rig, Rating::None);
    rig.player.queue(QueueOp::Play { index: 0 });
    rig.player.report(report("a", ReportedState::Playing, 0, T));
    let read = rig.player.take_rating_request().unwrap();
    let change = rig.player.press_rating("a", RatingButton::Like).unwrap();
    assert!(!rig.player.waits_for_rating(read.id));
    rig.player.rating(read.id, Ok(Some(Rating::None)));
    assert_eq!(shown(&rig), Some(Rating::Liked));
    rig.player.rating_changed(&change, true);
    assert_eq!((shown(&rig), rating_asked(&rig)), (Some(Rating::Liked), None));
}

/// A song and its clip are two videos to YouTube Music, each with its own.
#[test]
fn a_song_and_its_clip_have_each_their_own_rating() {
    let rig = playing_paired(&["a"]);
    rated(&rig, Rating::Liked);
    rig.player.press_recording(ResultKind::Video);
    rig.player.report(report("a-clip", ReportedState::Playing, 10_000, T));
    assert_eq!(shown(&rig), None);
    rated(&rig, Rating::None);
    let change = rig.player.press_rating("a-clip", RatingButton::Dislike).unwrap();
    rig.player.rating_changed(&change, true);
    rig.player.press_recording(ResultKind::Song);
    assert_eq!(shown(&rig), Some(Rating::Liked));
}

/// Paused, the page may sleep and not wake up: another one makes the change, and is asked for the rating as it comes.
#[test]
fn a_change_made_by_a_page_opened_for_it_is_read_again_and_not_from_before_it() {
    let rig = playing(&["a"], 0);
    rated(&rig, Rating::None);
    let change = rig.player.press_rating("a", RatingButton::Like).unwrap();
    rig.player.asks_anew();
    let before = rig.player.take_rating_request().unwrap();
    assert!(!rig.player.rating_changed(&change, true));
    rig.player.rating(before.id, Ok(Some(Rating::None)));
    assert_eq!(shown(&rig), None, "an answer from before the change");
    rated(&rig, Rating::Liked);
    assert_eq!(shown(&rig), Some(Rating::Liked));
}

#[test]
fn with_the_session_over_no_song_has_a_rating_and_it_is_asked_for_no_sooner_than_after_any_failure() {
    let rig = playing(&["a", "b"], 0);
    rated(&rig, Rating::Liked);
    rig.player.queue(QueueOp::Play { index: 1 });
    rig.player.report(report("b", ReportedState::Playing, 0, T));
    let request = rig.player.take_rating_request().unwrap();
    rig.player.forget_ratings();
    rig.player.rating(request.id, Err(()));
    assert_eq!((shown(&rig), rating_asked(&rig)), (None, None));
    assert_eq!(rig.player.press_rating("a", RatingButton::Like), None, "nor the ones known before");
    rig.at(T + RADIO_RETRY_MS - 1);
    assert_eq!(rating_asked(&rig), None);
    rig.at(T + RADIO_RETRY_MS);
    assert_eq!(rating_asked(&rig).as_deref(), Some("b"));
}

#[test]
fn another_page_knows_no_rating_and_what_was_on_its_way_failed() {
    let rig = playing(&["a"], 0);
    rated(&rig, Rating::Liked);
    let change = rig.player.press_rating("a", RatingButton::Like).unwrap();
    rig.player.asks_anew();
    assert_eq!((shown(&rig), rig.player.wants_rating(&change)), (None, false));
    assert!(rig.player.rating_changed(&change, false));
    assert_eq!(shown(&rig), None);
    rated(&rig, Rating::Liked);
    assert_eq!(shown(&rig), Some(Rating::Liked));
}
