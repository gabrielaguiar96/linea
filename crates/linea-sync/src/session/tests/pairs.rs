//! Real songs: the times a session ends with when the audio came in parts, against the whole file.
//! The songs are not in this repository (lyrics, words, audio), so this runs by hand:
//!
//! ```sh
//! LINEA_PAIRS_DIR=<dir> LINEA_PAIRS_OUT=<file> cargo test -p linea-sync --lib -- --ignored pairs
//! ```
//!
//! `<dir>` has a `<name>.json` for each song: `lrc` (or `lines`, each `text` and `ms`), `duration_ms`,
//! the `words` a speech server heard in it (`text`, `start_ms`, `end_ms`) and where it is `quiet`; and,
//! with real audio, `<name>.wav` (16 kHz mono). The speech server is a fake that gives those words, less
//! the ones a chunk cuts. Everything a session did goes to `<file>`, to compare two versions.

use serde_json::{json, Value};

use super::*;
use crate::fakes::fake_page::{part, FakePage, Step, Webm};

/// What a chunk's edge spoils: a word this near to one is not heard in that chunk.
const EDGE_MS: u64 = 200;
/// The speech server's time for a chunk.
const HEARD_IN: Duration = Duration::from_millis(400);

struct Pair {
    name: String,
    lines: Vec<LyricLine>,
    words: Vec<Word>,
    webm: Webm,
    end_s: u64,
}

fn pair(path: &Path) -> Pair {
    let json: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let text = |v: &Value| v["text"].as_str().unwrap().to_string();
    let ms = |v: &Value| v.as_u64().unwrap();
    let list = |key: &str| json[key].as_array().cloned().unwrap_or_default();
    let line = |(i, l): (usize, &Value)| LyricLine { id: format!("l{i}"), text: text(l), timestamp_ms: l["ms"].as_u64() };
    let lines = match json["lrc"].as_str() {
        Some(lrc) => linea_core::lyrics::parse_lrc_lines(lrc).into_iter().map(|l| LyricLine { id: l.id, text: l.text, timestamp_ms: l.timestamp_ms }).collect(),
        None => list("lines").iter().enumerate().map(line).collect(),
    };
    let words = list("words").iter().map(|w| Word { text: text(w), start_ms: ms(&w["start_ms"]), end_ms: ms(&w["end_ms"]) }).collect();
    let quiet: Vec<(u64, u64)> = list("quiet").iter().map(|q| (ms(&q[0]), ms(&q[1]))).collect();
    let sound = match std::fs::read(path.with_extension("wav")) {
        Ok(wav) => {
            let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
            wav[data..].as_chunks::<2>().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0).collect()
        }
        Err(_) => made_up(ms(&json["duration_ms"]), &quiet),
    };
    let end_s = (sound.len() as u64).div_ceil(SAMPLE_RATE);
    Pair { name: path.file_stem().unwrap().to_string_lossy().into(), lines, words, webm: Webm::encode(&sound, 10_000), end_s }
}

/// A sound that never repeats, and none where it is `quiet`.
fn made_up(duration_ms: u64, quiet: &[(u64, u64)]) -> Vec<f32> {
    let (mut seed, mut phase, mut hz) = (7u32, 0f32, 0f32);
    (0..duration_ms * SAMPLE_RATE / 1000)
        .map(|n| {
            if n % (SAMPLE_RATE / 4) == 0 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                hz = 150.0 + (seed >> 16) as f32 % 1_500.0;
            }
            phase = (phase + hz / SAMPLE_RATE as f32).fract();
            let ms = n * 1000 / SAMPLE_RATE;
            if quiet.iter().any(|&(s, e)| (s..e).contains(&ms)) { 0.0 } else { 0.2 * (phase * std::f32::consts::TAU).sin() }
        })
        .collect()
}

struct Kept {
    words: Vec<Word>,
    chunk: Mutex<(u64, u64)>,
}

#[async_trait::async_trait]
impl Transcriber for Kept {
    async fn warm(&self) -> Result<(), AsrError> {
        Ok(())
    }

    async fn transcribe(&self, _: Vec<u8>, _: &str) -> Result<Vec<Word>, AsrError> {
        let (start, end) = *self.chunk.lock().unwrap();
        tokio::time::sleep(HEARD_IN).await;
        let whole = |w: &&Word| (start == 0 || w.start_ms >= start + EDGE_MS) && w.end_ms + EDGE_MS <= end;
        Ok(self.words.iter().filter(whole).map(|w| Word { text: w.text.clone(), start_ms: w.start_ms - start, end_ms: w.end_ms - start }).collect())
    }
}

