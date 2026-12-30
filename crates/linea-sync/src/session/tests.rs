//! Synthetic lyrics, a fake fetcher, a fake transcriber and a synthetic decoder: no network, no
//! real audio. The fake transcriber hears each lyric word where the "audio" puts it, relative to
//! the chunk it is given (the chunk comes from the `on_chunk` hook, set just before the call).

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{oneshot, Notify};

use super::coverage::Available;
use super::*;
use crate::fetch::{FetchError, SourceKind};
use crate::page::NoPage;

/// Two suppliers of the same audio, in parts.
mod parts;
/// The same on real songs, by hand.
mod pairs;

const WORDS: &str = "river mountain candle window garden silver morning yellow \
    bottle forest winter summer pencil doctor island planet \
    rabbit button engine ladder market orange pocket radish \
    shadow spider ticket tunnel valley wallet basket blanket \
    bridge camera carpet castle cheese circle cookie copper \
    cotton cousin dragon finger flower football guitar hammer \
    helmet jacket kettle kitchen lemon letter magnet marble \
    meadow mirror monkey needle office oyster painter palace \
    parrot pepper pillow pirate puzzle rainbow saddle sailor \
    salmon school sister soldier spirit statue stomach street \
    sugar sunset table teacher thunder tiger tomato tower \
    travel turtle uncle velvet village violin wagon water \
    whistle wizard wonder yogurt zebra anchor apple arrow \
    autumn bakery banana barrel beacon beetle bishop blossom \
    breeze bucket butter cabin cactus canyon celery cherry \
    chimney clover cobweb coffee comet crayon crystal daisy \
    desert diamond dolphin donkey eagle falcon feather fiddle \
    garlic glacier goblin harbor hazel honey jungle kitten \
    lantern lizard lobster maple melody mosaic muffin nickel \
    noodle orchard panda peanut pebble penguin pigeon pumpkin \
    quarry quilt raven ribbon saucer scarf seagull shovel \
    spoon squirrel stove sparrow kingdom lagoon mustard napkin \
    orbit bagel compass tulip";

/// 45 lines, one every 4 s from 4 s (LRC time), each with 4 words no other line has, joined by
/// the English function words that make `whatlang` read English (a bare list of nouns reads as
/// Norwegian to it).
fn lyric_texts() -> Vec<String> {
    let words: Vec<&str> = WORDS.split_whitespace().collect();
    words.chunks(4).take(45).map(|w| format!("{} and the {} with {} or {}", w[0], w[1], w[2], w[3])).collect()
}

fn lrc_ms(i: usize) -> u64 {
    4_000 * (i as u64 + 1)
}

fn synced_lines() -> Vec<LyricLine> {
    lyric_texts()
        .into_iter()
        .enumerate()
        .map(|(i, text)| LyricLine { id: format!("l{i}"), text, timestamp_ms: Some(lrc_ms(i)) })
        .collect()
}

fn unsynced_lines() -> Vec<LyricLine> {
    synced_lines().into_iter().map(|l| LyricLine { timestamp_ms: None, ..l }).collect()
}

/// Where the audio really sings line `i`: 3 s before the LRC says.
fn sung_ms(i: usize) -> u64 {
    lrc_ms(i) - 3_000
}

fn request(lines: Vec<LyricLine>) -> SyncRequest {
    SyncRequest {
        source: "mediaremote:com.google.Chrome".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration_ms: 200_000,
        lines,
        video_id: None,
        detected_at: std::time::Instant::now(),
    }
}

/// Sends on its channel when dropped: proof that a pending call was cancelled.
struct DropSignal(Option<oneshot::Sender<()>>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

/// A call that never returns: `started` is notified when it begins, `dropped` fires when it is cancelled.
#[derive(Default)]
struct Hold {
    started: Notify,
    dropped: Mutex<Option<oneshot::Sender<()>>>,
}

impl Hold {
    fn arm(&self) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        *self.dropped.lock().unwrap() = Some(tx);
        rx
    }

    async fn forever(&self) {
        let _signal = DropSignal(self.dropped.lock().unwrap().take());
        self.started.notify_one();
        std::future::pending::<()>().await;
    }
}

#[derive(Default)]
struct FakeFetcher {
    /// What `find` finds, and the one video `known` has.
    id: Option<String>,
    /// The download never ends (to cancel it).
    hang: Option<Hold>,
    fail_find: bool,
    /// `find` panics: the session must not search.
    no_search: bool,
    /// `known` refuses every id.
    bad_id: bool,
    /// The download writes part of the file, then fails.
    fail_download: bool,
    /// YouTube takes the download for a robot's.
    robot: bool,
    /// An earlier session was: the downloads are paused.
    paused: bool,
    /// The download waits for this before going on.
    gate: Option<Arc<Notify>>,
    /// The search waits for this before answering.
    find_gate: Option<Arc<Notify>>,
    finds: AtomicUsize,
    /// The ids `download` was given, in order.
    downloads: Mutex<Vec<String>>,
}

impl FakeFetcher {
    fn with_id(id: &str) -> Arc<Self> {
        Arc::new(Self { id: Some(id.into()), ..Default::default() })
    }

    fn downloads(&self) -> usize {
        self.downloads.lock().unwrap().len()
    }
}

#[async_trait::async_trait]
impl AudioFetcher for FakeFetcher {
    async fn find(&self, _: SourceKind, _: &str, _: &str, _: u64) -> Result<Option<String>, FetchError> {
        self.finds.fetch_add(1, Ordering::SeqCst);
        assert!(!self.no_search, "the session searched for a video it already knew");
        if let Some(gate) = &self.find_gate {
            gate.notified().await;
        }
        if self.fail_find {
            return Err(FetchError::Search("search failed".into()));
        }
        Ok(self.id.clone())
    }

    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        if self.bad_id {
            return Err(FetchError::BadVideoId(video_id.into()));
        }
        Ok(self.id.clone().filter(|id| id == video_id))
    }

    async fn paused(&self) -> bool {
        self.paused
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        self.downloads.lock().unwrap().push(video_id.into());
        if self.robot {
            return Err(FetchError::Robot);
        }
        let file = dir.join(format!("{video_id}.m4a"));
        std::fs::write(&file, b"not really audio")?;
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        if self.fail_download {
            return Err(FetchError::Failed("download failed".into()));
        }
        if let Some(hold) = &self.hang {
            hold.forever().await;
        }
        Ok(file)
    }
}

/// Hears the words of `sung` (line text, audio time) that fall in the current chunk, one every
/// 300 ms from the line's time, in times relative to the chunk.
struct FakeAsr {
    /// The song's audio, when it is not the tone: the words are heard where the chunk it is given has it,
    /// not where the session says it is.
    song: Option<&'static [f32]>,
    sung: Vec<(String, u64)>,
    chunk: Arc<Mutex<Option<(u64, u64)>>>,
    calls: AtomicUsize,
    error: Mutex<Option<AsrError>>,
    /// This call (1-based) loses its chunk (`ChunkFailed`).
    fail_call: Option<usize>,
    /// This call (1-based) fails for good (the server cannot start).
    fatal_call: Option<usize>,
    /// This call (1-based) never returns.
    hold_call: Option<(usize, Hold)>,
    /// This call (1-based) says it started, and answers when it is told to.
    slow_call: Option<(usize, [Arc<Notify>; 2])>,
    /// How many times the session asked the server to get ready.
    warms: AtomicUsize,
    /// Getting ready never ends (to see it stopped).
    warm_hold: Option<Hold>,
    /// Getting ready fails with this.
    warm_error: Mutex<Option<AsrError>>,
}

impl FakeAsr {
    fn new(sung: Vec<(String, u64)>, chunk: Arc<Mutex<Option<(u64, u64)>>>) -> Self {
        Self {
            song: None,
            sung,
            chunk,
            calls: AtomicUsize::new(0),
            error: Mutex::new(None),
            fail_call: None,
            fatal_call: None,
            hold_call: None,
            slow_call: None,
            warms: AtomicUsize::new(0),
            warm_hold: None,
            warm_error: Mutex::new(None),
        }
    }
}

