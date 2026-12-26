//! One sync session per track (spec 4.4): finds the upload with the same audio (or, when the player
//! names its video, takes that one without a search), transcribes it in chunks from the playhead,
//! and turns the heard words into line times. The lyrics never wait for it: it only sends updates,
//! and it stops as soon as its receiver is dropped.
//!
//! The audio comes from two suppliers at once (`supply`): the download, and, for a video that plays in
//! Linea's own player, the page that plays it ([`PageAudio`]). A chunk is transcribed as soon as its
//! audio is there, whoever brought it.
//!
//! One session does at most one search, one download and one model provisioning, and never
//! retries: whether a new session ever starts is the caller's decision. What a session heard is
//! kept per upload, chunk by chunk, once its audio is known to be the song's, so the next session for
//! the same video only transcribes what is left.

mod cache;
mod coverage;
mod lang;
mod supply;
#[cfg(test)]
mod tests;
mod track;

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use linea_runtime::Accelerator;
use serde::Serialize;
use tokio::sync::{mpsc, watch};

pub use lang::language_of;

use crate::align::{align_unsynced, line_times, word_anchors, HeardAudio, LyricLine, Word};
use crate::asr::provision::MODEL_SHA256;
use crate::asr::{check_windows_runtime, ensure_model, AsrError, Transcriber};
use crate::audio::{add_levels, decode, is_silent, wav_bytes, AudioError, Levels, Pcm16k};
use crate::fetch::{source_kind, AudioFetcher, FetchError};
use crate::page::PageAudio;
use crate::timeline;
use cache::{Heard, Hearing};
use coverage::{Available, Coverage};
use supply::{Download, Failure, Supply};

/// How many steps are taken at most to read what the page gave already before a chunk is chosen: 16 pieces,
/// a step to take each and one to decode it. That is minutes of audio, in less time than a chunk is heard.
const READ_FIRST: usize = 32;

/// The track to sync. `source` is the media source id (`mediaremote:com.google.Chrome`, ...), which
/// decides the rule that picks the equivalent upload.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRequest {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub lines: Vec<LyricLine>,
    /// The YouTube video playing, when the source knows it: its audio is the one synced
    /// ([`AudioFetcher::known`]), and no equivalent upload is searched.
    pub video_id: Option<String>,
    /// When the track was detected: each step is logged in ms since then (`at_ms`).
    pub detected_at: std::time::Instant,
}

/// In JSON: `{"status": "finding-audio" | "downloading-audio" | "preparing" | "transcribing" | "corrected" | "unavailable", "percent"?, "reason"?}`.
///
/// Order: `FindingAudio`, then `DownloadingAudio`, then `Preparing` (only when the model still
/// downloads once the first chunk's audio is there: each new percent), then `Transcribing`, then
/// `Corrected` with the first `Times`. The one rule for the step shown: the audio's steps until there is
/// audio for a chunk, then the model's percent while it is not ready, then listening. The model and the
/// speech server start as soon as the session knows it will transcribe (the upload found, its
/// words not all kept), beside the download and the decode, but only the session sends statuses.
/// `Corrected` is final: once it was sent the session sends no other status, only more `Times`; a
/// step that fails after it is logged and the session ends with the times already sent. A session
/// resumed from kept words can send `Corrected` right after `FindingAudio`. `Unavailable` ends a
/// session that never sent `Times`; for `language`, `too-long` and `windows-runtime` it is the only
/// status. So the last status of a session is `Corrected` when it sent `Times`, else
/// `Unavailable`, and nothing follows it.
///
/// `Corrected` means the shown lyrics are synced from then on: a `Times` is only sent when the
/// lyrics can be shown with it (see [`SyncUpdate::Times`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum SyncStatus {
    FindingAudio,
    /// The audio of the upload found is on its way: downloading and decoding, or loading in the page that
    /// plays it.
    DownloadingAudio,
    /// There is audio to hear and the speech model is still downloading (first use).
    Preparing { percent: u8 },
    Transcribing,
    /// The first line times were sent; later ones refine them. No other status follows.
    Corrected,
    /// The lyrics keep their own timing; the session has ended without sending `Times`. `reason`:
    /// - `language`: the lyrics are not in one of the model's 14 languages;
    /// - `too-long`: the track is longer than 20 minutes;
    /// - `no-equivalent`: no upload carries the same audio, or the fetcher has no audio for the
    ///   request's video;
    /// - `no-match`: the whole track was heard and no section of the lyrics could be trusted, or,
    ///   for lyrics without timing, fewer than half of their lines could be timed;
    /// - `robot`: YouTube takes this network for a robot and gives no audio ([`FetchError::Robot`]);
    ///   for 30 minutes the next sessions end with it before any download, unless the page gives audio;
    /// - `windows-runtime`: Windows lacks the runtime DLLs of the speech server;
    /// - the step that failed: `search` (also a request's video id the fetcher refuses), `download`,
    ///   `decode`, `model`, `asr` (`asr` also when no line could be timed and some chunks were lost
    ///   to the speech server).
    Unavailable { reason: String },
}

