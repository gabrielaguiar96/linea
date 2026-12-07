//! One sync session per track (spec 4.4): finds the upload with the same audio, transcribes it in
//! chunks from the playhead, and turns the heard words into line times. The lyrics never wait for
//! it: it only sends updates, and it stops as soon as its receiver is dropped.
//!
//! One session does at most one search, one download and one model provisioning, and never
//! retries: whether a new session ever starts is the caller's decision.

mod coverage;
mod lang;
#[cfg(test)]
mod tests;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

pub use lang::language_of;

use crate::align::{align_unsynced, line_times, word_anchors, LyricLine, Word};
use crate::asr::{ensure_model, AsrError, Transcriber};
use crate::audio::{decode_m4a, is_silent, wav_bytes, AudioError, Pcm16k};
use crate::fetch::{source_kind, AudioFetcher};
use coverage::Coverage;

/// The track to sync. `source` is the media source id (`mediaremote:com.google.Chrome`, ...), which
/// decides the rule that picks the equivalent upload.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRequest {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub lines: Vec<LyricLine>,
}

/// In JSON: `{"status": "finding-audio" | "preparing" | "transcribing" | "corrected" | "unavailable", "percent"?, "reason"?}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum SyncStatus {
    FindingAudio,
    /// The speech model is downloading (first use).
    Preparing { percent: u8 },
    Transcribing,
    /// The first line times were sent; later ones refine them.
    Corrected,
    /// The lyrics keep their own timing. `reason`: `language`, `no-equivalent`, `windows-runtime`,
    /// `no-match` (everything was heard and nothing could be trusted), or the step that failed
    /// (`search`, `download`, `decode`, `model`, `asr`).
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum SyncUpdate {
    Status(SyncStatus),
    /// The time of each line in the audio, same length and order as the request's lines.
    Times(Vec<Option<u64>>),
}

/// Room for every model progress step (they are sent without waiting).
const CHANNEL: usize = 128;
const SAMPLE_RATE: u64 = 16_000;

type Decode = Arc<dyn Fn(&Path) -> Result<Pcm16k, AudioError> + Send + Sync>;
type Progress = Box<dyn Fn(u8) + Send + Sync>;
type Prepared = Pin<Box<dyn Future<Output = Result<(), AsrError>> + Send>>;
type Prepare = Arc<dyn Fn(Progress) -> Prepared + Send + Sync>;

/// What `run` does for real and the tests replace: decoding, model provisioning, and a look at
/// each chunk before it goes to the transcriber.
pub(crate) struct Hooks {
    pub decode: Decode,
    pub prepare: Prepare,
    pub on_chunk: Arc<dyn Fn(u64, u64) + Send + Sync>,
}

/// Starts the session for `request` on the current tokio runtime. `playhead` is read before each
/// chunk. Transcribed words are kept in `<cache>/sync/words/<video id>.json` once the whole track
/// is heard (the key is the upload, not the track: a clip and the studio version differ); the
/// downloaded audio lives in `<cache>/sync/tmp/` only until it is decoded.
pub fn run(
    request: SyncRequest,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
) -> mpsc::Receiver<SyncUpdate> {
    let models = cache.clone();
    let hooks = Hooks {
        decode: Arc::new(|path: &Path| decode_m4a(path)),
        prepare: Arc::new(move |progress: Progress| -> Prepared {
            let cache = models.clone();
            Box::pin(async move { ensure_model(&cache, progress).await.map(drop) })
        }),
        on_chunk: Arc::new(|_, _| {}),
    };
    run_with(request, playhead, fetcher, asr, cache, hooks)
}

pub(crate) fn run_with(
    request: SyncRequest,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
    hooks: Hooks,
) -> mpsc::Receiver<SyncUpdate> {
    let (tx, rx) = mpsc::channel(CHANNEL);
    let unsynced = request.lines.iter().all(|l| l.timestamp_ms.is_none());
    let session = Session { request, unsynced, playhead, fetcher, asr, cache, hooks, tx: tx.clone(), sent: None };
    tokio::spawn(async move {
        // Dropping the session future stops whatever it awaits (yt-dlp, the transcriber) and
        // removes its temporary directory.
        tokio::select! {
            () = tx.closed() => {}
            () = session.drive() => {}
        }
    });
    rx
}

struct Session {
    request: SyncRequest,
    unsynced: bool,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
    hooks: Hooks,
    tx: mpsc::Sender<SyncUpdate>,
    /// The last times sent.
    sent: Option<Vec<Option<u64>>>,
}

/// A failed step: logged, and reported by its short name.
fn failed(step: &'static str, error: &dyn std::fmt::Display) -> String {
    tracing::warn!(step, %error, "sync unavailable");
    step.to_string()
}

fn asr_failed(step: &'static str, error: &AsrError) -> String {
    match error {
        AsrError::WindowsRuntimeMissing(_) => failed("windows-runtime", error),
        _ => failed(step, error),
    }
}

impl Session {
    async fn drive(mut self) {
        if let Err(reason) = self.sync().await {
            self.status(SyncStatus::Unavailable { reason }).await;
        }
    }

    async fn status(&self, status: SyncStatus) {
        let _ = self.tx.send(SyncUpdate::Status(status)).await;
    }