#[async_trait::async_trait]
impl Transcriber for FakeAsr {
    async fn warm(&self) -> Result<(), AsrError> {
        self.warms.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.warm_error.lock().unwrap().take() {
            return Err(error);
        }
        if let Some(hold) = &self.warm_hold {
            hold.forever().await;
        }
        Ok(())
    }

    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError> {
        assert_eq!(language, "en");
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        assert!(call < 100, "the session never stops transcribing");
        if let Some(error) = self.error.lock().unwrap().take() {
            return Err(error);
        }
        if self.fail_call == Some(call) {
            return Err(AsrError::ChunkFailed("the server went away".into()));
        }
        if self.fatal_call == Some(call) {
            return Err(AsrError::Start("the server cannot start".into()));
        }
        if let Some((n, hold)) = &self.hold_call {
            if *n == call {
                hold.forever().await;
            }
        }
        if let Some((_, [started, answer])) = self.slow_call.as_ref().filter(|(n, _)| *n == call) {
            started.notify_one();
            answer.notified().await;
        }
        let (start, end) = self.chunk.lock().unwrap().expect("on_chunk runs before transcribe");
        let late = match self.song {
            Some(song) => match late_ms(&wav, start, song) {
                Some(late) => late,
                None => return Ok(Vec::new()),
            },
            None => 0,
        };
        let mut heard = Vec::new();
        for (text, at) in &self.sung {
            let at = at.saturating_add_signed(late);
            for (k, word) in text.split_whitespace().enumerate() {
                let t = at + 300 * k as u64;
                if (start..end).contains(&t) {
                    heard.push(Word { text: word.into(), start_ms: t - start, end_ms: t - start + 250 });
                }
            }
        }
        Ok(heard)
    }
}

/// How much later than in `song` the audio of `wav`, a chunk from `start`, is, up to 3 s either way: where
/// its loudest half second fits best. `None` when it fits nowhere.
fn late_ms(wav: &[u8], start: u64, song: &[f32]) -> Option<i64> {
    // At 4 kHz, 4 samples to a ms.
    let fewer = |s: &[f32]| s.as_chunks::<4>().0.iter().map(|four| four.iter().sum::<f32>() / 4.0).collect::<Vec<f32>>();
    let energy = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>();
    let heard = fewer(&wav[44..].as_chunks::<2>().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0).collect::<Vec<_>>());
    let (n, own) = heard.as_chunks::<2_000>().0.iter().enumerate().max_by(|a, b| energy(a.1).total_cmp(&energy(b.1)))?;
    let at = start as i64 + n as i64 * 500;
    let from = (at - 3_000).max(0);
    let there = fewer(song.get(from as usize * 16..song.len().min((at + 3_500) as usize * 16))?);
    let alike = |k: usize| {
        let there = &there[k * 4..k * 4 + 2_000];
        own.iter().zip(there).map(|(x, y)| x * y).sum::<f32>() / (energy(own) * energy(there)).sqrt().max(f32::MIN_POSITIVE)
    };
    let (k, best) = (0..=there.len().checked_sub(2_000)? / 4).map(|k| (k, alike(k))).max_by(|a, b| a.1.total_cmp(&b.1))?;
    (best > 0.5).then_some(at - from - k as i64)
}

/// A session wired to fakes: 200 s of a quiet tone, silent in `silent`.
struct Rig {
    fetcher: Arc<FakeFetcher>,
    /// The page that plays the request's video; `None`: no page.
    page: Option<Arc<dyn PageAudio>>,
    /// What the download decodes to, instead of the tone.
    sound: Option<&'static [f32]>,
    asr: Arc<FakeAsr>,
    chunks: Arc<Mutex<Vec<(u64, u64)>>>,
    playhead: Arc<Mutex<Option<u64>>>,
    cache: tempfile::TempDir,
    silent: Option<(u64, u64)>,
    progress: Vec<u8>,
    /// The user seeks here while the first chunk is being transcribed.
    seek: Option<u64>,
    duration_ms: u64,
    fail_decode: bool,
    fail_model: bool,
    /// The model came, and is not kept: the disk, its hash or its archive.
    fail_install: Option<fn() -> AsrError>,
    /// The machine lacks the speech server's runtime (Windows without the Visual C++ runtime).
    fail_runtime: bool,
    /// How many times the model was provisioned.
    prepared: Arc<AtomicUsize>,
    /// The request's video id: the session then skips the search.
    video_id: Option<String>,
    /// The model reports `progress`, then waits for the audio to be decoded, then for this, then
    /// reports `progress_after` and is ready.
    model_gate: Option<Arc<Notify>>,
    progress_after: Vec<u8>,
    /// The model hands its progress to a thread of its own (as a download on the blocking pool
    /// would), which reports this percent when told to, whatever the session is doing then.
    late_progress: Option<Arc<Mutex<Option<std::sync::mpsc::Receiver<u8>>>>>,
}

fn sung_at(shift: impl Fn(usize) -> u64) -> Vec<(String, u64)> {
    lyric_texts().into_iter().enumerate().map(|(i, text)| (text, shift(i))).collect()
}

impl Rig {
    fn new(fetcher: Arc<FakeFetcher>) -> Self {
        Self::with_audio(fetcher, sung_at(sung_ms))
    }

    fn with_audio(fetcher: Arc<FakeFetcher>, sung: Vec<(String, u64)>) -> Self {
        let chunk = Arc::new(Mutex::new(None));
        Rig {
            fetcher,
            page: None,
            sound: None,
            asr: Arc::new(FakeAsr::new(sung, chunk)),
            chunks: Arc::new(Mutex::new(Vec::new())),
            playhead: Arc::new(Mutex::new(Some(60_000))),
            cache: tempfile::tempdir().unwrap(),
            silent: None,
            progress: Vec::new(),
            seek: None,
            duration_ms: 200_000,
            fail_decode: false,
            fail_model: false,
            fail_install: None,
            fail_runtime: false,
            prepared: Arc::new(AtomicUsize::new(0)),
            video_id: None,
            model_gate: None,
            progress_after: Vec::new(),
            late_progress: None,
        }
    }

    fn start(&self, lines: Vec<LyricLine>) -> mpsc::Receiver<SyncUpdate> {
        self.start_in(self.cache.path(), lines)
    }

    fn start_in(&self, cache: &Path, lines: Vec<LyricLine>) -> mpsc::Receiver<SyncUpdate> {
        let (silent, fail_decode, fail_model, fail_runtime) = (self.silent, self.fail_decode, self.fail_model, self.fail_runtime);
        let fail_install = self.fail_install;
        let sound = self.sound;
        let decoded = Arc::new(Notify::new());
        let on_decoded = decoded.clone();
        let decode: Decode = Arc::new(move |path: &Path| {
            assert!(path.is_file(), "the session decodes the downloaded file");
            on_decoded.notify_one();
            if fail_decode {
                return Err(AudioError::Decode("not audio".into()));
            }
            if let Some(sound) = sound {
                return Ok(Pcm16k(sound.to_vec()));
            }
            let samples = (0..200 * SAMPLE_RATE)
                .map(|n| {
                    let ms = n * 1000 / SAMPLE_RATE;
                    if silent.is_some_and(|(s, e)| (s..e).contains(&ms)) {
                        0.0
                    } else {
                        0.1 * ((n as f32) * 0.2).sin()
                    }
                })
                .collect();
            Ok(Pcm16k(samples))
        });
        let (steps, prepared) = (self.progress.clone(), self.prepared.clone());
        let (gate, after, late) = (self.model_gate.clone(), self.progress_after.clone(), self.late_progress.clone());
        let prepare: Prepare = Arc::new(move |progress: Progress| -> Prepared {
            let (steps, gate, after, decoded) = (steps.clone(), gate.clone(), after.clone(), decoded.clone());
            prepared.fetch_add(1, Ordering::SeqCst);
            if let Some(late) = late.as_ref().and_then(|late| late.lock().unwrap().take()) {
                std::thread::spawn(move || {
                    if let Ok(percent) = late.recv() {
                        progress(percent);
                    }
                });
                return Box::pin(std::future::pending());
            }
            Box::pin(async move {
                for p in steps {
                    progress(p);
                }
                if let Some(gate) = gate {
                    decoded.notified().await;
                    gate.notified().await;
                    for p in after {
                        progress(p);
                    }
                }
                if fail_model {
                    return Err(AsrError::Download("the network is gone".into()));
                }
                if let Some(error) = fail_install {
                    return Err(error());
                }
                Ok(())
            })
        });
        let (chunks, current, seek) = (self.chunks.clone(), self.asr.chunk.clone(), self.seek);
        let playhead = self.playhead.clone();
        let seeker = playhead.clone();
        let on_chunk = Arc::new(move |start, end| {
            let mut chunks = chunks.lock().unwrap();
            chunks.push((start, end));
            if chunks.len() == 1 && seek.is_some() {
                *seeker.lock().unwrap() = seek;
            }
            *current.lock().unwrap() = Some((start, end));
        });
        run_with(
            SyncRequest { duration_ms: self.duration_ms, video_id: self.video_id.clone(), ..request(lines) },
            Arc::new(move || *playhead.lock().unwrap()),
            self.fetcher.clone(),
            self.page.clone().unwrap_or_else(|| Arc::new(NoPage)),
            self.asr.clone(),
            cache.to_path_buf(),
            Hooks {
                decode,
                prepare,
                on_chunk,
                runtime: Arc::new(move || {
                    if fail_runtime {
                        return Err(AsrError::WindowsRuntimeMissing(vec!["VCRUNTIME140.dll".into()]));
                    }
                    Ok(())
                }),
            },
        )
    }