/// What a session sends, in the order documented on `SyncStatus`: the first `Times` is followed by
/// `Status(Corrected)`, and after that only more `Times` come.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncUpdate {
    Status(SyncStatus),
    /// The time of each line in the audio, same length and order as the request's lines: the whole
    /// current answer. Each one is meant to be shown as synced lyrics: for lyrics without timing it
    /// is sent only when at least half of the lines have a time; one that would time fewer is not
    /// sent, and the last one sent stays. The receiver shows every `Times` as synced lyrics.
    Times(Vec<Option<u64>>),
}

/// Room for the updates the receiver has not read yet.
const CHANNEL: usize = 128;
const SAMPLE_RATE: u64 = 16_000;
/// The chunks that have the machine to themselves while a song has no times from its audio: nearly always the first one gives
/// them. Of a song whose audio never does, the translation waits for these and no more.
const ALONE: u32 = 3;
/// Longer tracks are not synced: a 1 h track would hold ~0.9 GB of PCM at once.
const MAX_DURATION_MS: u64 = 20 * 60 * 1000;

type Decode = Arc<dyn Fn(&Path) -> Result<Pcm16k, AudioError> + Send + Sync>;
type Progress = Box<dyn Fn(u8) + Send + Sync>;
type Prepared = Pin<Box<dyn Future<Output = Result<(), AsrError>> + Send>>;
type Prepare = Arc<dyn Fn(Progress) -> Prepared + Send + Sync>;

/// What `run` does for real and the tests replace: decoding, model provisioning, a look at each
/// chunk before it goes to the transcriber, and the check that the speech server can run here.
pub(crate) struct Hooks {
    pub decode: Decode,
    pub prepare: Prepare,
    pub on_chunk: Arc<dyn Fn(u64, u64) + Send + Sync>,
    pub runtime: Arc<dyn Fn() -> Result<(), AsrError> + Send + Sync>,
    /// The speech server's.
    pub accelerator: Accelerator,
}

/// Starts the session for `request` on the current tokio runtime. `playhead` is read before each
/// chunk. What was heard is kept in `<cache>/sync/words/<video id>.json` after every chunk (the key
/// is the upload, not the track: a clip and the studio version differ). The downloaded audio lives
/// in `<cache>/sync/tmp/` only until it is decoded; the page's is never on disk.
pub fn run(
    request: SyncRequest,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    page: Arc<dyn PageAudio>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
) -> mpsc::Receiver<SyncUpdate> {
    let models = cache.clone();
    let hooks = Hooks {
        decode: Arc::new(|path: &Path| decode(path)),
        prepare: Arc::new(move |progress: Progress| -> Prepared {
            let cache = models.clone();
            Box::pin(async move { ensure_model(&cache, progress).await.map(drop) })
        }),
        on_chunk: Arc::new(|_, _| {}),
        runtime: Arc::new(check_windows_runtime),
        accelerator: Accelerator::global().clone(),
    };
    run_with(request, playhead, fetcher, page, asr, cache, hooks)
}

pub(crate) fn run_with(
    request: SyncRequest,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    page: Arc<dyn PageAudio>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
    hooks: Hooks,
) -> mpsc::Receiver<SyncUpdate> {
    let (tx, rx) = mpsc::channel(CHANNEL);
    let unsynced = request.lines.iter().all(|l| l.timestamp_ms.is_none());
    let detected_at = request.detected_at;
    let session = Session { request, unsynced, playhead, fetcher, page, asr, cache, hooks, tx: tx.clone(), sent: None, astray: false, lost: false, hearing: None };
    tokio::spawn(timeline::scope(detected_at, async move {
        // Dropping the session future stops whatever it awaits (yt-dlp, the page, the transcriber,
        // the speech side) and removes its temporary directory.
        tokio::select! {
            () = tx.closed() => {}
            () = session.drive() => {}
        }
    }));
    rx
}

