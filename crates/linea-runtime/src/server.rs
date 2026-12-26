//! A resident local server: one process on a free local port, tied to Linea (`linea-proc`), asked one thing at a time,
//! supervised and restarted. What it is and what it is asked is the caller's.
use std::collections::VecDeque;
use std::future::Future;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use linea_proc::{restart_delay, spawn_guarded, spawn_guarded_at, Guarded, Priority};
use tokio::time::Instant;

use crate::accelerator::Accelerator;

const HEALTH_POLL: Duration = Duration::from_millis(100);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);
/// A server logs a line or more per request: keep only the last ones, for crash reports.
const TAIL_LINES: usize = 40;
/// How long the log of a process that exited may take to reach its end.
const TAIL_SETTLE: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    /// Before anything ran: no free port, or a process the system did not start.
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    /// It exited, or did not get ready in time; with the end of its log.
    #[error("{0}")]
    NotReady(String),
}

/// How a server is started, and whose turn its requests take.
pub struct Program {
    /// In the names of its threads: "linea-asr", ...
    pub name: &'static str,
    /// The command that serves on `127.0.0.1` at the port given.
    pub command: Box<dyn Fn(u16) -> Command + Send + Sync>,
    /// How long a start may take until `/health` answers 200.
    pub ready_within: Duration,
    /// Told of each failure: why, and the last lines of the server's log.
    pub failed: fn(why: &str, tail: &str),
    pub accelerator: &'static Accelerator,
    pub turn: Turn,
}

/// Whose requests these are, for the [`Accelerator`]. Neither holds a turn while it waits out a restart's backoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// The sync's: the restart of a server that is down is part of its turn.
    Asr,
    /// The translation's: only the request is, since a restart loads GB; and its server has the processor that others leave, or
    /// none of it for a while.
    Batch,
}

/// The last lines of the server's stderr, and whether it has been read to its end.
#[derive(Clone, Default)]
struct Tail {
    lines: Arc<Mutex<VecDeque<String>>>,
    ended: Arc<AtomicBool>,
}

impl Tail {
    fn push(&self, line: String) {
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() == TAIL_LINES {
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

/// Where a program says what [`startup_log`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Stdout,
    Stderr,
}

/// Read `log` to its end, line by line, whatever the bytes: a pipe nobody drains fills up and
/// blocks the server on its next log line.
fn drain_lines(
    name: &str,
    log: impl Read + Send + 'static,
    mut on_line: impl FnMut(String) + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) {
    let spawned = std::thread::Builder::new().name(format!("{name}-log")).spawn(move || {
        let mut reader = BufReader::new(log);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            on_line(String::from_utf8_lossy(&line).trim_end().to_string());
            line.clear();
        }
        on_end();
    });
    if let Err(error) = spawned {
        tracing::warn!(name, %error, "cannot read the server's log");
    }
}

/// A port that was free a moment ago: bind, read, release.
pub fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

/// A process that is stopped in the background when dropped: dropping a `Guarded` waits until the process has
/// ended (up to ~2 s on Unix), which must not happen on an async thread.
struct Stopping {
    name: &'static str,
    process: Option<Guarded>,
}

impl Drop for Stopping {
    fn drop(&mut self) {
        if let Some(process) = self.process.take() {
            // If no thread can start, the closure, and the process with it, is dropped right here instead.
            let _ = std::thread::Builder::new().name(format!("{}-stop", self.name)).spawn(move || drop(process));
        }
    }
}

/// One server process, started and tied to Linea; stderr is drained into `tail`.
struct Running {
    port: u16,
    process: Stopping,
    tail: Tail,
}

impl Running {
    fn spawn(program: &Program) -> Result<Self, ServerError> {
        let port = free_port()?;
        let priority = match program.turn {
            Turn::Asr => Priority::Normal,
            Turn::Batch => Priority::Low,
        };
        let mut process = spawn_guarded_at(priority, &mut (program.command)(port), Stdio::null(), Stdio::piped())?;
        if program.turn == Turn::Batch {
            program.accelerator.serves_batches(process.pause());
        }
        let tail = Tail::default();
        if let Some(stderr) = process.take_stderr() {
            let (lines, ended) = (tail.clone(), tail.ended.clone());
            drain_lines(program.name, stderr, move |line| lines.push(line), move || ended.store(true, Ordering::SeqCst));
        }
        Ok(Self { port, process: Stopping { name: program.name, process: Some(process) }, tail })
    }

    fn exited(&mut self) -> bool {
        self.process.process.as_mut().is_none_or(|process| !matches!(process.try_wait(), Ok(None)))
    }

    /// Poll `/health` until it answers 200 (the model is loaded), the process exits, or the time is up.
    async fn wait_healthy(&mut self, client: &reqwest::Client, ready_within: Duration) -> Result<(), ServerError> {
        let url = format!("http://127.0.0.1:{}/health", self.port);
        let deadline = Instant::now() + ready_within;
        loop {
            if self.exited() {
                return Err(ServerError::NotReady(format!("it exited: {}", self.tail.final_text().await)));
            }
            let answer = client.get(&url).timeout(HEALTH_TIMEOUT).send().await;
            if answer.is_ok_and(|response| response.status().is_success()) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(ServerError::NotReady(format!("not ready after {ready_within:?}: {}", self.tail.text())));
            }
            tokio::time::sleep(HEALTH_POLL).await;
        }
    }
}

async fn launch(program: &Program, client: &reqwest::Client) -> Result<Running, ServerError> {
    let mut running = Running::spawn(program)?;
    running.wait_healthy(client, program.ready_within).await?;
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
    running: Option<Running>,
    backoff: Backoff,
}

