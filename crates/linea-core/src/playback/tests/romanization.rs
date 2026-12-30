//! How the lyrics read comes with them, follows their track, and holds as the person turns it off and on.
use std::sync::{Condvar, Mutex};
use std::thread;

use super::*;
use crate::lang::romanize::{romanize_lines, Romanization};

const JA: [&str; 3] = ["夜の海を歩く", "君の声が聞こえる", "明日もきっと"];
/// The lyrics of the track "yoru", and the ones YouTube Music has.
const OTHER: [&str; 3] = ["雨の夜", "波の音", "夏の風"];

/// Lyrics in the words of `lines`, or in `OTHER` for "yoru", and none for "a miss"; the first `failures` calls fail.
struct Words {
    lines: [&'static str; 3],
    synced: bool,
    failures: usize,
    calls: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl LyricsProvider for Words {
    fn name(&self) -> &'static str {
        if self.synced { "lrclib" } else { "ytm" }
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        if track.title == "a miss" {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        if self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < self.failures {
            return Err(ProviderError::Http("connection refused".into()));
        }
        let mut document = synced_doc(&[10_000, 14_000, 18_000]);
        for (line, text) in document.lines.iter_mut().zip(if track.title == "yoru" { OTHER } else { self.lines }) {
            line.text = text.into();
            line.timestamp_ms = line.timestamp_ms.filter(|_| self.synced);
        }
        document.synced = self.synced;
        document.source = if self.synced { "lrclib" } else { "ytm" }.into();
        document.track_title = track.title.clone();
        document.artist = track.artist.clone();
        Ok(Some(ProviderHit { document, exact: true, ..Default::default() }))
    }
}

/// Reads as the app does, and says what it was asked to; lyrics that start with the line it `holds` wait to be let go.
#[derive(Default)]
struct Desk {
    asked: Mutex<Vec<String>>,
    holds: Mutex<Option<&'static str>>,
    let_go: Condvar,
}

impl Desk {
    fn read(&self, lines: &[LyricLine]) -> Romanization {
        self.asked.lock().unwrap().push(lines[0].text.clone());
        let held = self.holds.lock().unwrap();
        // The limit is for a test that failed meanwhile: its runtime waits for this thread.
        drop(self.let_go.wait_timeout_while(held, Duration::from_secs(20), |holds| *holds == Some(lines[0].text.as_str())).unwrap());
        romanize_lines(lines)
    }

    fn hold(&self, first: &'static str) {
        *self.holds.lock().unwrap() = Some(first);
    }

    /// What is held is read, and has landed, or not, when this returns: the clock of a test stands still while a blocking
    /// task runs, and moves only once nobody has anything to do.
    async fn let_go(&self) {
        *self.holds.lock().unwrap() = None;
        self.let_go.notify_all();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// How the source of lyrics with times answers.
#[derive(Clone, Copy, PartialEq)]
enum Lrclib {
    Answers,
    FailsOnce,
    /// Fails once, and YouTube Music's lyrics, `OTHER` with no times, stand in for its own.
    IsStoodInFor,
}

struct Stage {
    hub: PlaybackHub,
    fake: Arc<FakeSource>,
    sync: Arc<FakeSync>,
    desk: Arc<Desk>,
    _dir: tempfile::TempDir,
}

fn stage(lines: [&'static str; 3], lrclib: Lrclib) -> Stage {
    let dir = tempfile::tempdir().unwrap();
    let words = |lines, synced, failures| Arc::new(Words { lines, synced, failures, calls: Default::default() });
    let ytm = (lrclib == Lrclib::IsStoodInFor).then(|| words(OTHER, false, 0) as Arc<dyn LyricsProvider>);
    let resolver = Resolver::with_ytm(words(lines, true, usize::from(lrclib != Lrclib::Answers)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()), ytm);
    let (fake, sync, desk) = (Arc::new(FakeSource::default()), Arc::new(FakeSync::default()), Arc::new(Desk::default()));
    let reader = desk.clone();
    let hub = PlaybackHub::with_reader(fake.clone(), Arc::new(resolver), HubOptions { sync: Some(sync.clone()), ..HubOptions::default() }, Arc::new(move |lines| reader.read(lines)));
    // YouTube Music is asked only of a track whose video is known.
    let video_id = (lrclib == Lrclib::IsStoodInFor).then(|| CLIP.into());
    fake.set(Some(NowPlaying { video_id, ..now_playing("umi", 15_000, 0, false) }));
    Stage { hub, fake, sync, desk, _dir: dir }
}

impl Stage {
    /// Ticks until `done`, moving the clock by hand: it stands still while a reading is held.
    async fn until(&self, done: impl Fn(&AppState) -> bool) -> AppState {
        for _ in 0..2_000 {
            let state = self.hub.tick(0).await;
            if done(&state) {
                return state;
            }
            tokio::time::advance(Duration::from_millis(50)).await;
            thread::sleep(Duration::from_millis(1)); // a reading that nobody holds is on another thread
        }
        panic!("it never came");
    }

    /// The lyrics that play, found with the romanization off, are asked to be read, and the reading is held.
    async fn held(&self) {
        self.hub.set_aux_prefs(AuxPrefs { romanize: false });
        let first = found(&self.hub).await.lyrics.document.unwrap().lines[0].text.clone();
        self.desk.hold([JA, OTHER].iter().map(|lines| lines[0]).find(|line| *line == first).unwrap());
        self.hub.set_aux_prefs(AuxPrefs { romanize: true });
        let state = self.until(|_| self.desk.asked().contains(&first)).await;
        assert_eq!(state.lyrics.romanization, None, "nobody waits for it");
    }
}

fn read_of(state: &AppState) -> Vec<&str> {
    let lines = state.lyrics.document.iter().flat_map(|document| &document.lines);
    lines.filter_map(|line| Some(state.lyrics.romanization.as_ref()?.get(&line.id)?.as_str())).collect()
}

const OTHER_READ: [&str; 3] = ["ame no yoru", "nami no oto", "natsu no kaze"];
const READ: [&str; 3] = ["yoru no umi o aruku", "kimi no koe ga kikoeru", "ashita mo kitto"];

#[tokio::test(start_paused = true)]
async fn romanization_lands_with_the_lyrics() {
    let stage = stage(JA, Lrclib::Answers);
    // `found` gives the first state that has the lyrics.
    let state = found(&stage.hub).await;
    assert_eq!(read_of(&state), READ);
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(wire["lyrics"]["romanization"]["l0"], READ[0]);
    assert_eq!(wire["lyrics"]["language"], "ja");
}

#[tokio::test(start_paused = true)]
async fn the_language_comes_with_the_lyrics_whatever_the_person_reads_under_them_and_only_when_it_is_known() {
    let known = stage(JA, Lrclib::Answers);
    known.hub.set_aux_prefs(AuxPrefs { romanize: false });
    assert_eq!(found(&known.hub).await.lyrics.language, Some("ja"));
    let unknown = stage(["Szeretlek téged, mint a nap a földet", "és az éjszaka csendes", "la la la"], Lrclib::Answers);
    assert_eq!(found(&unknown.hub).await.lyrics.language, None);
}

#[tokio::test(start_paused = true)]
async fn lyrics_in_latin_letters_have_none() {
    let stage = stage(["one more night", "é só saudade", "na na na"], Lrclib::Answers);
    assert_eq!(found(&stage.hub).await.lyrics.romanization, None);
}

#[tokio::test(start_paused = true)]
async fn romanization_follows_the_epoch() {
    let stage = stage(JA, Lrclib::Answers);
    assert_eq!(read_of(&found(&stage.hub).await), READ);
    stage.fake.set(Some(now_playing("yoru", 0, 0, true)));
    assert_eq!(stage.hub.state(0).lyrics.romanization, None, "not even before the tick");
    stage.held().await;
    stage.fake.set(Some(now_playing("a miss", 0, 0, true)));
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None);
    let miss = stage.until(|state| state.lyrics.status == LyricsStatus::NotFound).await;
    assert_eq!(miss.lyrics.romanization, None);
    stage.desk.let_go().await;
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None, "read too late");
}

#[tokio::test(start_paused = true)]
async fn the_times_of_the_sync_keep_it() {
    let stage = stage(JA, Lrclib::Answers);
    found(&stage.hub).await;
    let session = stage.sync.sessions()[0].clone();
    deliver(&session, SyncEvent::Times(vec![Some(11_000), Some(15_000), Some(19_000)])).await;
    let state = stage.hub.tick(0).await;
    assert_eq!(times_of(state.lyrics.document.as_ref().unwrap())[0], Some(11_000));
    assert_eq!(read_of(&state), READ);
}

#[tokio::test(start_paused = true)]
async fn try_again_brings_it_too() {
    let stage = stage(JA, Lrclib::FailsOnce);
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(stage.hub.tick(0).await.lyrics.status, LyricsStatus::Retrying);
    assert!(stage.hub.retry_lyrics().await);
    assert_eq!(read_of(&stage.hub.state(0)), READ);
}

#[tokio::test(start_paused = true)]
async fn it_goes_and_comes_back_with_the_person() {
    let stage = stage(JA, Lrclib::Answers);
    found(&stage.hub).await;
    stage.hub.set_aux_prefs(AuxPrefs { romanize: false });
    assert_eq!(stage.hub.state(0).lyrics.romanization, None, "at once");
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None);
    stage.hub.set_aux_prefs(AuxPrefs { romanize: true });
    assert_eq!(read_of(&stage.hub.state(0)), READ, "read already: at once");
}

/// The tray and the control server call from threads with no runtime.
#[tokio::test(start_paused = true)]
async fn turned_on_in_the_middle_the_lyrics_are_read_then() {
    let stage = stage(JA, Lrclib::Answers);
    stage.hub.set_aux_prefs(AuxPrefs { romanize: false });
    assert_eq!(found(&stage.hub).await.lyrics.romanization, None);
    assert_eq!(stage.desk.asked(), [""; 0], "nobody wants it");
    stage.desk.hold(JA[0]);
    let hub = stage.hub.clone();
    thread::spawn(move || hub.set_aux_prefs(AuxPrefs { romanize: true })).join().expect("no runtime is needed");
    let state = stage.until(|_| !stage.desk.asked().is_empty()).await;
    assert_eq!((state.lyrics.status, state.lyrics.romanization), (LyricsStatus::Found, None), "nobody waits for it");
    stage.hub.tick(0).await;
    stage.desk.let_go().await;
    assert_eq!(read_of(&stage.hub.state(0)), READ);
    assert_eq!(stage.desk.asked(), [JA[0]], "once");
}

#[tokio::test(start_paused = true)]
async fn what_was_read_for_a_track_that_is_gone_never_lands() {
    let stage = stage(JA, Lrclib::Answers);
    stage.held().await;
    stage.fake.set(Some(now_playing("yoru", 0, 0, true)));
    let next = stage.until(|state| state.lyrics.status == LyricsStatus::Found).await;
    assert_eq!(read_of(&next), OTHER_READ);
    stage.desk.let_go().await;
    assert_eq!(read_of(&stage.hub.tick(0).await), OTHER_READ, "its own, still");
}

/// The track is the same one, and its lyrics are others.
#[tokio::test(start_paused = true)]
async fn what_was_read_of_lyrics_replaced_meanwhile_never_lands() {
    let stage = stage(JA, Lrclib::IsStoodInFor);
    stage.held().await;
    assert_eq!(stage.desk.asked(), [OTHER[0]]);
    let better = stage.until(|state| state.lyrics.origin == Some(ResolutionOrigin::Lrclib)).await;
    assert_eq!(read_of(&better), READ);
    stage.desk.let_go().await;
    assert_eq!(read_of(&stage.hub.tick(0).await), READ);
}

/// Its lyrics come when another one plays: they are of no use, and may be the first to open the dictionary.
#[tokio::test(start_paused = true)]
async fn lyrics_of_a_track_that_is_gone_are_not_read() {
    let stage = stage(JA, Lrclib::Answers);
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(5)).await; // on their way
    stage.fake.set(Some(now_playing("a miss", 0, 0, true)));
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(stage.hub.tick(0).await.lyrics.status, LyricsStatus::NotFound);
    assert_eq!(stage.desk.asked(), [""; 0]);
}

#[test]
fn a_preference_left_out_is_as_nobody_chose_it() {
    assert_eq!(serde_json::from_str::<AuxPrefs>("{}").unwrap(), AuxPrefs { romanize: true });
    assert_eq!(serde_json::from_str::<AuxPrefs>(r#"{"romanize":false,"later":1}"#).unwrap(), AuxPrefs { romanize: false });
}