struct Session {
    request: SyncRequest,
    unsynced: bool,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    fetcher: Arc<dyn AudioFetcher>,
    page: Arc<dyn PageAudio>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
    hooks: Hooks,
    tx: mpsc::Sender<SyncUpdate>,
    /// The last times sent.
    sent: Option<Vec<Option<u64>>>,
    /// The last times sent came from audio in the wrong place: no line stays where they put it.
    astray: bool,
    /// A chunk was lost to the speech server in this session.
    lost: bool,
    /// What this session hears with; none until its language is known.
    hearing: Option<Hearing>,
}

/// The speech side of a session ([`Session::start_speech`]): the model and the speech server, on a
/// task of their own that never sends an update (only the session does, so nothing can follow its
/// last status). Dropped, it stops.
struct Speech {
    /// `None` once it is ready.
    task: Option<tokio::task::JoinHandle<Result<(), String>>>,
    /// The model's download percent, while it downloads.
    percent: watch::Receiver<Option<u8>>,
}

impl Speech {
    /// `step`, with the speech side running beside it: a speech failure ends the step at once (it is
    /// dropped, and its error is the session's reason); the speech side getting ready meanwhile is
    /// kept, and the step goes on.
    async fn beside<T>(&mut self, step: impl Future<Output = Result<T, String>>) -> Result<T, String> {
        tokio::pin!(step);
        loop {
            let Some(task) = self.task.as_mut() else { return step.await };
            tokio::select! {
                out = &mut step => return out,
                done = task => {
                    self.task = None;
                    done.map_err(|e| failed("asr", &e))??;
                }
            }
        }
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

/// Whether lyrics without timing can be shown synced with these times: at least half of their
/// lines have one. This is the one place of that rule; the app shows every `Times` as synced.
fn shown_synced(times: &[Option<u64>]) -> bool {
    let timed = times.iter().filter(|t| t.is_some()).count();
    timed > 0 && timed * 2 >= times.len()
}

/// A failed step: logged, and reported by its short name.
fn failed(step: &'static str, error: &dyn std::fmt::Display) -> String {
    tracing::warn!(at_ms = crate::timeline::at_ms(), step, %error, "sync unavailable");
    step.to_string()
}

fn asr_failed(step: &'static str, error: &AsrError) -> String {
    match error {
        AsrError::WindowsRuntimeMissing(_) => failed("windows-runtime", error),
        _ => failed(step, error),
    }
}

fn download_failed(error: &FetchError) -> Failure {
    Failure { step: if matches!(error, FetchError::Robot) { "robot" } else { "download" }, error: error.to_string() }
}

/// `f` on tokio's blocking pool: file I/O stays off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> std::io::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(std::io::Error::other)?
}

impl Session {
    /// After `Corrected` a failure is only logged: the lyrics keep the times already sent.
    async fn drive(mut self) {
        match self.sync().await {
            Err(reason) if self.sent.is_some() => tracing::warn!(at_ms = self.at_ms(), reason, "sync stopped after its correction"),
            Err(reason) => self.status(SyncStatus::Unavailable { reason }).await,
            Ok(()) => {}
        }
    }

    async fn status(&self, status: SyncStatus) {
        tracing::info!(at_ms = self.at_ms(), ?status, "sync status");
        let _ = self.tx.send(SyncUpdate::Status(status)).await;
    }

