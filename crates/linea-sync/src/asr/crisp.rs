//! The resident CrispASR server: one process on a free local port, tied to Linea (`linea-proc`),
//! supervised and restarted. Requests go to its OpenAI-style endpoint with `verbose_json`.
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use linea_proc::{restart_delay, spawn_guarded, Guarded};
use serde::Deserialize;
use tokio::time::Instant;

use super::system::check_windows_runtime;
use super::{AsrError, Transcriber};
use crate::align::Word;
use crate::audio::{wav_bytes, Pcm16k};

/// How long a start may take until `/health` answers. The model loads in ~3–12 s (Vulkan, CPU, first
/// Metal run on an M-series Mac); the first Metal run on a small CI VM compiles shaders for longer.
pub(crate) const HEALTH_WAIT: Duration = Duration::from_secs(90);
const HEALTH_POLL: Duration = Duration::from_millis(100);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);
/// A 15 s chunk takes 0.15–3 s; a request this slow means the server is stuck.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Threads for the CPU work (measured with 6 on a 12-thread PC); never more than the machine has.
const MAX_THREADS: usize = 6;
/// The server logs a line per request: keep only the last ones, for crash reports.
const TAIL_LINES: usize = 40;
/// How long the log of a process that exited may take to reach its end.
const TAIL_SETTLE: Duration = Duration::from_secs(1);

/// The last lines (`keep` at most) of the server's stderr, and whether it has been read to its end.
#[derive(Clone)]
struct Tail {
    keep: usize,
    lines: Arc<Mutex<VecDeque<String>>>,
    ended: Arc<AtomicBool>,
}

impl Tail {
    fn keeping(keep: usize) -> Self {
        Self { keep, lines: Arc::default(), ended: Arc::default() }
    }

    fn push(&self, line: String) {
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() == self.keep {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    fn text(&self) -> String {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).iter().map(String::as_str).collect::<Vec<_>>().join("\n")
    }

    /// The tail of a process that exited: its last lines may still be in the pipe for a moment.
    async fn final_text(&self) -> String {
        let deadline = Instant::now() + TAIL_SETTLE;
        while !self.ended.load(Ordering::SeqCst) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.text()
    }
}

/// Read `stderr` to its end, line by line, whatever the bytes: a pipe nobody drains fills up and
/// blocks the server on its next log line.
fn drain_lines(
    stderr: impl Read + Send + 'static,
    mut on_line: impl FnMut(String) + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) {
    let spawned = std::thread::Builder::new().name("linea-asr-stderr".into()).spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            on_line(String::from_utf8_lossy(&line).trim_end().to_string());
            line.clear();
        }
        on_end();
    });
    if let Err(error) = spawned {
        tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot read the speech server's log");
    }
}

/// A port that was free a moment ago: bind, read, release.
fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

/// `crispasr --server` on `127.0.0.1:port` with the Cohere model.
fn server_command(bin: &Path, model: &Path, port: u16) -> Command {
    let threads = std::thread::available_parallelism().map_or(MAX_THREADS, |n| n.get().min(MAX_THREADS));
    let mut command = Command::new(bin);
    command
        .args(["--server", "--host", "127.0.0.1", "--port", &port.to_string(), "--backend", "cohere_v2", "-m"])
        .arg(model)
        .args(["-t", &threads.to_string()]);
    command
}

/// Stop a process without waiting for it here: dropping a `Guarded` waits until the process has
/// ended (up to ~2 s on Unix), which must not happen on an async thread. What comes with it is dropped right after that.
fn stop_in_background(process: impl Send + 'static) {
    // If no thread can start, the closure, and the process with it, is dropped right here instead.
    let _ = std::thread::Builder::new().name("linea-asr-stop".into()).spawn(move || drop(process));
}

/// The room for the one server process there may be at a time. It goes with the process, and is free again only once that
/// one has ended, whatever ended it (a rest, a failure, a start given up half way): two never hold the model at once.
type Room = Arc<tokio::sync::Mutex<()>>;