    fn chunks(&self) -> Vec<(u64, u64)> {
        self.chunks.lock().unwrap().clone()
    }

    fn tmp_entries(&self) -> usize {
        std::fs::read_dir(self.cache.path().join("sync").join("tmp")).map_or(0, |d| d.count())
    }
}

/// The next update, or `None` when the session ended; a session that stalls fails the test.
///
/// The session tests run on tokio's paused clock: these 20 s are virtual, and pass only while
/// nothing can make progress (no task ready, no `spawn_blocking` file work running). So a hung
/// session fails at once, and a slow disk never does: on a loaded machine, the session's file
/// operations (tempdirs, the words cache's rename) waited more than 20 s of wall time behind other
/// processes' write-back. A hang inside that blocking work is caught by `within`'s wall-time guard.
async fn next(rx: &mut mpsc::Receiver<SyncUpdate>) -> Option<SyncUpdate> {
    within(rx.recv()).await
}

async fn collect(mut rx: mpsc::Receiver<SyncUpdate>) -> Vec<SyncUpdate> {
    let mut all = Vec::new();
    while let Some(update) = next(&mut rx).await {
        all.push(update);
    }
    all
}

fn times(updates: &[SyncUpdate]) -> Vec<Vec<Option<u64>>> {
    updates
        .iter()
        .filter_map(|u| match u {
            SyncUpdate::Times(t) => Some(t.clone()),
            SyncUpdate::Status(_) => None,
        })
        .collect()
}

fn statuses(updates: &[SyncUpdate]) -> Vec<SyncStatus> {
    updates
        .iter()
        .filter_map(|u| match u {
            SyncUpdate::Status(s) => Some(s.clone()),
            SyncUpdate::Times(_) => None,
        })
        .collect()
}

/// The statuses without the model's percents, which the speech side sends from its own task.
fn without_preparing(statuses: &[SyncStatus]) -> Vec<SyncStatus> {
    statuses.iter().filter(|s| !matches!(s, SyncStatus::Preparing { .. })).cloned().collect()
}

fn unavailable(reason: &str) -> SyncStatus {
    SyncStatus::Unavailable { reason: reason.into() }
}

fn assert_shift(times: &[Option<u64>], range: std::ops::Range<usize>, shift: i64) {
    for i in range {
        let t = times[i].unwrap_or_else(|| panic!("line {i} has a time"));
        let expected = lrc_ms(i) as i64 + shift;
        assert!((t as i64 - expected).abs() <= 1, "line {i}: {t}, expected {expected}");
    }
}

#[tokio::test(start_paused = true)]
async fn first_correction_comes_from_the_playhead_chunk() {
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    let mut rx = rig.start(synced_lines());
    let first = loop {
        match next(&mut rx).await.expect("a correction") {
            SyncUpdate::Times(t) => break t,
            SyncUpdate::Status(s) => assert_ne!(s, unavailable("no-match")),
        }
    };
    assert_eq!(rig.chunks()[0].0, 58_000);
    assert_eq!(first.len(), 45);
    assert_shift(&first, 0..45, -3_000);
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::Corrected)));
}

#[tokio::test(start_paused = true)]
async fn seek_moves_the_next_chunk_to_the_playhead() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.seek = Some(150_000);
    let all = collect(rig.start(synced_lines())).await;
    let chunks = rig.chunks();
    assert_eq!(chunks[0], (58_000, 73_000));
    assert_eq!(chunks[1], (148_000, 163_000));
    // Then ahead of the new chunk, not back to where the first one stopped.
    assert_eq!(chunks[2].0, 161_000);
    assert!(!times(&all).is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_whole_track_is_covered_and_late_words_survive_the_backfill() {
    // The audio drifts: lines after 100 s are sung 1 s early instead of 3 s.
    let sung = sung_at(|i| if lrc_ms(i) < 100_000 { lrc_ms(i) - 3_000 } else { lrc_ms(i) - 1_000 });
    let rig = Rig::with_audio(FakeFetcher::with_id("vid-a"), sung);
    let all = collect(rig.start(synced_lines())).await;
    let last = times(&all).pop().expect("times");
    // Far from the change, each section keeps its own offset, after the back-fill of [0, 58 s).
    assert_shift(&last, 0..17, -3_000); // LRC 4–68 s
    assert_shift(&last, 32..45, -1_000); // LRC 132–180 s
    let mut covered = Coverage::default();
    for (s, e) in rig.chunks() {
        covered.add(s, e);
    }
    assert_eq!(covered.first_gap(0, 200_000), None, "chunks {:?}", rig.chunks());
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
}

#[tokio::test(start_paused = true)]
async fn unsynced_lyrics_get_line_times() {
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    *rig.playhead.lock().unwrap() = Some(0);
    let all = collect(rig.start(unsynced_lines())).await;
    let last = times(&all).pop().expect("times");
    assert_eq!(last.len(), 45);
    for (i, t) in last.iter().enumerate() {
        let t = t.unwrap_or_else(|| panic!("line {i} has a time"));
        assert!(t.abs_diff(sung_ms(i)) <= 1, "line {i}: {t}, sung at {}", sung_ms(i));
    }
    assert!(statuses(&all).contains(&SyncStatus::Corrected));
}

/// Every `Times` sent, with the update that follows it.
fn times_and_next(updates: &[SyncUpdate]) -> Vec<(Vec<Option<u64>>, Option<SyncUpdate>)> {
    updates
        .iter()
        .enumerate()
        .filter_map(|(i, u)| match u {
            SyncUpdate::Times(t) => Some((t.clone(), updates.get(i + 1).cloned())),
            SyncUpdate::Status(_) => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn unsynced_lyrics_are_corrected_only_once_half_of_their_lines_have_a_time() {
    // The first chunk (from 0 s) hears 4 of the 45 lines: too few to show the lyrics synced.
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    *rig.playhead.lock().unwrap() = Some(0);
    let all = collect(rig.start(unsynced_lines())).await;
    let sent = times_and_next(&all);
    assert!(!sent.is_empty());
    for (times, _) in &sent {
        let timed = times.iter().filter(|t| t.is_some()).count();
        assert!(timed * 2 >= times.len(), "a Times with {timed} of {} lines timed", times.len());
    }
    assert_eq!(sent[0].1, Some(SyncUpdate::Status(SyncStatus::Corrected)), "`Corrected` comes with the first Times");
}

#[tokio::test(start_paused = true)]
async fn unsynced_lyrics_with_under_half_of_their_lines_heard_end_in_no_match() {
    // The audio sings only the first 20 of the 45 lines.
    let first_20 = || sung_at(sung_ms).into_iter().take(20).collect::<Vec<_>>();
    let rig = Rig::with_audio(FakeFetcher::with_id("vid-a"), first_20());
    *rig.playhead.lock().unwrap() = Some(0);
    let all = collect(rig.start(unsynced_lines())).await;
    assert!(times(&all).is_empty(), "the lyrics stay without timing");
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, SyncStatus::Transcribing, unavailable("no-match")]);
    assert!(kept(rig.cache.path()).complete());
    // Resumed from the kept words: still under half, still no correction.
    let again = Rig::with_audio(FakeFetcher::with_id("vid-a"), first_20());
    let all = collect(again.start_in(rig.cache.path(), unsynced_lines())).await;
    assert!(times(&all).is_empty());
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, unavailable("no-match")]);
    assert_eq!(again.fetcher.downloads(), 0);
}