    async fn sync(&mut self) -> Result<(), String> {
        let sync = self.cache.join("sync");
        let _ = blocking(move || {
            cache::sweep_stale(&sync, std::time::SystemTime::now());
            Ok(())
        })
        .await;
        let language = language_of(&self.request.lines).ok_or("language")?;
        self.hearing = Some(Hearing { model: MODEL_SHA256, language });
        if self.request.duration_ms > MAX_DURATION_MS {
            return Err("too-long".into());
        }
        // Before any download: a Windows that cannot run the speech server needs none of them.
        (self.hooks.runtime)().map_err(|e| asr_failed("asr", &e))?;
        self.status(SyncStatus::FindingAudio).await;
        // The speech side starts as soon as the session may transcribe (`start_speech`): with the
        // search, when it has to search; once the words kept are known to be incomplete, when the
        // player names its video. It is dropped (stopped) the moment the session knows it will not
        // transcribe: no equivalent, or every word already kept. With the downloads paused and no page
        // there is no audio to transcribe: it never starts, and only the words kept can still time the
        // lyrics.
        let paused = self.fetcher.paused().await;
        let request = &self.request;
        // The player names its video: its kept words are read once, here, and go on with the session
        // when `known` takes that same id.
        let mut page = None;
        let (found, mut speech, started, named) = match &request.video_id {
            // The player names its video: that is the audio, with no search.
            Some(id) => {
                let heard = self.heard(id).await;
                // Listened to from here on, beside the download.
                page = (!heard.complete()).then(|| self.page.listen(id)).flatten();
                let speech = ((!paused || page.is_some()) && !heard.complete()).then(|| self.start_speech());
                let started = std::time::Instant::now();
                (self.fetcher.known(id), speech, started, Some((id.clone(), heard)))
            }
            // A search: the speech side runs beside it, and a speech failure during the search ends
            // the session at once.
            None => {
                let mut speech = (!paused).then(|| self.start_speech());
                let started = std::time::Instant::now();
                let find = async { Ok(self.fetcher.find(source_kind(&request.source), &request.title, &request.artist, request.duration_ms).await) };
                let found = match &mut speech {
                    Some(speech) => speech.beside(find).await?,
                    None => find.await?,
                };
                (found, speech, started, None)
            }
        };
        tracing::info!(
            at_ms = self.at_ms(),
            ms = started.elapsed().as_millis() as u64,
            searched = request.video_id.is_none(),
            found = ?found.as_ref().ok().cloned().flatten(),
            "sync equivalent found"
        );
        // Nothing to download for the video the page plays: the page is the only supplier.
        let found = found.map_err(|e| failed("search", &e))?;
        let downloads = found.is_some();
        let video_id = found.or_else(|| page.as_ref().and(self.request.video_id.clone())).ok_or("no-equivalent")?;

        let file = cache::words_file(&self.cache, &video_id);
        let mut heard = match named {
            Some((id, heard)) if id == video_id => heard,
            _ => self.heard(&video_id).await,
        };
        if !heard.words.is_empty() {
            self.update(&heard).await;
        }
        if heard.complete() {
            // Nothing to hear: the speech side, if it started, stops here.
            drop(speech.take());
        } else if paused && page.is_none() {
            let Failure { step, error } = download_failed(&FetchError::Robot);
            return Err(failed(step, &error));
        } else {
            let mut speech = speech.take().unwrap_or_else(|| self.start_speech());
            if self.sent.is_none() {
                self.status(SyncStatus::DownloadingAudio).await;
            }
            let download = match downloads && !paused {
                // The directory is made before anything can drop the download, never left half made.
                true => Some(self.download(&video_id, self.download_dir().await)),
                false => None,
            };
            let mut supply = Supply::new(&video_id, self.request.duration_ms, page, download);
            if paused {
                supply.failure = Some(download_failed(&FetchError::Robot));
            } else if !downloads {
                supply.failure = Some(Failure { step: "no-equivalent", error: "nothing to download for this video".into() });
            }
            // Until there is audio for a chunk.
            while supply.alive() && self.next_chunk(&supply, &heard, &heard.covered, None).is_none() {
                let step = async {
                    supply.step().await;
                    Ok(())
                };
                speech.beside(step).await?;
            }
            if self.next_chunk(&supply, &heard, &heard.covered, None).is_some() {
                supply.beside(self.speech_ready(&mut speech)).await?;
                if self.sent.is_none() {
                    self.status(SyncStatus::Transcribing).await;
                }
            }
            self.transcribe(&mut supply, language, &mut heard, file).await?;
            // The lyrics were not looked for in all of it; or, after the correction the words kept gave, no
            // audio came at all.
            let short = !heard.complete() && !self.lost && (self.sent.is_none() || supply.track().is_empty());
            if let Some(Failure { step, error }) = supply.failure.as_ref().filter(|_| short) {
                return Err(failed(step, error));
            }
        }
        match self.sent {
            Some(_) => Ok(()),
            None if self.lost => Err("asr".into()),
            None => Err("no-match".into()),
        }
    }

