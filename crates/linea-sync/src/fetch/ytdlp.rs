//! yt-dlp: the pinned binary (downloaded and verified on first use), the fixed command lines, and a
//! runner whose processes die with Linea and with a dropped call.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_proc::{spawn_guarded, Guarded};

use super::{youtube_video_id, AudioDownload, FetchError};
use crate::asr::provision::{download_verified, lock_target};
use crate::on_demand::OnDemand;

const RELEASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.06";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// `yt-dlp -U` downloads a whole new binary.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(60);
/// After the process ends, its output pipes are read to their end for at most this long.
const PIPE_SETTLE: Duration = Duration::from_secs(2);
const UPDATE_EVERY_SECS: u64 = 24 * 60 * 60;
/// What yt-dlp prints when YouTube changed and the extractor is out of date.
const EXTRACTION_ERROR: &str = "ERROR: [youtube]";
/// What yt-dlp prints when YouTube refuses the URL it was given (an `ERROR:` line with it). Measured
/// on the exact download command, with no player running: 11 of 64 downloads refused, with the pinned
/// and the newest yt-dlp alike, with and without a JS runtime, and the same client every time
/// (docs/spikes/sync-gate/results/embed.md, "Download do áudio: 403 do YouTube").
const REFUSAL: &str = "HTTP Error 403";
/// Written next to the binary: when `-U` last ran (Unix seconds).
const UPDATE_STAMP: &str = "yt-dlp.last-update";

/// The release asset and its sha256 for an OS and architecture (`std::env::consts`). The pin
/// verifies the first download only: after `-U` the binary legitimately differs from it.
pub(crate) fn ytdlp_asset(os: &str, arch: &str) -> Option<(&'static str, &'static str)> {
    Some(match (os, arch) {
        ("linux", "x86_64") => ("yt-dlp_linux", "babeaad74de6d6457ea026b3934fff8de57e0d65a353d93895957af07c427046"),
        ("windows", "x86_64") => ("yt-dlp.exe", "ac8abef21e2c2a6a341cff7969b05497aad40390b22beb5ab1bd1cdcf8792df5"),
        ("macos", _) => ("yt-dlp_macos", "4cc85940e10e5d7f8705d1461dba87fda6d9f703fc3ea3de978349c4492c1417"),
        _ => return None,
    })
}

/// The yt-dlp binary in `<cache>/bin`, downloaded and verified first when missing. An existing
/// file is used as is (it may have updated itself since).
pub async fn ensure_ytdlp(cache: &Path) -> Result<PathBuf, FetchError> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let (asset, sha256) = ytdlp_asset(os, arch).ok_or_else(|| FetchError::Unsupported(format!("{os} {arch}")))?;
    let dir = cache.join("bin");
    let bin = dir.join(if os == "windows" { "yt-dlp.exe" } else { "yt-dlp" });
    let _only_caller = lock_target(&bin).await;
    // Only a verified download is ever renamed to this name.
    if !bin.is_file() {
        tokio::fs::create_dir_all(&dir).await?;
        download_verified(&format!("{RELEASE}/{asset}"), sha256, &bin, |_| {}).await?;
    }
    make_executable(&bin)?;
    Ok(bin)
}