#[tokio::test(start_paused = true)]
async fn without_the_windows_runtime_nothing_is_downloaded() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.fail_runtime = true;
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(all, vec![SyncUpdate::Status(unavailable("windows-runtime"))]);
    assert_eq!(rig.fetcher.finds.load(Ordering::SeqCst), 0, "no search: its first one provisions yt-dlp");
    assert_eq!(rig.fetcher.downloads(), 0, "no track audio");
    assert_eq!(rig.prepared.load(Ordering::SeqCst), 0, "no model");
    assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 0, "no CrispASR build");
}

#[tokio::test(start_paused = true)]
async fn no_equivalent_leaves_lrclib_timing() {
    let rig = Rig::new(Arc::new(FakeFetcher::default()));
    let all = collect(rig.start(synced_lines())).await;
    assert!(times(&all).is_empty());
    assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, unavailable("no-equivalent")]);
    assert_eq!(rig.fetcher.downloads(), 0);
}

#[tokio::test(start_paused = true)]
async fn known_video_id_skips_the_search() {
    let fetcher = Arc::new(FakeFetcher { id: Some("OA2YUsJyQI0".into()), no_search: true, ..Default::default() });
    let mut rig = Rig::new(fetcher);
    rig.video_id = Some("OA2YUsJyQI0".into());
    let mut rx = rig.start(synced_lines());
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::FindingAudio)));
    let first = loop {
        match next(&mut rx).await.expect("a correction") {
            SyncUpdate::Times(t) => break t,
            SyncUpdate::Status(s) => assert!(!matches!(s, SyncStatus::Unavailable { .. }), "{s:?}"),
        }
    };
    assert_shift(&first, 0..45, -3_000);
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::Corrected)));
    assert_eq!(rig.fetcher.finds.load(Ordering::SeqCst), 0, "no search");
    assert_eq!(*rig.fetcher.downloads.lock().unwrap(), ["OA2YUsJyQI0"], "the given video");
    // The words are kept after each chunk, so only once the session has ended are they all on disk.
    collect(rx).await;
    assert!(rig.cache.path().join("sync/words/OA2YUsJyQI0.json").is_file(), "the words are kept under the given id");
}

#[tokio::test(start_paused = true)]
async fn a_known_video_the_fetcher_lacks_or_refuses_ends_the_session() {
    for (bad_id, reason) in [(false, "no-equivalent"), (true, "search")] {
        let fetcher = Arc::new(FakeFetcher { id: Some("vid-other".into()), no_search: true, bad_id, ..Default::default() });
        let mut rig = Rig::new(fetcher);
        rig.video_id = Some("OA2YUsJyQI0".into());
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, unavailable(reason)], "{reason}");
        assert_eq!(rig.fetcher.finds.load(Ordering::SeqCst), 0, "{reason}: no search");
        assert_eq!(rig.fetcher.downloads(), 0, "{reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn unsupported_language_is_unavailable() {
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    let hungarian = [
        "Szeretlek téged, mint a nap a földet",
        "Az éjszaka csendes, és a csillagok ragyognak",
        "Nem tudom, hogy holnap merre visz az út",
        "Mindig veled leszek, bárhol is legyél",
    ];
    let lines = hungarian
        .iter()
        .enumerate()
        .map(|(i, t)| LyricLine { id: format!("l{i}"), text: t.to_string(), timestamp_ms: Some(lrc_ms(i)) })
        .collect();
    let all = collect(rig.start(lines)).await;
    assert_eq!(all, vec![SyncUpdate::Status(unavailable("language"))]);
    assert_eq!(rig.fetcher.finds.load(Ordering::SeqCst), 0);
}

#[test]
fn the_synthetic_lyrics_read_as_english() {
    assert_eq!(language_of(&synced_lines()), Some("en"));
}

#[tokio::test(start_paused = true)]
async fn words_are_cached_per_video_id() {
    let first = Rig::new(FakeFetcher::with_id("vid-a"));
    let all = collect(first.start(synced_lines())).await;
    let expected = times(&all).pop().expect("times");
    assert!(first.cache.path().join("sync/words/vid-a.json").is_file());
    assert_eq!(first.tmp_entries(), 0, "the download directory is gone");

    let again = Rig::new(FakeFetcher::with_id("vid-a"));
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(times(&all), vec![expected]);
    assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, SyncStatus::Corrected]);
    assert_eq!(again.fetcher.downloads(), 0);
    assert_eq!(again.asr.calls.load(Ordering::SeqCst), 0);

    let other = Rig::new(FakeFetcher::with_id("vid-b"));
    collect(other.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(other.fetcher.downloads(), 1);
    assert!(other.asr.calls.load(Ordering::SeqCst) > 0);
}

#[tokio::test(start_paused = true)]
async fn words_heard_as_another_language_or_by_another_model_are_heard_again() {
    let first = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(first.start(synced_lines())).await;
    let path = first.cache.path().join("sync/words/vid-a.json");
    let whole: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    // Each field as another session would have left it, and gone, as in a file from before they were kept.
    for (field, other) in [("language", Some("pt")), ("model", Some("another")), ("language", None), ("model", None)] {
        let mut file = whole.clone();
        match other {
            Some(other) => file[field] = other.into(),
            None => drop(file.as_object_mut().unwrap().remove(field).expect("it is written")),
        }
        std::fs::write(&path, file.to_string()).unwrap();
        let again = Rig::new(FakeFetcher::with_id("vid-a"));
        collect(again.start_in(first.cache.path(), synced_lines())).await;
        assert!(again.asr.calls.load(Ordering::SeqCst) > 0, "{field} {other:?}");
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["language"], "en");
    }
}

#[tokio::test(start_paused = true)]
async fn dropping_the_receiver_stops_the_session() {
    // Dropped while the 2nd chunk is being transcribed: that call is cancelled, no other starts.
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    Arc::get_mut(&mut rig.asr).unwrap().hold_call = Some((2, Hold::default()));
    let hold = &rig.asr.hold_call.as_ref().unwrap().1;
    let cancelled = hold.arm();
    let rx = rig.start(synced_lines());
    hold.started.notified().await;
    drop(rx);
    cancelled.await.expect("the pending transcription is dropped with the session");
    assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 2);
    assert_eq!(rig.tmp_entries(), 0);

    // Dropped in the middle of the download: the session's directory goes with it. (The test
    // runtime has one thread: when the signal arrives, the whole session has been dropped.)
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), hang: Some(Hold::default()), ..Default::default() });
    let cancelled = fetcher.hang.as_ref().unwrap().arm();
    let rig = Rig::new(fetcher);
    let rx = rig.start(synced_lines());
    rig.fetcher.hang.as_ref().unwrap().started.notified().await;
    assert_eq!(rig.tmp_entries(), 1);
    drop(rx);
    cancelled.await.expect("the pending download is dropped with the session");
    assert_eq!(rig.tmp_entries(), 0);
}

/// How the sessions here hear: their lyrics are in English.
const IN_ENGLISH: cache::Hearing = cache::Hearing { model: MODEL_SHA256, language: "en" };

fn kept(cache: &Path) -> cache::Heard {
    cache::load(&cache.join("sync/words/vid-a.json"), IN_ENGLISH).expect("the words are kept")
}

/// `f`, or a failed test when it takes more than 20 s of the paused clock (see [`next`]).
async fn within<T>(f: impl std::future::Future<Output = T>) -> T {
    within_wall(Duration::from_secs(120), f).await
}

/// `within`, with its guard of `wall` real time: work inside `spawn_blocking` holds the paused
/// clock still, so a hang there never reaches the 20 s; the guard fails the test instead of
/// leaving it hanging. A thread waits out `wall` and is released as soon as `f` is done.
async fn within_wall<T>(wall: Duration, f: impl std::future::Future<Output = T>) -> T {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let (expire, expired) = oneshot::channel::<()>();
    std::thread::spawn(move || {
        if finished.recv_timeout(wall) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            let _ = expire.send(());
        }
    });
    let result = tokio::select! {
        // The guard first: when a starved test thread finds both ready, the wall time has passed.
        biased;
        Ok(()) = expired => panic!("stuck for {wall:?} of wall time (inside blocking work)"),
        result = tokio::time::timeout(Duration::from_secs(20), f) => result.expect("the session moves on"),
    };
    drop(done);
    result
}