    /// The words already heard in `video_id`'s audio, kept from an earlier session (none if none).
    async fn heard(&self, video_id: &str) -> Heard {
        match cache::words_file(&self.cache, video_id).zip(self.hearing) {
            Some((path, by)) => blocking(move || Ok(cache::load(&path, by))).await.ok().flatten().unwrap_or_default(),
            None => Heard::default(),
        }
    }

    /// Milliseconds since the track was detected: the timeline's one clock.
    fn at_ms(&self) -> u64 {
        self.request.detected_at.elapsed().as_millis() as u64
    }

    /// The speech side, started now, run beside the download and the decode: the model (downloaded
    /// on first use, its percent kept for [`Session::speech_ready`]), then the speech server. The
    /// owner's ruling (2026-12-15), refined by the task's review: it starts with the session, beside
    /// the search (a searched source) or once the words kept are known to be incomplete (a named
    /// video), never with the app; it is stopped as soon as the session knows it will not
    /// transcribe. A search that finds nothing after it started is accepted (review M2): the time it
    /// saves on every other track is the search's whole length. Dropping the handle stops it.
    fn start_speech(&self) -> Speech {
        let (percent_tx, percent) = watch::channel(None);
        let progress: Progress = Box::new(move |p| {
            percent_tx.send_if_modified(|last| {
                let changed = *last != Some(p);
                *last = Some(p);
                changed
            });
        });
        let (prepare, asr) = (self.hooks.prepare.clone(), self.asr.clone());
        let task = tokio::spawn(timeline::scope(self.request.detected_at, async move {
            tracing::info!(at_ms = timeline::at_ms(), "sync speech side started");
            let started = std::time::Instant::now();
            prepare(progress).await.map_err(|e| asr_failed("model", &e))?;
            tracing::info!(at_ms = timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "sync model ready");
            let started = std::time::Instant::now();
            asr.warm().await.map_err(|e| asr_failed("asr", &e))?;
            tracing::info!(at_ms = timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "sync speech server ready");
            Ok(())
        }));
        Speech { task: Some(task), percent }
    }

    /// Waits, once the audio is decoded, for the speech side: while the model downloads, each new
    /// percent is the step shown (`Preparing`, not after `Corrected`). Its error is the reason.
    async fn speech_ready(&self, speech: &mut Speech) -> Result<(), String> {
        let mut shown = None;
        let mut progress_open = true;
        loop {
            let Some(task) = speech.task.as_mut() else { return Ok(()) };
            let percent = *speech.percent.borrow_and_update();
            if let Some(percent) = percent.filter(|p| shown != Some(*p) && self.sent.is_none()) {
                self.status(SyncStatus::Preparing { percent }).await;
                shown = Some(percent);
            }
            tokio::select! {
                done = task => {
                    speech.task = None;
                    return done.map_err(|e| failed("asr", &e))?;
                }
                changed = speech.percent.changed(), if progress_open => progress_open = changed.is_ok(),
            }
        }
    }

    /// A directory of this session's own for the download, under `<cache>/sync/tmp/`.
    async fn download_dir(&self) -> std::io::Result<tempfile::TempDir> {
        let parent = self.cache.join("sync").join("tmp");
        blocking(move || {
            std::fs::create_dir_all(&parent)?;
            tempfile::Builder::new().prefix(cache::TMP_PREFIX).tempdir_in(&parent)
        })
        .await
    }