/// The whole file, `after` seconds; `None`: refused.
struct Whole {
    file: Vec<u8>,
    after: Option<f64>,
}

#[async_trait::async_trait]
impl AudioFetcher for Whole {
    async fn find(&self, _: SourceKind, _: &str, _: &str, _: u64) -> Result<Option<String>, FetchError> {
        unreachable!("the player names its video")
    }

    fn known(&self, id: &str) -> Result<Option<String>, FetchError> {
        Ok(Some(id.into()))
    }

    async fn paused(&self) -> bool {
        false
    }

    async fn download(&self, _: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let after = self.after.ok_or(FetchError::Robot)?;
        tokio::time::sleep(Duration::from_secs_f64(after)).await;
        let path = dir.join("vid-a.webm");
        std::fs::write(&path, &self.file)?;
        Ok(path)
    }
}

/// One session: the audio it has and where the song is.
struct Case {
    page: Option<Vec<Step>>,
    download: Option<f64>,
    playhead: u64,
    moves: bool,
}

async fn session(pair: &Pair, case: Case, cache: &Path) -> Value {
    let asr = Arc::new(Kept { words: pair.words.clone(), chunk: Mutex::new((0, 0)) });
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let (sent, hearing, began) = (chunks.clone(), asr.clone(), tokio::time::Instant::now());
    let hooks = Hooks {
        decode: Arc::new(|path: &Path| decode(path)),
        prepare: Arc::new(|_| Box::pin(async { Ok(()) })),
        on_chunk: Arc::new(move |start, end| {
            sent.lock().unwrap().push((start, end));
            *hearing.chunk.lock().unwrap() = (start, end);
        }),
        runtime: Arc::new(|| Ok(())),
        accelerator: Accelerator::default(),
    };
    let playhead = move || Some(case.playhead + if case.moves { began.elapsed().as_millis() as u64 } else { 0 });
    let request = SyncRequest { duration_ms: pair.end_s * 1000, video_id: Some("vid-a".into()), ..request(pair.lines.clone()) };
    let fetcher = Arc::new(Whole { file: pair.webm.file(), after: case.download });
    let page: Arc<dyn PageAudio> = match case.page {
        Some(steps) => Arc::new(FakePage::new("vid-a", steps, false)),
        None => Arc::new(NoPage),
    };
    let mut rx = run_with(request, Arc::new(playhead), fetcher, page, asr, cache.to_path_buf(), hooks);
    let (mut last, mut first_ms, mut ended) = (Value::Null, Value::Null, Vec::new());
    while let Some(update) = rx.recv().await {
        match update {
            SyncUpdate::Times(times) => {
                first_ms = if last.is_null() { json!(began.elapsed().as_millis() as u64) } else { first_ms };
                last = json!(times);
            }
            SyncUpdate::Status(status) => ended.push(json!(status)["status"].clone()),
        }
    }
    // Nothing is kept of a page that never had all of it.
    let heard = cache::load(&cache::words_file(cache, "vid-a").unwrap(), IN_ENGLISH).unwrap_or_default();
    let chunks = chunks.lock().unwrap().clone();
    json!({ "times": last, "first_ms": first_ms, "statuses": ended, "chunks": chunks, "quiet": heard.quiet, "duration_ms": heard.duration_ms,
        "words": heard.words.iter().map(|w| (w.text.clone(), w.start_ms)).collect::<Vec<_>>() })
}

/// `bytes` cut anywhere, as `(after, pieces)`.
fn cut(stream: u32, bytes: &[u8], after: f64, seed: &mut u32) -> Vec<Step> {
    let (mut steps, mut rest) = (Vec::new(), bytes);
    while !rest.is_empty() {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let size = [700, 9_000, 60_000, 200_000][(*seed >> 13) as usize % 4] + (*seed >> 20) as usize;
        let (piece, more) = rest.split_at(size.min(rest.len()));
        steps.extend(part("vid-a", stream, piece, if steps.is_empty() { after } else { 0.0 }));
        rest = more;
    }
    steps
}