/// A session for `vid-a` dropped during its 3rd chunk: `[58 s, 86 s)` is kept in its cache.
async fn interrupted_session() -> Rig {
    let mut first = Rig::new(FakeFetcher::with_id("vid-a"));
    Arc::get_mut(&mut first.asr).unwrap().hold_call = Some((3, Hold::default()));
    let hold = &first.asr.hold_call.as_ref().unwrap().1;
    let cancelled = hold.arm();
    let rx = first.start(synced_lines());
    within(hold.started.notified()).await;
    drop(rx);
    within(cancelled).await.unwrap();
    assert_eq!(first.chunks()[..2], [(58_000, 73_000), (71_000, 86_000)]);
    assert_eq!(kept(first.cache.path()).covered.spans(), [(58_000, 86_000)]);
    first
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_session_is_resumed_by_the_next() {
    let first = interrupted_session().await;
    let mut resumed = Rig::new(FakeFetcher::with_id("vid-a"));
    resumed.progress = vec![0, 50, 100];
    let all = collect(resumed.start_in(first.cache.path(), synced_lines())).await;
    // The kept words correct the lyrics before anything is downloaded; after `Corrected` no other
    // status follows (no `Preparing`, no `DownloadingAudio`, no `Transcribing`), so `Corrected` is
    // the last. The model's percents, on their own task since the session started, can only come
    // before it.
    assert_eq!(without_preparing(&statuses(&all)), [SyncStatus::FindingAudio, SyncStatus::Corrected]);
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
    let chunks = resumed.chunks();
    // The playhead (60 s) is inside what was kept: the first chunk is the gap ahead of it.
    assert_eq!(chunks[0], (84_000, 99_000));
    assert!(chunks.iter().all(|&(start, _)| !(58_000..84_000).contains(&start)), "heard again: {chunks:?}");
    assert_eq!(resumed.fetcher.downloads(), 1);
    assert_shift(&times(&all).pop().unwrap(), 0..45, -3_000);
    assert!(kept(first.cache.path()).complete());
}

#[tokio::test(start_paused = true)]
async fn a_step_that_fails_after_corrected_keeps_the_correction() {
    // Resumed from the cache, then the model, the download or the decoding fails.
    for step in ["model", "download", "decode"] {
        let first = interrupted_session().await;
        let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), fail_download: step == "download", ..Default::default() });
        let mut resumed = Rig::new(fetcher);
        resumed.fail_model = step == "model";
        resumed.fail_decode = step == "decode";
        resumed.progress = vec![0, 100];
        let all = collect(resumed.start_in(first.cache.path(), synced_lines())).await;
        assert_eq!(without_preparing(&statuses(&all)), [SyncStatus::FindingAudio, SyncStatus::Corrected], "{step}");
        assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected), "{step}");
        assert_eq!(times(&all).len(), 1, "{step}");
        assert_eq!(first.tmp_entries(), 0, "{step}");
    }
    // A fresh session whose speech server fails for good after the first correction.
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    Arc::get_mut(&mut rig.asr).unwrap().fatal_call = Some(2);
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, SyncStatus::Transcribing, SyncStatus::Corrected]);
    assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 2, "no retry");
}

#[tokio::test(start_paused = true)]
async fn failed_steps_end_with_their_reason_and_leave_no_directory() {
    for step in ["search", "model", "download", "decode"] {
        let fetcher = Arc::new(FakeFetcher {
            id: Some("vid-a".into()),
            fail_find: step == "search",
            fail_download: step == "download",
            ..Default::default()
        });
        let mut rig = Rig::new(fetcher);
        rig.fail_model = step == "model";
        rig.fail_decode = step == "decode";
        let all = collect(rig.start(synced_lines())).await;
        assert!(times(&all).is_empty(), "{step}");
        assert_eq!(statuses(&all).last(), Some(&unavailable(step)), "{step}");
        assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 0, "{step}");
        assert_eq!(rig.tmp_entries(), 0, "{step}: the session's directory is gone");
    }
}

#[tokio::test(start_paused = true)]
async fn a_robot_refusal_ends_the_session_with_its_own_reason() {
    let rig = Rig::new(Arc::new(FakeFetcher { id: Some("abc".into()), robot: true, ..Default::default() }));
    let updates = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&updates), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, unavailable("robot")]);
}

/// With the downloads paused a session, searched or named, asks for no audio and starts no speech
/// side, but the words kept of the video still count.
#[tokio::test(start_paused = true)]
async fn with_the_downloads_paused_only_the_words_kept_time_the_lyrics() {
    let interrupted = interrupted_session().await;
    let words = std::fs::read(cache::words_file(interrupted.cache.path(), "vid-a").unwrap()).unwrap();
    for video_id in [None, Some("vid-a".to_string())] {
        for kept in [false, true] {
            let mut rig = Rig::new(Arc::new(FakeFetcher { id: Some("vid-a".into()), paused: true, ..Default::default() }));
            rig.video_id = video_id.clone();
            if kept {
                let file = cache::words_file(rig.cache.path(), "vid-a").unwrap();
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, &words).unwrap();
            }
            let updates = collect(rig.start(synced_lines())).await;
            let last = if kept { SyncStatus::Corrected } else { unavailable("robot") };
            assert_eq!(statuses(&updates), [SyncStatus::FindingAudio, last], "{video_id:?}, kept {kept}");
            assert_eq!(rig.fetcher.downloads(), 0);
            assert_eq!((rig.prepared.load(Ordering::SeqCst), rig.asr.warms.load(Ordering::SeqCst)), (0, 0), "the speech side started");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_lost_chunk_is_not_kept_and_the_next_session_hears_only_it() {
    let mut first = Rig::new(FakeFetcher::with_id("vid-a"));
    Arc::get_mut(&mut first.asr).unwrap().fail_call = Some(3);
    let all = collect(first.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected), "the session carries on");
    let lost = first.chunks()[2];
    assert_eq!(lost, (84_000, 99_000));
    let heard = kept(first.cache.path());
    assert_eq!(heard.covered.spans(), [(0, 86_000), (97_000, 200_000)]);
    assert!(!heard.complete());

    let second = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(second.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(second.chunks(), vec![lost]);
    assert_eq!(second.fetcher.downloads(), 1);
    assert!(kept(first.cache.path()).complete());
}

#[tokio::test(start_paused = true)]
async fn a_track_over_20_minutes_is_not_synced() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.duration_ms = 20 * 60 * 1000 + 1;
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(all, vec![SyncUpdate::Status(unavailable("too-long"))]);
    assert_eq!(rig.fetcher.finds.load(Ordering::SeqCst), 0);
}

/// Sets the last-modified time of a file or a directory to two hours ago. The handle only needs to
/// write attributes; on Windows a directory opens only with `FILE_FLAG_BACKUP_SEMANTICS`.
fn age_two_hours(path: &Path) {
    let mut options = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options.access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    // On Unix, the owner sets the times through any descriptor, a directory's included.
    #[cfg(not(windows))]
    options.read(true);
    let two_hours_ago = std::time::SystemTime::now() - Duration::from_secs(2 * 3600);
    options.open(path).unwrap().set_modified(two_hours_ago).unwrap();
    let modified = std::fs::metadata(path).unwrap().modified().unwrap();
    assert!(modified <= two_hours_ago + Duration::from_secs(1), "{} was aged", path.display());
}

#[tokio::test(start_paused = true)]
async fn old_session_directories_are_swept() {
    let rig = Rig::new(Arc::new(FakeFetcher::default()));
    let tmp = rig.cache.path().join("sync/tmp");
    for name in ["session-old", "session-fresh", "other-old"] {
        std::fs::create_dir_all(tmp.join(name)).unwrap();
        std::fs::write(tmp.join(name).join("x.webm"), b"x").unwrap();
    }
    for name in ["session-old", "other-old"] {
        age_two_hours(&tmp.join(name));
    }
    collect(rig.start(synced_lines())).await;
    assert!(!tmp.join("session-old").exists());
    assert!(tmp.join("session-fresh").exists(), "a running session's directory stays");
    assert!(tmp.join("other-old").exists(), "only session directories are swept");
}

#[tokio::test(start_paused = true)]
async fn old_half_written_word_files_are_swept() {
    let rig = Rig::new(Arc::new(FakeFetcher::default()));
    let words = rig.cache.path().join("sync/words");
    std::fs::create_dir_all(&words).unwrap();
    for name in [".words-old.part", ".words-fresh.part", "vid-a.json"] {
        std::fs::write(words.join(name), b"{}").unwrap();
    }
    for name in [".words-old.part", "vid-a.json"] {
        age_two_hours(&words.join(name));
    }
    collect(rig.start(synced_lines())).await;
    assert!(!words.join(".words-old.part").exists());
    assert!(words.join(".words-fresh.part").exists(), "a write in progress stays");
    assert!(words.join("vid-a.json").exists(), "the kept words stay, however old");
}

#[tokio::test(start_paused = true)]
async fn silent_chunks_skip_the_model() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.silent = Some((100_000, 200_000));
    let all = collect(rig.start(synced_lines())).await;
    let chunks = rig.chunks();
    assert!(chunks.iter().all(|&(start, _)| start < 100_000), "{chunks:?}");
    // Still sent: [0, 100 s) in ~13 s steps, and the whole track was covered.
    assert!(chunks.len() >= 7, "{chunks:?}");
    assert!(!times(&all).is_empty());
    assert!(kept(rig.cache.path()).complete(), "the silent part is covered too");
}