/// One server process, started and tied to Linea; stderr is drained into `tail`. Dropping it
/// stops the process in the background.
struct Running {
    port: u16,
    /// The process and its [`Room`], dropped in this order.
    process: Option<(Guarded, tokio::sync::OwnedMutexGuard<()>)>,
    tail: Tail,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(process) = self.process.take() {
            stop_in_background(process);
        }
    }
}

impl Running {
    fn spawn(bin: &Path, model: &Path, room: tokio::sync::OwnedMutexGuard<()>, log_lines: usize) -> Result<Self, AsrError> {
        let port = free_port()?;
        let mut process = spawn_guarded(&mut server_command(bin, model, port), Stdio::null(), Stdio::piped())?;
        let tail = Tail::keeping(log_lines);
        if let Some(stderr) = process.take_stderr() {
            let (lines, ended) = (tail.clone(), tail.ended.clone());
            drain_lines(stderr, move |line| lines.push(line), move || ended.store(true, Ordering::SeqCst));
        }
        Ok(Self { port, process: Some((process, room)), tail })
    }

    fn exited(&mut self) -> bool {
        self.process.as_mut().is_none_or(|(process, _)| !matches!(process.try_wait(), Ok(None)))
    }

    /// Poll `/health` until it answers 200 (the model is loaded), the process exits, or `wait` passes.
    async fn wait_healthy(&mut self, client: &reqwest::Client, wait: Duration) -> Result<(), AsrError> {
        let url = format!("http://127.0.0.1:{}/health", self.port);
        let deadline = Instant::now() + wait;
        loop {
            if self.exited() {
                return Err(AsrError::Start(format!("it exited: {}", self.tail.final_text().await)));
            }
            let answer = client.get(&url).timeout(HEALTH_TIMEOUT).send().await;
            if answer.is_ok_and(|response| response.status().is_success()) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(AsrError::Start(format!("not ready after {wait:?}: {}", self.tail.text())));
            }
            tokio::time::sleep(HEALTH_POLL).await;
        }
    }
}

/// Local only: never through a proxy from the environment.
fn local_client() -> Result<reqwest::Client, AsrError> {
    linea_core::http::client_builder().no_proxy().build().map_err(|e| AsrError::Start(e.to_string()))
}

/// Starts a server once the one before it is gone.
async fn launch(bin: &Path, model: &Path, client: &reqwest::Client, room: &Room) -> Result<Running, AsrError> {
    let mut running = Running::spawn(bin, model, room.clone().lock_owned().await, TAIL_LINES)?;
    running.wait_healthy(client, HEALTH_WAIT).await?;
    Ok(running)
}

/// When the server may start again: `restart_delay(n)` after the n-th failure in a row (1, 2, 4, 8,
/// then 30 s); an answered request starts the count over.
#[derive(Debug, Default)]
pub(crate) struct Backoff {
    consecutive: u32,
    restart_at: Option<Instant>,
}

impl Backoff {
    pub(crate) fn failed(&mut self, now: Instant) {
        self.restart_at = Some(now + restart_delay(self.consecutive));
        self.consecutive = self.consecutive.saturating_add(1);
    }

    pub(crate) fn succeeded(&mut self) {
        *self = Self::default();
    }

    /// No restart before this.
    pub(crate) fn restart_at(&self) -> Option<Instant> {
        self.restart_at
    }
}

struct State {
    /// The build it is started from ([`CrispServer::start_next_with`]).
    bin: PathBuf,
    /// `None` after a failure, until its restart (`backoff`), and while the server rests ([`CrispServer::rest`]).
    running: Option<Running>,
    backoff: Backoff,
}

/// A running CrispASR server. A failed request restarts it and loses only that chunk (`ChunkFailed`).
pub struct CrispServer {
    model: PathBuf,
    client: reqwest::Client,
    crashes: AtomicU32,
    room: Room,
    state: tokio::sync::Mutex<State>,
}

