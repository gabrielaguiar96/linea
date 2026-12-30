//! The window is told what changed, and nothing when nothing did (`Told`).
use super::*;
use crate::player::{ItemSource, PlayerState, PlayerStatus, Queue, QueueItem, YouTubePlayer};

const TICK_MS: u64 = 250;

fn queue_of(songs: usize) -> Vec<QueueItem> {
    let item = |i: usize| QueueItem {
        video_id: format!("video{i:06}"),
        title: Some(format!("A song of the queue, number {i}")),
        channel: Some("Olivia Rodrigo".into()),
        duration_ms: Some(214_000),
        thumbnail_url: Some(format!("https://lh3.googleusercontent.com/{i:0>90}=w120-h120")),
        unplayable: None,
        from: ItemSource::Innertube,
        pair: None,
    };
    (0..songs).map(item).collect()
}

fn player_with(songs: usize) -> PlayerState {
    let queue = Queue { items: queue_of(songs), ..Queue::default() };
    YouTubePlayer::new(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {})).state()
}

/// The song with its lyrics, and `songs` in Linea's queue.
fn state_of(now_playing: Option<NowPlaying>, songs: usize) -> AppState {
    let times: Vec<u64> = (0..60).map(|i| i * 3_000).collect();
    let mut lyrics = LyricsState::idle();
    (lyrics.status, lyrics.document) = (LyricsStatus::Found, Some(synced_doc(&times)));
    AppState { position_ms: None, now_playing, volume: Some(Loudness::At(60)), lyrics, active_line: None, artwork: ArtworkState::idle(), player: Some(player_with(songs)), browser: None }
}

fn bytes(news: &StateNews) -> usize {
    serde_json::to_string(news).unwrap().len()
}

/// A player whose every reading is a new one, a few ms off, as the system's are: `position` is what really sounds.
struct Song {
    wall: u64,
    position: f64,
    playing: bool,
    rate: u32,
    readings: u64,
}

impl Song {
    fn new() -> Self {
        Self { wall: 1_000_000, position: 0.0, playing: true, rate: 1_000, readings: 0 }
    }
    fn goes(&mut self, ms: u64) {
        self.wall += ms;
        if self.playing {
            self.position += ms as f64 * f64::from(self.rate) / 1_000.0;
        }
    }
    fn read(&mut self) -> NowPlaying {
        self.readings += 1;
        let off = if self.playing { [0, 9, 4, 12, 2][self.readings as usize % 5] } else { 0 };
        NowPlaying { rate_permille: (self.rate != 1_000).then_some(self.rate), ..now_playing("the cure", self.position as u64 + off, self.wall, self.playing) }
    }
}

#[test]
fn nothing_is_told_while_nothing_changes() {
    let quiet = |state: &mut dyn FnMut() -> AppState| {
        let mut told = Told::default();
        told.news(state()).expect("the first one is all of it");
        (0..240).filter(|_| told.news(state()).is_some()).count()
    };
    assert_eq!(quiet(&mut || state_of(None, 0)), 0, "a minute at Home");
    assert_eq!(quiet(&mut || state_of(None, 300)), 0, "with a queue");
    let mut paused = Song { playing: false, position: 30_000.0, ..Song::new() };
    assert_eq!(quiet(&mut || { paused.goes(TICK_MS); state_of(Some(paused.read()), 300) }), 0, "paused, read again and again");
    let mut playing = Song::new();
    let mut lit = 0;
    let told = quiet(&mut || {
        playing.goes(TICK_MS);
        lit += 1;
        AppState { position_ms: Some(playing.position as u64), active_line: Some(lit / 12), ..state_of(Some(playing.read()), 300) }
    });
    assert_eq!(told, 0, "a song that goes on as it was said to");
}