    async fn sync(&mut self) -> Result<(), String> {
        let language = language_of(&self.request.lines).ok_or("language")?;
        self.status(SyncStatus::FindingAudio).await;
        let request = &self.request;
        let kind = source_kind(&request.source);
        let video_id = self
            .fetcher
            .find(kind, &request.title, &request.artist, request.duration_ms)
            .await
            .map_err(|e| failed("search", &e))?
            .ok_or("no-equivalent")?;
        let cached = words_file(&self.cache, &video_id);
        if let Some(words) = cached.as_deref().and_then(read_words) {
            self.update(&words).await;
            return self.finished();
        }

        self.prepare().await?;
        let pcm = self.audio(&video_id).await?;
        self.status(SyncStatus::Transcribing).await;
        let words = self.transcribe(&pcm, language).await?;
        if let Some(path) = cached {
            if let Err(error) = write_words(&path, &words) {
                tracing::warn!(%error, "cannot keep the transcribed words");
            }
        }
        self.finished()
    }

    fn finished(&self) -> Result<(), String> {
        match self.sent {
            Some(_) => Ok(()),
            None => Err("no-match".into()),
        }
    }

    /// The model, downloaded on first use; `Preparing` each time the percent changes.
    async fn prepare(&self) -> Result<(), String> {
        let tx = self.tx.clone();
        let last = Mutex::new(None::<u8>);
        let progress: Progress = Box::new(move |percent| {
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if *last != Some(percent) && tx.try_send(SyncUpdate::Status(SyncStatus::Preparing { percent })).is_ok() {
                *last = Some(percent);
            }
        });
        (self.hooks.prepare)(progress).await.map_err(|e| asr_failed("model", &e))
    }

    /// The audio of `video_id`, downloaded into a directory of this session's own and decoded; the
    /// file and the directory are gone when this returns, or when the session is dropped.
    async fn audio(&self, video_id: &str) -> Result<Pcm16k, String> {
        let parent = self.cache.join("sync").join("tmp");
        let dir = std::fs::create_dir_all(&parent)
            .and_then(|()| tempfile::Builder::new().prefix("session-").tempdir_in(&parent))
            .map_err(|e| failed("download", &e))?;
        let file = self.fetcher.download(video_id, dir.path()).await.map_err(|e| failed("download", &e))?;
        let decode = self.hooks.decode.clone();
        let decoded = tokio::task::spawn_blocking(move || {
            let pcm = decode(&file);
            // No audio cache: the file goes as soon as it is decoded.
            let _ = std::fs::remove_file(&file);
            pcm
        })
        .await
        .map_err(|e| failed("decode", &e))?;
        drop(dir);
        decoded.map_err(|e| failed("decode", &e))
    }

    /// Every chunk the coverage rule hands out, until the whole track is heard. A silent chunk is
    /// covered without the model. An update follows each transcribed chunk.
    async fn transcribe(&mut self, pcm: &Pcm16k, language: &str) -> Result<Vec<Word>, String> {
        let duration = pcm.0.len() as u64 * 1000 / SAMPLE_RATE;
        let mut coverage = Coverage::default();
        let mut words: Vec<Word> = Vec::new();
        let mut last_end = None;
        while let Some((start, end)) = coverage.next_chunk(duration, (self.playhead)(), last_end) {
            if !is_silent(pcm, start, end) {
                (self.hooks.on_chunk)(start, end);
                let heard = self.asr.transcribe(wav_bytes(pcm, start, end), language).await.map_err(|e| asr_failed("asr", &e))?;
                let heard = heard
                    .into_iter()
                    .map(|w| Word { text: w.text, start_ms: w.start_ms + start, end_ms: w.end_ms + start })
                    .collect();
                words = coverage.merge(&words, start, end, heard);
                self.update(&words).await;
            }
            coverage.add(start, end);
            last_end = Some(end);
        }
        Ok(words)
    }

    /// Line times from all the words so far, sent when they changed; the first ones also send
    /// `Corrected`. Synced lyrics move by the trusted sections (`line_times`); unsynced lyrics are
    /// aligned word by word (`align_unsynced`) once at least one line has a time.
    async fn update(&mut self, words: &[Word]) {
        let lines = &self.request.lines;
        let times = if self.unsynced {
            Some(align_unsynced(lines, words)).filter(|t| t.iter().any(Option::is_some))
        } else {
            line_times(lines, &word_anchors(lines, words))
        };
        let Some(times) = times else { return };
        if self.sent.as_ref() == Some(&times) {
            return;
        }
        let first = self.sent.is_none();
        let _ = self.tx.send(SyncUpdate::Times(times.clone())).await;
        self.sent = Some(times);
        if first {
            self.status(SyncStatus::Corrected).await;
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredWord {
    text: String,
    start_ms: u64,
    end_ms: u64,
}

/// `<cache>/sync/words/<id>.json`, for an id that cannot leave that directory.
fn words_file(cache: &Path, video_id: &str) -> Option<PathBuf> {
    let safe = !video_id.is_empty() && video_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then(|| cache.join("sync").join("words").join(format!("{video_id}.json")))
}

fn read_words(path: &Path) -> Option<Vec<Word>> {
    let stored: Vec<StoredWord> = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some(stored.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms, end_ms: w.end_ms }).collect())
}

/// Written to `.part` and renamed, so a reader never sees half a file.
fn write_words(path: &Path, words: &[Word]) -> std::io::Result<()> {
    let stored: Vec<StoredWord> =
        words.iter().map(|w| StoredWord { text: w.text.clone(), start_ms: w.start_ms, end_ms: w.end_ms }).collect();
    let json = serde_json::to_vec(&stored).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("json.part");
    std::fs::write(&part, json)?;
    std::fs::rename(&part, path)
}