/// The page's loads: `(stream, after, from, to)`, in seconds; a new stream begins with its start.
fn loads(pair: &Pair, loads: &[(u32, f64, u64, u64)]) -> Option<Vec<Step>> {
    let (mut seed, mut stream) = (pair.end_s as u32, 0);
    let mut steps = Vec::new();
    for &(of, after, from, to) in loads {
        let start = if of == stream { Vec::new() } else { pair.webm.start.clone() };
        stream = of;
        steps.extend(cut(of, &[start, pair.webm.between(from * 1000, to * 1000)].concat(), after, &mut seed));
    }
    Some(steps)
}

async fn sessions(pair: &Pair) -> Value {
    let end = pair.end_s;
    let mut out = serde_json::Map::new();
    let still = |page, download, playhead| Case { page, download, playhead, moves: false };
    let cases = [
        ("whole", still(None, Some(3.0), 0)),
        ("whole-60", still(None, Some(3.0), 60_000)),
        ("whole-30", still(None, Some(3.0), 30_000)),
        ("whole-95", still(None, Some(3.0), 95_000)),
        ("whole-121", still(None, Some(3.0), 121_000)),
        // As a page loads: ahead of the song, a little more at a time, no download.
        ("ahead", still(loads(pair, &(0..=end / 10).map(|n| (1, if n < 3 { 0.0 } else { 2.0 }, n * 10, n * 10 + 10)).collect::<Vec<_>>()), None, 0)),
        // The page's first 50 s, then the download.
        ("then-download", still(loads(pair, &[(1, 0.0, 0, 50)]), Some(3.0), 0)),
        // The same audio over and over, in new streams.
        ("repeats", still(loads(pair, &[(1, 0.0, 0, 40), (2, 0.5, 0, 60), (3, 0.5, 30, 100), (4, 1.0, 80, end + 1)]), None, 0)),
        // From the middle, then back to the start.
        ("middle", still(loads(pair, &[(1, 0.0, 60, end + 1), (1, 1.0, 0, 60)]), None, 60_000)),
        // Seeks leave holes, which the download fills.
        ("holes", still(loads(pair, &[(1, 0.0, 0, 40), (1, 0.1, 80, 130), (1, 0.1, 170, 200)]), Some(6.0), 0)),
        ("whole-moving", Case { page: None, download: Some(3.0), playhead: 0, moves: true }),
        ("moving", Case { page: loads(pair, &(0..=end / 10).map(|n| (1, if n < 3 { 0.1 } else { 5.0 }, n * 10, n * 10 + 10)).collect::<Vec<_>>()), download: Some(3.0), playhead: 0, moves: true }),
    ];
    for (name, case) in cases {
        let cache = tempfile::tempdir().unwrap();
        out.insert(name.into(), session(pair, case, cache.path()).await);
    }
    // Stopped with parts of it heard, then again from what was kept.
    let cache = tempfile::tempdir().unwrap();
    session(pair, still(loads(pair, &[(1, 0.0, 0, 70), (1, 0.1, 120, 150)]), None, 0), cache.path()).await;
    out.insert("resumed".into(), session(pair, still(None, Some(3.0), 0), cache.path()).await);
    json!({ "name": pair.name, "texts": pair.lines.iter().map(|l| l.timestamp_ms).collect::<Vec<_>>(), "sessions": out })
}

#[test]
#[ignore = "real songs, in LINEA_PAIRS_DIR"]
fn pairs() {
    let dir = std::env::var("LINEA_PAIRS_DIR").expect("LINEA_PAIRS_DIR");
    let mut songs: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    songs.sort();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some(song) = songs.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build().unwrap();
                    let result = runtime.block_on(sessions(&pair(song)));
                    done.lock().unwrap().push(result);
                }
            });
        }
    });
    let done = done.into_inner().unwrap();
    assert_eq!(done.len(), songs.len());
    if let Ok(out) = std::env::var("LINEA_PAIRS_OUT") {
        std::fs::write(out, serde_json::to_vec(&done).unwrap()).unwrap();
    }
    for song in &done {
        // The same chunks of the same audio: the same times, whatever the order of the parts.
        for name in ["ahead", "then-download", "repeats"] {
            let (own, whole) = (&song["sessions"][name], &song["sessions"]["whole"]);
            for what in ["chunks", "words", "quiet", "duration_ms", "times"] {
                assert_eq!(own[what], whole[what], "{} {name}: {what}", song["name"]);
            }
        }
    }
}