#[test]
fn with_300_songs_queued_a_message_has_only_what_changed() {
    let mut told = Told::default();
    let mut song = Song::new();
    let mut state = state_of(Some(song.read()), 300);
    let all = bytes(&told.news(state.clone()).unwrap());
    assert!(all > 60_000, "the whole is large: {all}");

    song.position += 60_000.0;
    state.now_playing = Some(song.read());
    let seek = told.news(state.clone()).unwrap();
    assert!(bytes(&seek) < 400, "{}", bytes(&seek));
    assert_eq!((seek.queue, seek.text, seek.player), (None, None, None));

    state.player.as_mut().unwrap().status = PlayerStatus::Paused;
    let pause = told.news(state.clone()).unwrap();
    assert!(bytes(&pause) < 400, "{}", bytes(&pause));
    assert!(pause.player.as_ref().is_some_and(|player| player.as_ref().is_some_and(|player| player.queue.is_empty())));
    assert_eq!((pause.queue, pause.now_playing), (None, None));

    state.volume = None;
    assert_eq!(serde_json::to_value(told.news(state.clone()).unwrap()).unwrap(), serde_json::json!({ "seq": 4, "volume": null }));

    state.player.as_mut().unwrap().queue.truncate(299);
    let shorter = told.news(state).unwrap();
    assert_eq!((shorter.queue.map(|queue| queue.len()), shorter.player), (Some(299), None));
}

#[test]
fn who_comes_later_gets_all_that_was_told() {
    let mut told = Told::default();
    assert_eq!(told.whole(), None);
    let mut song = Song::new();
    told.news(state_of(Some(song.read()), 3));
    song.playing = false;
    let mut state = state_of(Some(song.read()), 2);
    state.lyrics.language = Some("en");
    assert_eq!(told.news(state.clone()).unwrap().seq, 2);
    let whole = told.whole().unwrap();
    assert_eq!((whole.seq, whole.now_playing, whole.queue), (2, Some(state.now_playing.clone()), Some(queue_of(2))));
    let text = whole.text.unwrap();
    assert_eq!((text.document, text.language), (state.lyrics.document.clone(), Some("en")));
    assert_eq!(told.news(state), None, "asking changes nothing of what is told next");
}

/// What the window shows between the messages is where the player is, whatever happened to it, from the first reading after it.
#[test]
fn the_windows_clock_is_the_players() {
    let mut told = Told::default();
    let mut song = Song::new();
    let mut heard: Option<NowPlaying> = None;
    let mut messages = 0;
    let mut goes_on = |song: &mut Song, seconds: u64, what: &str| {
        let before = messages;
        for _ in 0..seconds * 4 {
            if let Some(news) = told.news(state_of(Some(song.read()), 300)) {
                messages += 1;
                heard = news.now_playing.unwrap_or(heard.take());
            }
            for _ in 0..TICK_MS / 10 {
                let shown = heard.as_ref().unwrap().position_now(song.wall);
                let off = shown.abs_diff(song.position as u64);
                assert!(off <= DRIFT_MS + 12, "{what}: {off} ms off");
                song.goes(10);
            }
        }
        messages - before
    };
    assert_eq!(goes_on(&mut song, 20, "plays"), 1);
    song.playing = false;
    assert_eq!(goes_on(&mut song, 20, "paused"), 1);
    song.playing = true;
    assert_eq!(goes_on(&mut song, 5, "plays again"), 1);
    song.position += 60_000.0;
    assert_eq!(goes_on(&mut song, 5, "ahead"), 1);
    song.position -= 45_000.0;
    assert_eq!(goes_on(&mut song, 5, "back"), 1);
    song.position += 40.0;
    assert_eq!(goes_on(&mut song, 5, "a short stall is no less a jump"), 1);
    song.rate = 1_500;
    assert_eq!(goes_on(&mut song, 20, "faster"), 1);
    song.rate = 750;
    assert_eq!(goes_on(&mut song, 20, "slower"), 1);
    // The computer slept: an hour of the wall clock, none of the song's.
    song.wall += 3_600_000;
    assert_eq!(goes_on(&mut song, 5, "back from sleep"), 1);
    // The computer's clock was put right.
    song.wall -= 90_000;
    assert_eq!(goes_on(&mut song, 5, "the clock went back"), 1);
    song.wall += 90_000;
    song.playing = false;
    assert_eq!(goes_on(&mut song, 5, "paused, and the clock went ahead"), 1);
}