impl CrispServer {
    /// Start `bin` with `model` and wait until it answers `/health` (at most 90 s). On Windows, the
    /// runtime DLLs it needs are checked first (`WindowsRuntimeMissing`); a sync session has made
    /// the same check before downloading anything, this one serves the callers that start it directly.
    pub async fn start(bin: PathBuf, model: PathBuf) -> Result<Self, AsrError> {
        check_windows_runtime()?;
        let client = local_client()?;
        let room = Room::default();
        let running = launch(&bin, &model, &client, &room).await?;
        let state = State { bin, running: Some(running), backoff: Backoff::default() };
        Ok(Self { model, client, crashes: AtomicU32::new(0), room, state: tokio::sync::Mutex::new(state) })
    }

    /// Failed requests and failed restarts so far.
    pub fn crashes(&self) -> u32 {
        self.crashes.load(Ordering::SeqCst)
    }

    /// Stops the process, whose memory is then the machine's again; the next [`warm`](Transcriber::warm) or chunk starts it.
    /// Its rest is no failure. `is_due` is asked under the server's lock: a session that begins after it says so
    /// starts another server, once this one is gone ([`Room`]). Nothing is waited for here. `false`: it is at work, not due, or not there.
    pub(crate) fn rest(&self, is_due: impl FnOnce() -> bool) -> bool {
        let Ok(mut state) = self.state.try_lock() else { return false };
        state.running.is_some() && is_due() && state.running.take().is_some() // stops in the background
    }

    /// Another build from its next start on; the process that is there goes on.
    pub(crate) async fn start_next_with(&self, bin: PathBuf) {
        self.state.lock().await.bin = bin;
    }

    /// Starts the process that is not there, and gives its port. A failed start counts as any other failure.
    async fn wake(&self, state: &mut State) -> Result<u16, AsrError> {
        let started = launch(&state.bin, &self.model, &self.client, &self.room).await;
        match started {
            Ok(running) => Ok(state.running.insert(running).port),
            Err(error) => {
                self.crashed(state, &error.to_string());
                Err(error)
            }
        }
    }

    /// The last lines the running server wrote to stderr (its backend and devices, at startup).
    pub async fn log_tail(&self) -> String {
        self.state.lock().await.running.as_ref().map(|running| running.tail.text()).unwrap_or_default()
    }

    /// Count a failure, stop the process, and schedule the restart with backoff (1, 2, 4, 8, then 30 s).
    fn crashed(&self, state: &mut State, why: &str) {
        self.crashes.fetch_add(1, Ordering::SeqCst);
        let tail = state.running.as_ref().map(|running| running.tail.text()).unwrap_or_default();
        tracing::warn!(at_ms = crate::timeline::at_ms(), why, %tail, "speech server failed; it will restart");
        drop(state.running.take()); // stops in the background
        state.backoff.failed(Instant::now());
    }
}

#[async_trait::async_trait]
impl Transcriber for CrispServer {
    /// One request at a time. When the server is down, this call waits for the restart (the
    /// backoff, then the model load) before it sends the chunk; a failed request or restart
    /// returns `Err(ChunkFailed)` and schedules the next restart.
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError> {
        let mut state = self.state.lock().await;
        if state.running.as_mut().is_some_and(Running::exited) {
            self.crashed(&mut state, "it exited");
        }
        let port = match state.running.as_ref() {
            Some(running) => running.port,
            None => {
                if let Some(at) = state.backoff.restart_at() {
                    tokio::time::sleep_until(at).await;
                }
                self.wake(&mut state).await.map_err(|error| AsrError::ChunkFailed(error.to_string()))?
            }
        };
        match request(&self.client, port, wav, language).await {
            Ok(words) => {
                state.backoff.succeeded();
                Ok(words)
            }
            Err(error) => {
                let why = with_causes(&error);
                self.crashed(&mut state, &why);
                Err(AsrError::ChunkFailed(why))
            }
        }
    }