/// A clip that stops the song for 20 s, with only two lines heard after it: they are enough once the
/// silence before them was heard whole, and its last part is a silent chunk.
#[tokio::test(start_paused = true)]
async fn a_silent_chunk_completes_the_pause_that_explains_a_scene() {
    let mut sung = sung_at(|i| if i < 30 { sung_ms(i) } else { lrc_ms(i) + 17_000 });
    sung.truncate(32);
    let mut rig = Rig::with_audio(FakeFetcher::with_id("vid-a"), sung);
    rig.silent = Some((121_000, 140_500));
    *rig.playhead.lock().unwrap() = Some(140_000);
    let all = collect(rig.start(synced_lines())).await;
    assert!(rig.chunks().iter().all(|&(start, _)| start != 130_000), "[130 s, 140 s) is silent: {:?}", rig.chunks());
    let last = times(&all).pop().expect("times");
    assert_shift(&last, 0..30, -3_000);
    assert_shift(&last, 30..45, 17_000);
}

/// What was kept before the quiet spans were measured stays good: nothing is downloaded for them,
/// and a session that has something left to hear, and so the audio, measures them.
#[tokio::test(start_paused = true)]
async fn words_kept_without_the_quiet_spans_are_still_used() {
    let first = interrupted_session().await;
    let path = first.cache.path().join("sync/words/vid-a.json");
    assert!(kept(first.cache.path()).quiet.is_some());
    let forget = || {
        let mut stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        stored.as_object_mut().unwrap().remove("quiet").expect("the quiet spans are kept");
        std::fs::write(&path, stored.to_string()).unwrap();
        assert_eq!(kept(first.cache.path()).quiet, None);
    };
    forget();
    let resumed = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(resumed.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(resumed.fetcher.downloads(), 1);
    assert!(kept(first.cache.path()).complete() && kept(first.cache.path()).quiet.is_some());

    forget();
    let again = Rig::new(FakeFetcher::with_id("vid-a"));
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(again.fetcher.downloads(), 0);
    assert_shift(&times(&all).pop().unwrap(), 0..45, -3_000);
}

/// The last lines are sung after a silence, and nothing was heard of them.
#[tokio::test(start_paused = true)]
async fn lines_nothing_was_heard_of_wait_for_the_sound() {
    let mut sung = sung_at(sung_ms);
    sung.truncate(44);
    let mut rig = Rig::with_audio(FakeFetcher::with_id("vid-a"), sung);
    let expected = sung_ms(44);
    rig.silent = Some((expected - 1_000, expected + 4_000));
    let all = collect(rig.start(synced_lines())).await;
    let last = times(&all).pop().expect("times");
    assert_shift(&last, 0..44, -3_000);
    assert_eq!(last[44], Some(expected + 4_000));
    assert_eq!(kept(rig.cache.path()).quiet, Some(vec![(expected - 1_000, expected + 4_000)]));
}

/// The one rule for the step shown (review M4): the audio's steps until the audio is decoded, then
/// the model's percent while it still downloads, then listening. The percents the model reports
/// while the audio downloads are never shown: they would hide the download.
#[tokio::test(start_paused = true)]
async fn the_model_percent_shows_only_once_the_audio_is_decoded() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.progress = vec![0, 0, 1, 1, 1, 2];
    let gate = Arc::new(Notify::new());
    rig.model_gate = Some(gate.clone());
    rig.progress_after = vec![100];
    let mut rx = rig.start(synced_lines());
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::FindingAudio)));
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::DownloadingAudio)));
    // The audio is decoded and the model is not ready: its last percent, once.
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::Preparing { percent: 2 })));
    gate.notify_one();
    let rest = statuses(&collect(rx).await);
    // 100 shows when the session reads it before the model is ready; then listening.
    let listening = rest.iter().position(|s| *s == SyncStatus::Transcribing).expect("transcribing");
    assert!(rest[..listening].iter().all(|s| *s == SyncStatus::Preparing { percent: 100 }), "{rest:?}");
    assert_eq!(rest.last(), Some(&SyncStatus::Corrected));
    assert!(rest[listening..].iter().all(|s| !matches!(s, SyncStatus::Preparing { .. })), "{rest:?}");
}

/// A model already there (or whose download ended during the audio's) shows no percent at all.
#[tokio::test(start_paused = true)]
async fn a_model_ready_before_the_audio_shows_no_percent() {
    let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
    rig.progress = vec![0, 50, 100];
    let all = statuses(&collect(rig.start(synced_lines())).await);
    assert_eq!(all[..3], [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, SyncStatus::Transcribing], "{all:?}");
    assert!(!all.iter().any(|s| matches!(s, SyncStatus::Preparing { .. })), "{all:?}");
}

/// Review I1: a percent the model reports after the session ended is never sent: the last status
/// stays the final one. (Before, the progress callback held its own sender: a download thread
/// reporting after `Unavailable` put a `Preparing` after it, and the pill froze on it.)
#[tokio::test(start_paused = true)]
async fn nothing_follows_the_final_status() {
    let gate = Arc::new(Notify::new());
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), fail_download: true, gate: Some(gate.clone()), ..Default::default() });
    let mut rig = Rig::new(fetcher);
    let (report, late) = std::sync::mpsc::channel();
    rig.late_progress = Some(Arc::new(Mutex::new(Some(late))));
    let mut rx = rig.start(synced_lines());
    // The model's download is under way before the audio's fails.
    within(async {
        while rig.prepared.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    gate.notify_one();
    let mut seen = Vec::new();
    while let Some(update) = next(&mut rx).await {
        let last = matches!(update, SyncUpdate::Status(SyncStatus::Unavailable { .. }));
        seen.push(update);
        if last {
            break;
        }
    }
    assert_eq!(statuses(&seen).last(), Some(&unavailable("download")));
    // The model's thread reports now, after the session's last status.
    report.send(42).unwrap();
    assert_eq!(next(&mut rx).await, None, "the session ended on its final status");
}

#[tokio::test(start_paused = true)]
async fn transcriber_errors_end_the_session_with_a_reason() {
    for (error, reason) in [
        (AsrError::WindowsRuntimeMissing(vec!["VCRUNTIME140.dll".into()]), "windows-runtime"),
        (AsrError::Start("no".into()), "asr"),
    ] {
        let rig = Rig::new(FakeFetcher::with_id("vid-a"));
        *rig.asr.error.lock().unwrap() = Some(error);
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(statuses(&all).last(), Some(&unavailable(reason)));
        assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 1, "no retry");
    }
}