    /// The audio of `video_id`, downloaded into `dir` and decoded; the file and the directory are gone
    /// when this ends, or when it is dropped (a directory that could not be removed is swept by a later
    /// session).
    fn download(&self, video_id: &str, dir: std::io::Result<tempfile::TempDir>) -> Download {
        let (fetcher, decode, video_id) = (self.fetcher.clone(), self.hooks.decode.clone(), video_id.to_string());
        Box::pin(async move {
            let started = std::time::Instant::now();
            tracing::info!(at_ms = timeline::at_ms(), video_id, "sync audio download started");
            let dir = dir.map_err(|e| Failure { step: "download", error: e.to_string() })?;
            let file = fetcher.download(&video_id, dir.path()).await.map_err(|e| download_failed(&e))?;
            let bytes = std::fs::metadata(&file).map_or(0, |m| m.len());
            tracing::info!(at_ms = timeline::at_ms(), video_id, ms = started.elapsed().as_millis() as u64, bytes, "sync audio downloaded");
            let started = std::time::Instant::now();
            let decoded = tokio::task::spawn_blocking(move || {
                let pcm = decode(&file);
                // No audio cache: the file goes as soon as it is decoded.
                let _ = std::fs::remove_file(&file);
                pcm
            })
            .await;
            drop(dir);
            let unreadable = |error: String| Failure { step: "decode", error };
            let pcm = decoded.map_err(|e| unreadable(e.to_string()))?.map_err(|e| unreadable(e.to_string()))?;
            let audio_ms = pcm.0.len() as u64 * 1000 / SAMPLE_RATE;
            tracing::info!(at_ms = timeline::at_ms(), ms = started.elapsed().as_millis() as u64, audio_ms, "sync audio decoded");
            Ok(pcm)
        })
    }

    /// The next chunk of the audio there is that is not in `visited`.
    fn next_chunk(&self, supply: &Supply, heard: &Heard, visited: &Coverage, last_end: Option<u64>) -> Option<(u64, u64)> {
        let kept = (heard.duration_ms > 0).then_some(heard.duration_ms);
        visited.next_chunk(&supply.available(kept), (self.playhead)(), last_end)
    }

    /// Reads what the page has given already for as long as the next chunk could be a better one with it: it
    /// gives a song that has been playing for a while from its first piece on, faster than one chunk is
    /// heard. Never more than [`READ_FIRST`] steps.
    async fn catch_up(&self, supply: &mut Supply, heard: &Heard, visited: &Coverage, last_end: Option<u64>) {
        for _ in 0..READ_FIRST {
            let kept = (heard.duration_ms > 0).then_some(heard.duration_ms);
            let end = supply.end_ms().or(kept).unwrap_or(self.request.duration_ms);
            let all = Available { have: Coverage::from_spans(&[(0, end)]), end: Some(end), more: false };
            let next = self.next_chunk(supply, heard, visited, last_end);
            if !supply.behind() || next.is_some() && next == visited.next_chunk(&all, (self.playhead)(), last_end) {
                return;
            }
            supply.step().await;
        }
    }