/// Every call: a crash between the rename and the first chmod must not leave a dead binary.
#[cfg(unix)]
fn make_executable(bin: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(bin)?.permissions().mode();
    if mode & 0o111 != 0o111 {
        std::fs::set_permissions(bin, std::fs::Permissions::from_mode(mode | 0o755))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_bin: &Path) -> std::io::Result<()> {
    Ok(())
}

/// The extensions of the two formats `-f 251/140` can give: Opus in WebM, AAC in M4A.
const AUDIO_EXTENSIONS: [&str; 2] = ["webm", "m4a"];

/// The files yt-dlp may write for `video_id` in `dir`, one per format.
fn audio_paths(dir: &Path, video_id: &str) -> Vec<PathBuf> {
    AUDIO_EXTENSIONS.iter().map(|ext| dir.join(format!("{video_id}.{ext}"))).collect()
}

/// Format 251 (Opus in WebM: what browsers play and what the spike measured) when the video lists
/// it, else 140 (AAC in M4A). yt-dlp picks from the formats the video offers (a capability rule,
/// not a retry). Neither needs ffmpeg. The file is `<id>.webm` or `<id>.m4a`.
pub(crate) fn download_args(video_id: &str, dir: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-f", "251/140", "--no-js-runtimes", "--no-warnings", "-o"].into_iter().map(String::from).collect();
    args.push(dir.join(format!("{video_id}.%(ext)s")).display().to_string());
    args.push(format!("https://www.youtube.com/watch?v={video_id}"));
    args
}

/// What yt-dlp leaves next to the audio files while it downloads.
fn partial_files(files: &[PathBuf]) -> Vec<PathBuf> {
    files
        .iter()
        .flat_map(|file| [".part", ".ytdl"].map(|suffix| PathBuf::from(format!("{}{suffix}", file.display()))))
        .collect()
}

/// An id goes into a file name and a URL: only what YouTube ids are made of.
pub(crate) fn check_video_id(id: &str) -> Result<(), FetchError> {
    let valid = !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    valid.then_some(()).ok_or_else(|| FetchError::BadVideoId(id.to_string()))
}

/// What YouTube serves for a video the player names: that video, if `id` is a YouTube id. Nothing
/// runs: the download checks the rest.
fn known_youtube_video(id: &str) -> Result<Option<String>, FetchError> {
    youtube_video_id(id).then(|| Some(id.to_string())).ok_or_else(|| FetchError::BadVideoId(id.to_string()))
}

/// Whether the last update ran 24 h ago or more (or never, or the clock moved back).
pub(crate) fn update_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| now < last || now - last >= UPDATE_EVERY_SECS)
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

struct Output {
    success: bool,
    stderr: String,
}

impl Output {
    /// A non-zero exit, or an `ERROR:` line (a process that could not even start exits with 126
    /// or 127 and says nothing of the kind).
    fn failed(&self) -> bool {
        !self.success || self.stderr.lines().any(|line| line.starts_with("ERROR:"))
    }

    /// yt-dlp's extractor is out of date: an `ERROR: [youtube]` line (not text that merely mentions it)
    /// that is not a refusal.
    fn extraction_failed(&self) -> bool {
        !self.refused() && self.stderr.lines().any(|line| line.starts_with(EXTRACTION_ERROR))
    }

    /// YouTube refused the request: an `ERROR:` line with `HTTP Error 403`, whatever else it names.
    fn refused(&self) -> bool {
        self.stderr.lines().any(|line| line.starts_with("ERROR:") && line.contains(REFUSAL))
    }

    fn error_text(&self) -> String {
        let lines: Vec<&str> = self.stderr.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return "it exited with an error and no message".into();
        }
        lines[lines.len().saturating_sub(5)..].join("\n")
    }
}

/// A running yt-dlp. Dropping it (the call ended, was cancelled or timed out) stops the process, off
/// the async thread (a `Guarded` waits for its child to end when dropped), and only then deletes
/// `partials`: the files the process may still be writing while it dies.
struct Job {
    process: Option<Guarded>,
    partials: Vec<PathBuf>,
}

impl Job {
    /// The process and `partials` taken out of the job, as a closure that stops one and deletes the others.
    fn stopper(&mut self) -> impl FnOnce() + Send + 'static {
        let (process, partials) = (self.process.take(), std::mem::take(&mut self.partials));
        move || {
            drop(process);
            for file in partials {
                let _ = std::fs::remove_file(file);
            }
        }
    }

    /// Stop the process and delete the partial files, and only then return: a retry that writes the
    /// same files must not race with this cleanup.
    async fn stop(mut self) {
        let _ = tokio::task::spawn_blocking(self.stopper()).await;
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // If no thread can start, the closure, and the process with it, is dropped right here.
        let _ = std::thread::Builder::new().name("linea-ytdlp-stop".into()).spawn(self.stopper());
    }
}