    /// Starts the server that rests. One that failed waits for its restart with the next chunk, as ever.
    async fn warm(&self) -> Result<(), AsrError> {
        let mut state = self.state.lock().await;
        if state.running.is_none() && state.backoff.restart_at().is_none() {
            let started = Instant::now();
            self.wake(&mut state).await?;
            tracing::info!(at_ms = crate::timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "speech server back from its rest");
        }
        Ok(())
    }
}

/// `error` and each of its causes, joined with ": ". reqwest's own text leaves the cause out
/// ("error sending request for url …"), and the cause tells a reset connection (the server died
/// mid-request) from a refused one (it was already gone).
pub(crate) fn with_causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
}

#[derive(Deserialize)]
struct Verbose {
    #[serde(default)]
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    #[serde(default)]
    words: Vec<TimedWord>,
}

#[derive(Deserialize)]
struct TimedWord {
    word: String,
    start: f64,
    end: f64,
}

fn seconds_to_ms(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1_000.0).round() as u64
}

/// `POST /v1/audio/transcriptions` with the chunk, its language, and `verbose_json`; the words of
/// every segment, in milliseconds.
async fn request(client: &reqwest::Client, port: u16, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, reqwest::Error> {
    let file = reqwest::multipart::Part::bytes(wav).file_name("chunk.wav").mime_str("audio/wav")?;
    let form = reqwest::multipart::Form::new()
        .part("file", file)
        .text("language", language.to_string())
        .text("response_format", "verbose_json");
    let answer: Verbose = client
        .post(format!("http://127.0.0.1:{port}/v1/audio/transcriptions"))
        .multipart(form)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(answer
        .segments
        .into_iter()
        .flat_map(|segment| segment.words)
        .filter_map(|word| {
            let text = word.word.trim();
            (!text.is_empty()).then(|| Word { text: text.to_string(), start_ms: seconds_to_ms(word.start), end_ms: seconds_to_ms(word.end) })
        })
        .collect())
}

/// What the Vulkan build did, started with the model just as the server is.
pub(crate) struct Proof {
    /// All it wrote to stderr: its devices are there.
    pub log: String,
    /// It loaded the model and answered for a second of audio.
    pub works: bool,
}

/// Starts `bin` with the model, has it transcribe a second of silence, and stops it, as it is stopped when the caller goes. A device
/// that is listed proves nothing: its driver may fail to load the model, or to run it. A build that exits, that is not ready in
/// `wait` (what a start may take, too) or that does not answer does not work. A program that cannot be started at all is an error.
pub(crate) async fn prove(bin: &Path, model: &Path, wait: Duration) -> Result<Proof, AsrError> {
    check_windows_runtime()?;
    let client = local_client()?;
    let started = Instant::now();
    let mut running = Running::spawn(bin, model, Room::default().lock_owned().await, usize::MAX)
        .map_err(|error| AsrError::Start(format!("cannot start {}: {error}", bin.display())))?;
    let answer = match running.wait_healthy(&client, wait).await {
        Ok(()) => {
            let second = wav_bytes(&Pcm16k(vec![0.0; 16_000]), 0, 1_000);
            request(&client, running.port, second, "en").await.map(drop).map_err(|error| with_causes(&error))
        }
        Err(error) => Err(error.to_string()),
    };
    // Gone before this returns: the server started next loads the same model.
    let process = running.process.take();
    let _ = tokio::task::spawn_blocking(move || drop(process)).await;
    let log = running.tail.final_text().await;
    let ms = started.elapsed().as_millis() as u64;
    match &answer {
        Ok(()) => tracing::info!(at_ms = crate::timeline::at_ms(), ms, "the Vulkan build works here"),
        Err(why) => tracing::warn!(at_ms = crate::timeline::at_ms(), ms, %why, "the Vulkan build does not work here"),
    }
    Ok(Proof { log, works: answer.is_ok() })
}