/// The owner's ruling (2026-12-15): the model and the speech server start beside the download, not
/// after the decode (the Mac's first chunk waited 8.3 s for the server); with the search, for a
/// source that needs one (review M2, W1).
#[tokio::test(start_paused = true)]
async fn the_speech_side_starts_beside_the_download() {
    let hold = Hold::default();
    let _dropped = hold.arm();
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), hang: Some(hold), ..Default::default() });
    let rig = Rig::new(fetcher.clone());
    let mut rx = rig.start(synced_lines());
    within(fetcher.hang.as_ref().unwrap().started.notified()).await;
    // The download has not ended, and the speech side is already up.
    within(async {
        while rig.asr.warms.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert_eq!(rig.prepared.load(Ordering::SeqCst), 1, "the model was checked first");
    assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 0, "nothing transcribed yet");
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::FindingAudio)));
    assert_eq!(next(&mut rx).await, Some(SyncUpdate::Status(SyncStatus::DownloadingAudio)));
}

/// Review M2 and W1: a source that needs a search starts the speech side with the search, beside
/// it, and a session that then will not transcribe stops it the moment it knows: no upload found,
/// or every word of the upload already kept.
#[tokio::test(start_paused = true)]
async fn the_speech_side_starts_with_the_search_and_stops_when_nothing_will_be_heard() {
    let first = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(first.start(synced_lines())).await;
    assert!(kept(first.cache.path()).complete());
    for (id, last) in [(None, unavailable("no-equivalent")), (Some("vid-a"), SyncStatus::Corrected)] {
        let gate = Arc::new(Notify::new());
        let fetcher = Arc::new(FakeFetcher { id: id.map(Into::into), find_gate: Some(gate.clone()), ..Default::default() });
        let mut rig = Rig::new(fetcher);
        Arc::get_mut(&mut rig.asr).unwrap().warm_hold = Some(Hold::default());
        let stopped = rig.asr.warm_hold.as_ref().unwrap().arm();
        let rx = rig.start_in(first.cache.path(), synced_lines());
        // The search has not answered, and the speech server is already starting.
        within(rig.asr.warm_hold.as_ref().unwrap().started.notified()).await;
        assert_eq!((rig.fetcher.finds.load(Ordering::SeqCst), rig.prepared.load(Ordering::SeqCst)), (1, 1), "{id:?}");
        gate.notify_one();
        let all = collect(rx).await;
        assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, last], "{id:?}");
        within(stopped).await.expect("the speech side was stopped once nothing was to be heard");
        assert_eq!((rig.asr.calls.load(Ordering::SeqCst), rig.fetcher.downloads()), (0, 0), "{id:?}");
    }
}

/// Review M2: a session that names its video, every word of which is already kept, starts no
/// speech side at all (the words kept are known before the session would search).
#[tokio::test(start_paused = true)]
async fn a_named_video_already_heard_starts_no_speech() {
    let first = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(first.start(synced_lines())).await;
    assert!(kept(first.cache.path()).complete());
    let mut again = Rig::new(Arc::new(FakeFetcher { id: Some("vid-a".into()), no_search: true, ..Default::default() }));
    again.video_id = Some("vid-a".into());
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, SyncStatus::Corrected]);
    assert_eq!((again.prepared.load(Ordering::SeqCst), again.asr.warms.load(Ordering::SeqCst)), (0, 0), "every word kept: no model, no server");
}

/// A session that names its video reads the words kept for it once: the read that decides whether
/// the speech side starts is the one the session goes on with.
#[tokio::test(start_paused = true)]
async fn a_named_video_reads_its_kept_words_once() {
    let first = Rig::new(FakeFetcher::with_id("vid-a"));
    collect(first.start(synced_lines())).await;
    let path = first.cache.path().join("sync/words/vid-a.json");
    let reads = || cache::LOADED.lock().unwrap().iter().filter(|read| **read == path).count();
    let before = reads();
    let mut again = Rig::new(Arc::new(FakeFetcher { id: Some("vid-a".into()), no_search: true, ..Default::default() }));
    again.video_id = Some("vid-a".into());
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(statuses(&all), vec![SyncStatus::FindingAudio, SyncStatus::Corrected]);
    assert_eq!(reads() - before, 1, "the kept words are read once");
}

/// Review I2: the speech side is stopped when the session ends before it is ready.
#[tokio::test(start_paused = true)]
async fn an_early_end_stops_the_speech_side() {
    let gate = Arc::new(Notify::new());
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), fail_download: true, gate: Some(gate.clone()), ..Default::default() });
    let mut rig = Rig::new(fetcher);
    Arc::get_mut(&mut rig.asr).unwrap().warm_hold = Some(Hold::default());
    let stopped = rig.asr.warm_hold.as_ref().unwrap().arm();
    let rx = rig.start(synced_lines());
    // The server is starting when the download fails.
    within(rig.asr.warm_hold.as_ref().unwrap().started.notified()).await;
    gate.notify_one();
    let all = collect(rx).await;
    assert_eq!(statuses(&all).last(), Some(&unavailable("download")));
    within(stopped).await.expect("the speech server's start was dropped with the session");
    assert_eq!(rig.asr.calls.load(Ordering::SeqCst), 0);
}

/// Review I2 and M1: a speech side that fails ends the session at once, with its reason, without
/// waiting for the audio (the download is dropped, nothing is decoded).
#[tokio::test(start_paused = true)]
async fn a_speech_failure_ends_the_session_without_waiting_for_the_audio() {
    for (error, reason) in [
        (AsrError::Start("the server cannot start".into()), "asr"),
        (AsrError::WindowsRuntimeMissing(vec!["VCRUNTIME140.dll".into()]), "windows-runtime"),
        // The network's, whoever says it: worth trying again.
        (AsrError::Download("the network is gone".into()), "model"),
    ] {
        // The download never ends: only the speech side's failure can end this session.
        let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), hang: Some(Hold::default()), ..Default::default() });
        let mut rig = Rig::new(fetcher);
        rig.fail_decode = true; // a decode would end in `decode`: it must never run
        *rig.asr.warm_error.lock().unwrap() = Some(error);
        let all = statuses(&collect(rig.start(synced_lines())).await);
        assert_eq!(all.first(), Some(&SyncStatus::FindingAudio), "{reason}");
        assert_eq!(all.last(), Some(&unavailable(reason)), "{reason}");
        assert!(all.iter().all(|s| matches!(s, SyncStatus::FindingAudio | SyncStatus::DownloadingAudio | SyncStatus::Unavailable { .. })), "{reason}: {all:?}");
        assert!(rig.fetcher.downloads() <= 1, "{reason}");
        assert_eq!(rig.tmp_entries(), 0, "{reason}: the dropped download's directory is gone");
    }
    // The model's own failure is `model`, as soon as it is known.
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), hang: Some(Hold::default()), ..Default::default() });
    let mut rig = Rig::new(fetcher);
    rig.fail_model = true;
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&unavailable("model")));
    assert_eq!(rig.asr.warms.load(Ordering::SeqCst), 0, "no server without its model");
}

/// A full disk has a word of its own, wherever it is met: before the model, as the engine is unpacked, or as the song comes.
#[tokio::test(start_paused = true)]
async fn a_disk_with_no_room_says_so() {
    let full = || AsrError::Io(std::io::ErrorKind::StorageFull.into());
    let known: fn() -> AsrError = || AsrError::NoSpace { name: "model.gguf".into(), need: 1_104_000_000, free: 200_000_000 };
    for error in [known, full] {
        let mut rig = Rig::new(FakeFetcher::with_id("vid-a"));
        rig.fail_install = Some(error);
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(statuses(&all).last(), Some(&unavailable("no-space")), "{}", error());
    }
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    *rig.asr.warm_error.lock().unwrap() = Some(full());
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&unavailable("no-space")));
    for error in [FetchError::Io(std::io::ErrorKind::StorageFull.into()), FetchError::Provision(known())] {
        assert_eq!(download_failed(&error).step, "no-space", "{error}");
    }
    assert_eq!(download_failed(&FetchError::Provision(AsrError::Download("offline".into()))).step, "download");
}