/// `pipe` read to its end on a thread of its own; the text arrives when the process closes it.
fn read_to_end(pipe: Option<impl Read + Send + 'static>) -> Result<tokio::sync::oneshot::Receiver<String>, FetchError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().name("linea-ytdlp-pipe".into()).spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
    })?;
    Ok(rx)
}

/// yt-dlp from the official release.
pub struct YtDlp {
    bin: PathBuf,
    /// How long a download may run: `DOWNLOAD_TIMEOUT`.
    limit: Duration,
    /// `-U` runs one at a time, so that a second failing call finds the stamp already written.
    update: tokio::sync::Mutex<()>,
}

impl YtDlp {
    /// The pinned binary in `<cache>/bin`, downloaded first when missing.
    pub async fn new(cache: &Path) -> Result<Self, FetchError> {
        Ok(Self::with_binary(ensure_ytdlp(cache).await?))
    }

    /// A yt-dlp that is already in place.
    pub fn with_binary(bin: PathBuf) -> Self {
        Self { bin, limit: DOWNLOAD_TIMEOUT, update: tokio::sync::Mutex::new(()) }
    }

    /// Tests that drop a call on purpose: the call must not end first at its own time limit,
    /// which a loaded machine can reach before a fake has even started.
    #[cfg(all(test, unix))]
    pub(crate) fn with_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    pub fn binary(&self) -> &Path {
        &self.bin
    }

    fn stamp(&self) -> PathBuf {
        self.bin.with_file_name(UPDATE_STAMP)
    }

    /// One run of yt-dlp with `args`, killed after `limit`, or when the call is dropped.
    async fn run(&self, args: &[String], limit: Duration, partials: &[PathBuf]) -> Result<Output, FetchError> {
        let mut command = Command::new(&self.bin);
        command.args(args);
        let mut process = spawn_guarded(&mut command, Stdio::piped(), Stdio::piped())?;
        let (out_pipe, err_pipe) = (process.take_stdout(), process.take_stderr());
        // The job exists before the readers: if one cannot start, the process is stopped with it.
        let mut job = Job { process: Some(process), partials: partials.to_vec() };
        // Nothing reads yt-dlp's stdout (a download says what it did in the file), but it is drained,
        // so a full pipe never stops the process.
        let stdout = read_to_end(out_pipe)?;
        let stderr = read_to_end(err_pipe)?;
        let exited = async {
            loop {
                match job.process.as_mut().map(Guarded::try_wait) {
                    Some(Ok(None)) => tokio::time::sleep(Duration::from_millis(25)).await,
                    Some(Err(error)) => return Err(FetchError::Io(error)),
                    Some(Ok(Some(status))) => return Ok(status),
                    None => return Err(FetchError::Failed("the process is gone".into())),
                }
            }
        };
        let status = tokio::time::timeout(limit, exited).await.map_err(|_| FetchError::Timeout(limit.as_secs()))??;
        job.stop().await;
        let pipes = async { (stdout.await, stderr.await) };
        let output_error = |why: &str| FetchError::Failed(format!("cannot read yt-dlp's output: {why}"));
        let (stdout, stderr) = tokio::time::timeout(PIPE_SETTLE, pipes).await.map_err(|_| output_error("its pipes stayed open"))?;
        stdout.map_err(|_| output_error("the reader stopped"))?;
        let stderr = stderr.map_err(|_| output_error("the reader stopped"))?;
        Ok(Output { success: status.success(), stderr })
    }