/// A running server. A failed request restarts it and loses only that request.
pub struct Resident {
    program: Program,
    client: reqwest::Client,
    crashes: AtomicU32,
    state: tokio::sync::Mutex<State>,
}

impl Resident {
    /// Starts `program` and waits until it answers `/health`.
    pub async fn start(program: Program) -> Result<Self, ServerError> {
        // Local only: never through a proxy from the environment.
        let client = reqwest::Client::builder().no_proxy().build().map_err(|e| ServerError::NotReady(e.to_string()))?;
        let running = launch(&program, &client).await?;
        let state = State { running: Some(running), backoff: Backoff::default() };
        Ok(Self { program, client, crashes: AtomicU32::new(0), state: tokio::sync::Mutex::new(state) })
    }

    /// Failed requests and failed restarts so far.
    pub fn crashes(&self) -> u32 {
        self.crashes.load(Ordering::SeqCst)
    }

    /// The last lines the running server wrote to stderr (its backend and devices, at startup).
    pub async fn log_tail(&self) -> String {
        self.state.lock().await.running.as_ref().map(|running| running.tail.text()).unwrap_or_default()
    }

    /// Count a failure, stop the process, and schedule the restart with backoff (1, 2, 4, 8, then 30 s).
    fn crashed(&self, state: &mut State, why: &str) {
        self.crashes.fetch_add(1, Ordering::SeqCst);
        let tail = state.running.as_ref().map(|running| running.tail.text()).unwrap_or_default();
        (self.program.failed)(why, &tail);
        drop(state.running.take()); // stops in the background
        state.backoff.failed(Instant::now());
    }

    /// What `send` makes of the server at `http://127.0.0.1:<port>`. One request at a time. When the server is down, this
    /// call waits for the restart (the backoff, then the model load) before it sends; a failed request or restart is an
    /// error that says why, and schedules the next restart.
    pub async fn request<T, F, Fut>(&self, send: F) -> Result<T, String>
    where
        F: FnOnce(reqwest::Client, u16) -> Fut,
        Fut: Future<Output = Result<T, reqwest::Error>>,
    {
        let mut state = self.state.lock().await;
        if state.running.as_mut().is_some_and(Running::exited) {
            self.crashed(&mut state, "it exited");
        }
        if state.running.is_none() {
            if let Some(at) = state.backoff.restart_at() {
                tokio::time::sleep_until(at).await;
            }
        }
        let accelerator = self.program.accelerator;
        let _asr = match self.program.turn {
            Turn::Asr => Some(accelerator.asr()),
            Turn::Batch => None,
        };
        let port = match state.running.as_ref() {
            Some(running) => running.port,
            None => match launch(&self.program, &self.client).await {
                Ok(running) => state.running.insert(running).port,
                Err(error) => {
                    let why = error.to_string();
                    self.crashed(&mut state, &why);
                    return Err(why);
                }
            },
        };
        let _batch = match self.program.turn {
            Turn::Asr => None,
            Turn::Batch => Some(accelerator.batch().await),
        };
        match send(self.client.clone(), port).await {
            Ok(answer) => {
                state.backoff.succeeded();
                Ok(answer)
            }
            Err(error) => {
                let why = with_causes(&error);
                self.crashed(&mut state, &why);
                Err(why)
            }
        }
    }
}

/// `error` and each of its causes, joined with ": ". reqwest's own text leaves the cause out
/// ("error sending request for url …"), and the cause tells a reset connection (the server died
/// mid-request) from a refused one (it was already gone).
pub fn with_causes(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
}

/// What `command` says at `said` as it starts, read until a line `is_last` or until it exits; then it is stopped, as it is
/// when the caller goes. A process that starts and then exits still gives its log (a Vulkan build without a loader or a
/// device ends at once). A program that cannot be started at all is an error, and so is one that has done neither in
/// `wait`: a log cut short tells nothing of the devices.
pub async fn startup_log(name: &'static str, mut command: Command, said: Said, wait: Duration, is_last: fn(&str) -> bool) -> Result<String, ServerError> {
    let (stdout, stderr) = match said {
        Said::Stdout => (Stdio::piped(), Stdio::null()),
        Said::Stderr => (Stdio::null(), Stdio::piped()),
    };
    let mut process = spawn_guarded(&mut command, stdout, stderr)
        .map_err(|error| ServerError::NotReady(format!("cannot start {}: {error}", command.get_program().to_string_lossy())))?;
    let (lines, mut received) = tokio::sync::mpsc::unbounded_channel();
    let on_line = move |line| drop(lines.send(line));
    match (process.take_stdout(), process.take_stderr()) {
        (Some(stdout), _) => drain_lines(name, stdout, on_line, || {}),
        (_, Some(stderr)) => drain_lines(name, stderr, on_line, || {}),
        _ => {}
    }
    // Stopped in the background when its caller goes.
    let mut probe = Stopping { name, process: Some(process) };
    let read = async {
        let mut log = String::new();
        while let Some(line) = received.recv().await {
            log.push_str(&line);
            log.push('\n');
            if is_last(&line) {
                break;
            }
        }
        log
    };
    let log = tokio::time::timeout(wait, read).await;
    // Gone before this returns: the server started next loads the same model.
    let process = probe.process.take();
    let _ = tokio::task::spawn_blocking(move || drop(process)).await;
    log.map_err(|_| ServerError::NotReady(format!("the probe is not ready after {wait:?}")))
}
