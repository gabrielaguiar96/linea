//! The resident CrispASR server (`linea_runtime::server`). Requests go to its OpenAI-style endpoint with `verbose_json`.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use linea_runtime::server::{free_port, startup_log as program_log, Program, Resident, Said, ServerError, Turn};
use linea_runtime::{Accelerator, RuntimeError};
use serde::Deserialize;

use super::{check_windows_runtime, AsrError, Transcriber};
use crate::align::Word;

/// How long a start may take until `/health` answers. The model loads in ~3–12 s (Vulkan, CPU, first
/// Metal run on an M-series Mac); the first Metal run on a small CI VM compiles shaders for longer.
pub(crate) const HEALTH_WAIT: Duration = Duration::from_secs(90);
/// A 15 s chunk takes 0.15–3 s; a request this slow means the server is stuck.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Threads for the CPU work (measured with 6 on a 12-thread PC); never more than the machine has.
const MAX_THREADS: usize = 6;
/// In the names of the server's threads.
const NAME: &str = "linea-asr";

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

impl From<ServerError> for AsrError {
    fn from(error: ServerError) -> Self {
        match error {
            ServerError::Io(error) => RuntimeError::Io(error).into(),
            ServerError::NotReady(why) => Self::Start(why),
        }
    }
}

/// A running CrispASR server. A failed request restarts it and loses only that chunk (`ChunkFailed`).
pub struct CrispServer(Resident);

impl CrispServer {
    /// Start `bin` with `model` and wait until it answers `/health` (at most 90 s). On Windows, the
    /// runtime DLLs it needs are checked first (`WindowsRuntimeMissing`); a sync session has made
    /// the same check before downloading anything, this one serves the callers that start it directly.
    pub async fn start(bin: PathBuf, model: PathBuf) -> Result<Self, AsrError> {
        check_windows_runtime()?;
        let program = Program {
            name: NAME,
            command: Box::new(move |port| server_command(&bin, &model, port)),
            ready_within: HEALTH_WAIT,
            failed: |why, tail| tracing::warn!(at_ms = crate::timeline::at_ms(), why, %tail, "speech server failed; it will restart"),
            accelerator: Accelerator::global(),
            turn: Turn::Asr,
        };
        Ok(Self(Resident::start(program).await?))
    }

    /// Failed requests and failed restarts so far.
    pub fn crashes(&self) -> u32 {
        self.0.crashes()
    }

    /// The last lines the running server wrote to stderr (its backend and devices, at startup).
    pub async fn log_tail(&self) -> String {
        self.0.log_tail().await
    }
}

#[async_trait::async_trait]
impl Transcriber for CrispServer {
    /// One request at a time. When the server is down, this call waits for the restart (the
    /// backoff, then the model load) before it sends the chunk; a failed request or restart
    /// returns `Err(ChunkFailed)` and schedules the next restart.
    async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError> {
        self.0.request(|client, port| request(client, port, wav, language)).await.map_err(AsrError::ChunkFailed)
    }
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
async fn request(client: reqwest::Client, port: u16, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, reqwest::Error> {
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

/// The startup log (stderr) of `bin`, read until it listens or exits (`linea_runtime::server::startup_log`).
pub(crate) async fn startup_log(bin: &Path, model: &Path, wait: Duration) -> Result<String, AsrError> {
    check_windows_runtime()?;
    let command = server_command(bin, model, free_port().map_err(RuntimeError::from)?);
    Ok(program_log(NAME, command, Said::Stderr, wait, |line| line.contains("listening on")).await?)
}