/// Its download is worth trying again. What is wrong once it came would be again, after another 504 MB.
#[tokio::test(start_paused = true)]
async fn a_model_that_came_and_is_not_kept_is_no_failed_download() {
    let errors: [fn() -> AsrError; 5] = [
        || AsrError::Io(std::io::Error::other("the folder is read-only")),
        || AsrError::Checksum { name: "model.gguf".into(), expected: "a".into(), actual: "b".into() },
        || AsrError::Archive("crispasr.tar.gz".into()),
        || AsrError::NoMacBinary(None),
        || AsrError::Unsupported("this machine".into()),
    ];
    for error in errors {
        let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), hang: Some(Hold::default()), ..Default::default() });
        let mut rig = Rig::new(fetcher);
        rig.fail_install = Some(error);
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(statuses(&all).last(), Some(&unavailable("install")), "{}", error());
    }
}

#[test]
fn status_json_matches_the_contract() {
    let json = |s: SyncStatus| serde_json::to_value(s).unwrap();
    assert_eq!(json(SyncStatus::FindingAudio), serde_json::json!({"status": "finding-audio"}));
    assert_eq!(json(SyncStatus::DownloadingAudio), serde_json::json!({"status": "downloading-audio"}));
    assert_eq!(json(SyncStatus::Preparing { percent: 42 }), serde_json::json!({"status": "preparing", "percent": 42}));
    assert_eq!(json(SyncStatus::Transcribing), serde_json::json!({"status": "transcribing"}));
    assert_eq!(json(SyncStatus::Corrected), serde_json::json!({"status": "corrected"}));
    assert_eq!(json(unavailable("language")), serde_json::json!({"status": "unavailable", "reason": "language"}));
}

/// All the audio of a track of `end` ms.
fn all_of(end: u64) -> Available {
    Available { have: Coverage::from_spans(&[(0, end)]), end: Some(end), more: false }
}

#[test]
fn chunks_follow_the_playhead_then_wrap() {
    let mut c = Coverage::default();
    assert_eq!(c.next_chunk(&all_of(100_000), Some(30_000), None), Some((28_000, 43_000)));
    c.add(28_000, 43_000);
    // Inside the covered part: ahead of the last chunk, 2 s of overlap.
    assert_eq!(c.next_chunk(&all_of(100_000), Some(31_000), Some(43_000)), Some((41_000, 56_000)));
    c.add(41_000, 56_000);
    c.add(54_000, 69_000);
    c.add(67_000, 82_000);
    c.add(80_000, 95_000);
    c.add(93_000, 100_000);
    // At the end: from 0, stopping 2 s into what is covered.
    assert_eq!(c.next_chunk(&all_of(100_000), Some(99_000), Some(100_000)), Some((0, 15_000)));
    c.add(0, 15_000);
    assert_eq!(c.next_chunk(&all_of(100_000), Some(99_000), Some(15_000)), Some((13_000, 28_000)));
    c.add(13_000, 28_000);
    assert_eq!(c.next_chunk(&all_of(100_000), Some(99_000), Some(28_000)), None);
    // A playhead past the end, or unknown, does not move anything.
    let c = Coverage::default();
    assert_eq!(c.next_chunk(&all_of(100_000), Some(120_000), None), Some((0, 15_000)));
    assert_eq!(c.next_chunk(&all_of(100_000), None, None), Some((0, 15_000)));
}

#[test]
fn a_first_chunk_inside_what_is_covered_goes_ahead_of_the_playhead() {
    // A resumed session: the playhead is in what an earlier session heard.
    let c = Coverage::from_spans(&[(10_000, 20_000), (50_000, 80_000)]);
    assert_eq!(c.next_chunk(&all_of(200_000), Some(60_000), None), Some((78_000, 93_000)));
    // Nothing left ahead of it: from the start.
    let c = Coverage::from_spans(&[(10_000, 20_000), (50_000, 200_000)]);
    assert_eq!(c.next_chunk(&all_of(200_000), Some(60_000), None), Some((0, 12_000)));
    // No playhead: from the start.
    let c = Coverage::from_spans(&[(50_000, 80_000)]);
    assert_eq!(c.next_chunk(&all_of(200_000), None, None), Some((0, 15_000)));
}

#[test]
fn merge_keeps_the_words_outside_the_new_chunk() {
    let w = |t: u64| Word { text: t.to_string(), start_ms: t, end_ms: t + 100 };
    let mut c = Coverage::default();
    c.add(58_000, 100_000);
    let existing = vec![w(59_000), w(60_500), w(70_000)];
    // A back-fill chunk ending 2 s into the covered span owns only up to the middle of the overlap.
    let merged = c.merge(&existing, 45_000, 60_000, vec![w(50_000), w(58_500), w(59_200)]);
    let starts: Vec<u64> = merged.iter().map(|w| w.start_ms).collect();
    assert_eq!(starts, vec![50_000, 58_500, 59_000, 60_500, 70_000]);
}

/// The wall-time guard of `within`: a hang inside `spawn_blocking` work holds the paused clock
/// still, and fails the test instead of hanging it.
#[tokio::test(start_paused = true)]
#[should_panic(expected = "wall time")]
async fn a_hang_in_blocking_work_fails_the_test() {
    // Blocks until `_release` drops, which only the guard's panic causes: no race with the guard.
    let (_release, released) = std::sync::mpsc::channel::<()>();
    let blocked = tokio::task::spawn_blocking(move || {
        let _ = released.recv();
    });
    within_wall(Duration::from_millis(200), blocked).await.unwrap();
}

/// What the session logs, as text. One subscriber for the whole test binary, set once: a
/// subscriber per test (`set_default`) races with the other tests over each callsite's cached
/// interest. Each line carries its thread's name, and a `#[tokio::test]` runs its session on the
/// test's own thread, named after the test.
struct Logged;

static LOG: std::sync::OnceLock<Arc<Mutex<Vec<u8>>>> = std::sync::OnceLock::new();

impl Logged {
    fn capture() -> Self {
        LOG.get_or_init(|| {
            let buffer = Arc::new(Mutex::new(Vec::new()));
            let writer = buffer.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_max_level(tracing::Level::INFO)
                .with_ansi(false)
                .with_thread_names(true)
                .with_writer(move || LoggedWriter(writer.clone()))
                .finish();
            tracing::subscriber::set_global_default(subscriber).expect("the only subscriber of the session tests");
            buffer
        });
        Logged
    }

    /// This test's lines with `message`.
    fn lines(&self, message: &str) -> Vec<String> {
        let thread = std::thread::current().name().expect("a test thread has a name").to_string();
        let text = String::from_utf8_lossy(&LOG.get().expect("captured").lock().unwrap()).into_owned();
        text.lines().filter(|line| line.contains(&thread) && line.contains(message)).map(String::from).collect()
    }
}

struct LoggedWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LoggedWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn the_audio_steps_and_each_chunk_are_logged_with_their_times() {
    let logged = Logged::capture();
    let rig = Rig::new(FakeFetcher::with_id("vid-a"));
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
    let downloaded = logged.lines("sync audio downloaded");
    assert_eq!(downloaded.len(), 1, "{downloaded:?}");
    assert!(downloaded[0].contains("video_id=\"vid-a\"") && downloaded[0].contains(" ms="), "{downloaded:?}");
    let decoded = logged.lines("sync audio decoded");
    assert_eq!(decoded.len(), 1, "{decoded:?}");
    assert!(decoded[0].contains(" ms=") && decoded[0].contains(" audio_ms="), "{decoded:?}");
    let chunks = logged.lines("sync chunk transcribed");
    assert_eq!(chunks.len(), rig.asr.calls.load(Ordering::SeqCst), "one line per chunk sent to the speech server");
    assert!(chunks.iter().all(|line| line.contains(" start=") && line.contains(" end=") && line.contains(" ms=")), "{chunks:?}");
    let total = logged.lines("sync chunks done");
    assert_eq!(total.len(), 1, "{total:?}");
    assert!(total[0].contains(&format!(" sent={}", chunks.len())), "{total:?}");
}

#[tokio::test(start_paused = true)]
async fn a_failed_step_logs_its_error_text() {
    let logged = Logged::capture();
    let fetcher = Arc::new(FakeFetcher { id: Some("vid-a".into()), fail_download: true, ..Default::default() });
    let all = collect(Rig::new(fetcher).start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&unavailable("download")));
    let failed = logged.lines("sync unavailable");
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].contains("WARN") && failed[0].contains("step=\"download\"") && failed[0].contains("download failed"), "{failed:?}");
}