    /// `run`, and the same run again on two outputs, each at most once per call, whatever the order:
    /// - an extraction error (YouTube changed): one `-U` per 24 h, then one more try;
    /// - a refusal (`HTTP Error 403`): one more try, after the files of the refused one (`files`) are
    ///   deleted. The owner's rule (2026-12-15) for a transient refusal,
    ///   measured at about 1 in 6 downloads: a retry fails alone with about the same odds, so both fail
    ///   in about 1 in 36. Never on another error, and a refusal never runs `-U`.
    ///
    /// So a call runs yt-dlp at most 3 times, plus one `-U`.
    async fn run_updating(&self, args: &[String], limit: Duration, partials: &[PathBuf], files: &[PathBuf]) -> Result<Output, FetchError> {
        let (mut updated, mut retried) = (false, false);
        loop {
            let output = self.run(args, limit, partials).await?;
            if output.refused() {
                if retried {
                    return Ok(output);
                }
                retried = true;
                tracing::warn!(at_ms = crate::timeline::at_ms(), error = %output.error_text(), "yt-dlp was refused: one more try");
                for file in files.iter().chain(partials) {
                    let _ = std::fs::remove_file(file);
                }
                continue;
            }
            if !output.extraction_failed() || updated {
                return Ok(output);
            }
            updated = true;
            if !self.take_update_slot().await {
                return Ok(output);
            }
            match self.run(&["-U".to_string()], UPDATE_TIMEOUT, &[]).await {
                Ok(update) if update.failed() => tracing::warn!(at_ms = crate::timeline::at_ms(), error = %update.error_text(), "yt-dlp -U failed"),
                Ok(_) => tracing::info!(at_ms = crate::timeline::at_ms(), "yt-dlp updated itself"),
                Err(error) => tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "yt-dlp -U did not finish"),
            }
        }
    }

    /// Whether this call may run `-U`: the last one was 24 h ago or more. The time is written first,
    /// so a failing or hanging `-U` is not repeated before tomorrow.
    async fn take_update_slot(&self) -> bool {
        let _one_at_a_time = self.update.lock().await;
        let last = std::fs::read_to_string(self.stamp()).ok().and_then(|text| text.trim().parse().ok());
        let now = unix_now();
        if !update_due(last, now) {
            tracing::info!(at_ms = crate::timeline::at_ms(), last = ?last, "yt-dlp -U not due: no update");
            return false;
        }
        if let Err(error) = std::fs::write(self.stamp(), now.to_string()) {
            // Without the stamp every extraction error would update again: do not update.
            tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot record the yt-dlp update time");
            return false;
        }
        true
    }
}

#[async_trait::async_trait]
impl AudioDownload for YtDlp {
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        known_youtube_video(video_id)
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        check_video_id(video_id)?;
        let files = audio_paths(dir, video_id);
        let partials = partial_files(&files);
        let result = self.run_updating(&download_args(video_id, dir), self.limit, &partials, &files).await;
        let written = files.iter().find(|file| file.is_file()).cloned();
        let failure = match (result, &written) {
            (Ok(output), _) if output.failed() => FetchError::Failed(output.error_text()),
            (Ok(_), Some(file)) => return Ok(file.clone()),
            (Ok(_), None) => FetchError::Failed(format!("yt-dlp wrote no {video_id}.webm or .m4a in {}", dir.display())),
            (Err(error), _) => error,
        };
        // A killed or failed download must not leave gigabytes behind (a livestream did once).
        for file in files.iter().chain(&partials) {
            let _ = std::fs::remove_file(file);
        }
        Err(failure)
    }
}

/// The yt-dlp the app keeps for its whole life, provisioned ([`YtDlp::new`]) by the first `download`,
/// never earlier (`known` runs nothing). A failed provisioning is that call's error and
/// leaves it unprovisioned: a session ends on that error, so each session tries at most once and the
/// next session tries again.
pub struct OnDemandYtDlp(OnDemand<YtDlp, FetchError>);

impl OnDemandYtDlp {
    /// Provisions nothing: the binary lives in `<cache>/bin`.
    pub fn new(cache: PathBuf) -> Self {
        Self(OnDemand::new(move || {
            let cache = cache.clone();
            Box::pin(async move {
                let started = std::time::Instant::now();
                let ytdlp = YtDlp::new(&cache).await?;
                tracing::info!(at_ms = crate::timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "yt-dlp ready");
                Ok(ytdlp)
            })
        }))
    }
}

#[async_trait::async_trait]
impl AudioDownload for OnDemandYtDlp {
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        known_youtube_video(video_id)
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        self.0.get().await?.download(video_id, dir).await
    }
}