    /// Every chunk the coverage rule hands out, as its audio comes, until no more audio will come: each one
    /// covers something new ([`Coverage::next_chunk`]), so it ends. A silent chunk is covered without the
    /// model. After each chunk the times are updated, and what was heard is kept once the audio is known to
    /// be the song's ([`Supply::sure`]); a chunk lost to the speech server is visited (no retry here) but
    /// not kept as heard.
    async fn transcribe(&mut self, supply: &mut Supply, language: &str, heard: &mut Heard, file: Option<PathBuf>) -> Result<(), String> {
        let mut visited: Coverage = heard.covered.clone();
        let (mut last_end, mut turn) = (None, 0);
        // What to go back to when the page's audio is not to be trusted.
        let before = heard.clone();
        // Something was heard that is not kept.
        let mut unkept = false;
        // For the log: chunks sent to the speech server, and silent ones covered without it.
        let (mut sent, mut silent) = (0u32, 0u32);
        let mut first_times = None;
        loop {
            self.catch_up(supply, heard, &visited, last_end).await;
            if turn != supply.turn {
                (turn, last_end, visited) = (supply.turn, None, before.covered.clone());
                // Lost in audio that is gone.
                self.lost = false;
                if unkept {
                    self.astray = true;
                    unkept = false;
                }
                *heard = before.clone();
            }
            let next = self.next_chunk(supply, heard, &visited, last_end);
            // Heard before the audio was known to be the song's; or its end came with nothing left to hear, or
            // is not where the words kept have it.
            let unsaid = supply.end_ms() != Some(heard.duration_ms) || heard.quiet.is_none();
            if supply.sure() && (unkept || next.is_none() && unsaid) {
                self.measure(supply, heard).await;
                if !heard.words.is_empty() {
                    self.update(heard).await;
                }
                self.keep(&file, heard).await;
                unkept = false;
            }
            let Some((start, end)) = next else {
                if !supply.alive() {
                    break;
                }
                supply.step().await;
                continue;
            };
            visited.add(start, end);
            last_end = Some(end);
            let track = supply.track().clone();
            let words = if is_silent(&track.pcm, start, end) {
                silent += 1;
                None
            } else {
                (self.hooks.on_chunk)(start, end);
                sent += 1;
                if self.sent.is_some() || sent > ALONE {
                    first_times = None;
                } else if first_times.is_none() {
                    first_times = Some(self.hooks.accelerator.first_times());
                }
                let asked = std::time::Instant::now();
                let wav = wav_bytes(&track.pcm, start, end);
                drop(track);
                let Some(answer) = supply.hearing(self.asr.transcribe(wav, language)).await else { continue };
                // The first chunk's time includes the speech server's start (logged on its own).
                tracing::info!(at_ms = self.at_ms(), start, end, ms = asked.elapsed().as_millis() as u64, ok = answer.is_ok(), "sync chunk transcribed");
                match answer {
                    Ok(words) => Some(words),
                    Err(AsrError::ChunkFailed(why)) => {
                        tracing::warn!(at_ms = self.at_ms(), start, end, %why, "chunk lost; a later session transcribes it again");
                        self.lost = true;
                        continue;
                    }
                    Err(error) => return Err(asr_failed("asr", &error)),
                }
            };
            if let Some(words) = words {
                let words = words.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms + start, end_ms: w.end_ms + start }).collect();
                heard.words = heard.covered.merge(&heard.words, start, end, words);
            }
            heard.covered.add(start, end);
            self.measure(supply, heard).await;
            // A silent chunk too: it may complete a pause of the voice.
            if !heard.words.is_empty() {
                self.update(heard).await;
            }
            unkept = !supply.sure();
            if !unkept {
                self.keep(&file, heard).await;
            }
        }
        tracing::info!(at_ms = self.at_ms(), sent, silent, "sync chunks done");
        Ok(())
    }

    /// Writes what was heard for a later session.
    async fn keep(&self, file: &Option<PathBuf>, heard: &Heard) {
        let Some((path, by)) = file.clone().zip(self.hearing) else { return };
        let snapshot = heard.clone();
        if let Err(error) = blocking(move || cache::store(&path, by, &snapshot)).await {
            tracing::warn!(at_ms = self.at_ms(), %error, "cannot keep the transcribed words");
        }
    }

    /// The end of the track, once known, and how loud the audio there is now is.
    async fn measure(&self, supply: &mut Supply, heard: &mut Heard) {
        heard.duration_ms = supply.end_ms().unwrap_or(heard.duration_ms);
        if heard.quiet.is_none() {
            // Once, in the audio that stays: some of it may have been the page's, and be the download's now.
            let known = if supply.sure() { Levels::new() } else { std::mem::take(&mut heard.levels) };
            let track = supply.track().clone();
            let measured = blocking(move || {
                let mut levels = known;
                add_levels(&mut levels, &track.pcm, track.samples());
                Ok(levels)
            });
            heard.measured(measured.await.unwrap_or_default());
        }
    }

    /// Line times from all that was heard so far, sent when they changed; the first ones also send
    /// `Corrected`. Synced lyrics move by the trusted sections (`line_times`); unsynced lyrics are
    /// aligned word by word (`align_unsynced`) once at least half of their lines have a time.
    async fn update(&mut self, heard: &Heard) {
        let (lines, unsynced, shown) = (self.request.lines.clone(), self.unsynced, self.sent.clone().filter(|_| !self.astray));
        let heard = heard.clone();
        let duration_ms = if heard.duration_ms > 0 { heard.duration_ms } else { self.request.duration_ms };
        // On the blocking pool: it compares every word of the lyrics with every word heard.
        let aligned = tokio::task::spawn_blocking(move || {
            let words = &heard.words;
            if unsynced {
                return Some(align_unsynced(&lines, words)).filter(|t| shown_synced(t));
            }
            let quiet = heard.quiet();
            let audio = HeardAudio { duration_ms, covered: heard.covered.spans(), words, quiet: &quiet };
            line_times(&lines, &word_anchors(&lines, words), &audio, shown.as_deref())
        });
        let times = aligned.await.unwrap_or_else(|error| {
            tracing::error!(at_ms = self.at_ms(), %error, "cannot align the lyrics");
            None
        });
        let Some(times) = times else { return };
        self.astray = false;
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
