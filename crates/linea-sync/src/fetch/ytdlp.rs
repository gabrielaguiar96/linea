//! yt-dlp: the pinned binary (downloaded and verified on first use), the fixed command lines, and a
//! runner whose processes die with Linea and with a dropped call.
use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_proc::{spawn_guarded, Guarded};

use linea_core::youtube::is_video_id;

use super::{AudioDownload, FetchError, Subtitles};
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
/// What yt-dlp prints (an `ERROR:` line with both, in this order) when YouTube takes this network for a
/// robot: "Sign in to confirm you’re not a bot", with either apostrophe. No update and no retry helps.
const ROBOT: [&str; 2] = ["confirm you", "not a bot"];
/// After YouTube asked for that, nothing is downloaded for this long: asking again keeps it asking.
const ROBOT_PAUSE_SECS: u64 = 30 * 60;
/// Next to the binary, two locks that hold between processes, since nothing stops a second Linea from
/// running with the same cache; the system frees them when their process ends, however it ends.
/// `IN_USE` is shared by the downloads and exclusive while the binary is replaced; `UPDATING` is held
/// by an update from its start to its end.
const IN_USE: &str = "yt-dlp.in-use.lock";
const UPDATING: &str = "yt-dlp.updating.lock";
/// How long a lock that should be free is waited for. A download in progress takes longer.
const LOCK_WAIT: Duration = Duration::from_millis(500);
/// Next to the binary: the directory of the copy an update works on, and that copy, updated and
/// checked, waiting for no download to be using the binary it replaces.
const UPDATE_DIR: &str = "yt-dlp.update";
const READY: &str = "yt-dlp.ready";
/// Written next to the binary: when `-U` last ended (Unix seconds).
const UPDATE_STAMP: &str = "yt-dlp.last-update";
/// Written next to the binary: when YouTube last took us for a robot (Unix seconds). A download that
/// began after it and works removes it.
const ROBOT_STAMP: &str = "yt-dlp.robot";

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

/// The captions somebody wrote for the video in `lang` or in one of its kinds (`en-US`, or a named one), never the automatic
/// ones, each in a file `<id>.<lang>.json3`. Nothing is asked in another language.
pub(crate) fn subtitles_args(video_id: &str, lang: &str, dir: &Path) -> Vec<String> {
    let flags = ["--skip-download", "--write-subs", "--no-write-auto-subs", "--sub-format", "json3", "--sub-langs"];
    let mut args: Vec<String> = flags.into_iter().map(String::from).collect();
    args.push(format!("{lang},{lang}-.*"));
    args.extend(["--no-js-runtimes", "--no-warnings", "-o"].map(String::from));
    args.push(dir.join(video_id).display().to_string());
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
    is_video_id(id).then(|| Some(id.to_string())).ok_or_else(|| FetchError::BadVideoId(id.to_string()))
}

/// Whether the last update ran 24 h ago or more (or never, or the clock moved back).
pub(crate) fn update_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|last| now < last || now - last >= UPDATE_EVERY_SECS)
}

/// Whether downloads are still paused after YouTube took us for a robot at `refused`. A clock moved
/// back to before it pauses nothing: the mark must not hold for as long as the clock went back
/// ([`downloads_paused`] deletes it, so that it does not come back into force either).
pub(crate) fn robot_pause(refused: Option<u64>, now: u64) -> bool {
    refused.is_some_and(|refused| refused <= now && now - refused < ROBOT_PAUSE_SECS)
}

/// The time written in the mark `name` of the directory `bin`; `None` without a readable one.
async fn read_stamp(bin: &Path, name: &str) -> Option<u64> {
    tokio::fs::read_to_string(bin.join(name)).await.ok()?.trim().parse().ok()
}

/// Writes the mark `name` whole or not at all: a half-written one would read as none.
async fn write_stamp(bin: &Path, name: &str, at: u64) -> std::io::Result<()> {
    let (dir, path) = (bin.to_path_buf(), bin.join(name));
    let write = move || {
        let mut part = tempfile::NamedTempFile::new_in(dir)?;
        part.write_all(at.to_string().as_bytes())?;
        part.persist(path).map_err(|e| e.error).map(drop)
    };
    tokio::task::spawn_blocking(write).await.map_err(std::io::Error::other)?
}

/// Whether the downloads of the directory `bin` are paused ([`robot_pause`]). A mark from the future
/// is deleted when seen.
async fn downloads_paused(bin: &Path) -> bool {
    // The clock is read each time: the mark may be written anew in between.
    let from_the_future = |refused: u64| refused > unix_now();
    let mut refused = read_stamp(bin, ROBOT_STAMP).await;
    if refused.is_some_and(from_the_future) {
        forget_robot(bin, from_the_future).await;
        refused = read_stamp(bin, ROBOT_STAMP).await;
    }
    robot_pause(refused, unix_now())
}

/// Deletes the robot mark if its time is `stale`, as read again with nobody in this process writing it.
async fn forget_robot(bin: &Path, stale: impl Fn(u64) -> bool) {
    let mark = bin.join(ROBOT_STAMP);
    let _only_caller = lock_target(&mark).await;
    if read_stamp(bin, ROBOT_STAMP).await.is_some_and(stale) {
        let _ = tokio::fs::remove_file(mark).await;
    }
}

/// The lock file `path`, held until the `File` is dropped; `None` when it is still taken after `wait`.
async fn lock(path: PathBuf, shared: bool, wait: Duration) -> std::io::Result<Option<File>> {
    let file = File::options().create(true).truncate(false).write(true).open(path)?;
    let until = tokio::time::Instant::now() + wait;
    loop {
        match if shared { file.try_lock_shared() } else { file.try_lock() } {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if tokio::time::Instant::now() >= until => return Ok(None),
            Err(TryLockError::WouldBlock) => tokio::time::sleep(Duration::from_millis(25)).await,
        }
    }
}

pub(crate) fn unix_now() -> u64 {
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

    /// YouTube takes this network for a robot ([`ROBOT`]).
    fn robot(&self) -> bool {
        let [confirm, bot] = ROBOT;
        let asked = |line: &str| line.split_once(confirm).is_some_and(|(_, rest)| rest.contains(bot));
        self.stderr.lines().any(|line| line.starts_with("ERROR:") && asked(line))
    }

    /// yt-dlp's extractor is out of date: an `ERROR: [youtube]` line (not text that merely mentions it)
    /// that is no refusal of any kind.
    fn extraction_failed(&self) -> bool {
        !self.robot() && !self.refused() && self.stderr.lines().any(|line| line.starts_with(EXTRACTION_ERROR))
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
/// `partials`: the files the process may still be writing while it dies. `held`, the lock on the binary it
/// runs, goes last: until then it may still be running.
struct Job {
    process: Option<Guarded>,
    partials: Vec<PathBuf>,
    held: Option<Arc<File>>,
}

impl Job {
    /// The process and `partials` taken out of the job, as a closure that stops one and deletes the others.
    fn stopper(&mut self) -> impl FnOnce() + Send + 'static {
        let (process, partials, held) = (self.process.take(), std::mem::take(&mut self.partials), self.held.take());
        move || {
            drop(process);
            for file in partials {
                let _ = std::fs::remove_file(file);
            }
            drop(held);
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
#[derive(Clone)]
pub struct YtDlp {
    bin: PathBuf,
    /// How long a download may run, the captions' too: `DOWNLOAD_TIMEOUT`.
    limit: Duration,
}

impl YtDlp {
    /// The pinned binary in `<cache>/bin`, downloaded first when missing.
    pub async fn new(cache: &Path) -> Result<Self, FetchError> {
        Ok(Self::with_binary(ensure_ytdlp(cache).await?))
    }

    /// A yt-dlp that is already in place.
    pub fn with_binary(bin: PathBuf) -> Self {
        Self { bin, limit: DOWNLOAD_TIMEOUT }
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

    /// The directory of the binary and of its marks.
    fn dir(&self) -> &Path {
        self.bin.parent().unwrap_or(Path::new(""))
    }

    /// One run of the binary with `args`, the one an update left ready if there is one.
    async fn run(&self, args: &[String], limit: Duration, partials: &[PathBuf]) -> Result<Output, FetchError> {
        self.settle_update().await;
        let in_use = match lock(self.dir().join(IN_USE), true, limit).await {
            Ok(Some(lock)) => Some(Arc::new(lock)),
            Ok(None) => return Err(FetchError::Timeout(limit.as_secs())),
            Err(error) => {
                // No lock here, so no update either: it needs one to replace the binary.
                tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot mark yt-dlp as in use");
                None
            }
        };
        Self::run_binary(&self.bin, args, limit, partials, in_use).await
    }

    /// One run of `bin` with `args`, killed after `limit`, or when the call is dropped; `held` is held until
    /// it ended.
    async fn run_binary(bin: &Path, args: &[String], limit: Duration, partials: &[PathBuf], held: Option<Arc<File>>) -> Result<Output, FetchError> {
        let mut command = Command::new(bin);
        command.args(args);
        let mut process = spawn_guarded(&mut command, Stdio::piped(), Stdio::piped())?;
        let (out_pipe, err_pipe) = (process.take_stdout(), process.take_stderr());
        // The job exists before the readers: if one cannot start, the process is stopped with it.
        let mut job = Job { process: Some(process), partials: partials.to_vec(), held };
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

    /// The download: `run`, and what its failure asks for.
    /// - YouTube takes us for a robot: over at once, and downloads pause ([`robot_pause`]).
    /// - A refusal (`HTTP Error 403`): one more try, after the files of the refused one (`files`) are
    ///   deleted. The owner's rule (2026-12-15) for a transient refusal,
    ///   measured at about 1 in 6 downloads: a retry fails alone with about the same odds, so both fail
    ///   in about 1 in 36. Never on another error.
    /// - An extraction error (YouTube changed): over at once, and yt-dlp updates itself behind
    ///   ([`YtDlp::update`]), for the next songs.
    ///
    /// So a call runs yt-dlp at most twice, and never waits for `-U`.
    async fn run_download(&self, args: &[String], limit: Duration, partials: &[PathBuf], files: &[PathBuf]) -> Result<Output, FetchError> {
        let mut output = self.run(args, limit, partials).await?;
        if output.refused() && !output.robot() {
            tracing::warn!(at_ms = crate::timeline::at_ms(), error = %output.error_text(), "yt-dlp was refused: one more try");
            for file in files.iter().chain(partials) {
                let _ = std::fs::remove_file(file);
            }
            output = self.run(args, limit, partials).await?;
        }
        self.heed(&output).await;
        Ok(output)
    }

    /// What a run's failure asks for, whatever it was asked: the pause of a robot, the update of an extractor out of date.
    async fn heed(&self, output: &Output) {
        if output.robot() {
            tracing::warn!(at_ms = crate::timeline::at_ms(), pause_s = ROBOT_PAUSE_SECS, "YouTube takes us for a robot: downloads paused");
            let _only_caller = lock_target(&self.dir().join(ROBOT_STAMP)).await;
            if let Err(error) = write_stamp(self.dir(), ROBOT_STAMP, unix_now()).await {
                tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot record the pause of the downloads");
            }
        } else if output.extraction_failed() {
            // On its own task: it outlives this call and its session.
            let ytdlp = self.clone();
            tokio::spawn(async move { ytdlp.update().await });
        }
    }

    /// `yt-dlp -U`, at most once per 24 h, on a copy: the binary itself is only ever replaced whole, by
    /// one that runs, while no download is using it.
    pub(super) async fn update(&self) {
        let updating = match lock(self.dir().join(UPDATING), false, LOCK_WAIT).await {
            Ok(Some(lock)) => Arc::new(lock),
            Ok(None) => return tracing::info!(at_ms = crate::timeline::at_ms(), "yt-dlp is already updating"),
            Err(error) => return tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot lock the yt-dlp update"),
        };
        let last = read_stamp(self.dir(), UPDATE_STAMP).await;
        if !update_due(last, unix_now()) {
            return tracing::info!(at_ms = crate::timeline::at_ms(), last = ?last, "yt-dlp -U not due: no update");
        }
        match self.update_copy(&updating).await {
            Ok(()) => tracing::info!(at_ms = crate::timeline::at_ms(), "yt-dlp updated itself"),
            Err(error) => tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "yt-dlp -U failed"),
        }
        let _ = tokio::fs::remove_dir_all(self.dir().join(UPDATE_DIR)).await;
        // After it, whatever came of it: a failing or hanging `-U` is not repeated before tomorrow, and
        // one that Linea's end cut short is.
        if let Err(error) = write_stamp(self.dir(), UPDATE_STAMP, unix_now()).await {
            tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot record the yt-dlp update time");
        }
        self.install_ready().await;
    }

    /// `-U` on a copy of the binary, which becomes the [`READY`] one if it then runs. Each process holds
    /// `updating` too: cut short, it may still be writing the copy while it dies.
    async fn update_copy(&self, updating: &Arc<File>) -> Result<(), FetchError> {
        let dir = self.dir().join(UPDATE_DIR);
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await?;
        // The binary's own name: Windows runs only an `.exe`.
        let copy = dir.join(self.bin.file_name().unwrap_or_default());
        tokio::fs::copy(&self.bin, &copy).await?;
        for (arg, limit) in [("-U", UPDATE_TIMEOUT), ("--version", UPDATE_TIMEOUT)] {
            let output = Self::run_binary(&copy, &[arg.to_string()], limit, &[], Some(updating.clone())).await?;
            if output.failed() {
                return Err(FetchError::Failed(format!("{arg}: {}", output.error_text())));
            }
            // `-U` wrote a new file.
            make_executable(&copy)?;
        }
        tokio::fs::rename(&copy, self.dir().join(READY)).await?;
        Ok(())
    }

    /// What an earlier update left: the copy of one that never ended is deleted, and a ready one takes
    /// the binary's place.
    async fn settle_update(&self) {
        let abandoned = self.dir().join(UPDATE_DIR);
        if abandoned.exists() {
            if let Ok(Some(_updating)) = lock(self.dir().join(UPDATING), false, Duration::ZERO).await {
                let _ = tokio::fs::remove_dir_all(abandoned).await;
            }
        }
        self.install_ready().await;
    }

    /// The [`READY`] copy, if there is one, takes the binary's place, unless a download is using it: then
    /// the next download tries.
    async fn install_ready(&self) {
        let ready = self.dir().join(READY);
        if !ready.exists() {
            return;
        }
        let installed = match lock(self.dir().join(IN_USE), false, LOCK_WAIT).await {
            Ok(Some(_nobody_else)) => std::fs::rename(&ready, &self.bin),
            Ok(None) => return tracing::info!(at_ms = crate::timeline::at_ms(), "yt-dlp is in use: the update waits for the next download"),
            Err(error) => Err(error),
        };
        match installed {
            Ok(()) => tracing::info!(at_ms = crate::timeline::at_ms(), "the updated yt-dlp is in place"),
            // Another call may have put it in place in the meantime.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(at_ms = crate::timeline::at_ms(), %error, "cannot put the updated yt-dlp in place"),
        }
    }
}

#[async_trait::async_trait]
impl Subtitles for YtDlp {
    async fn subtitles(&self, video_id: &str, lang: &str) -> Result<Vec<String>, FetchError> {
        check_video_id(video_id)?;
        if self.paused().await {
            return Err(FetchError::Robot);
        }
        let dir = tempfile::tempdir()?;
        let output = self.run(&subtitles_args(video_id, lang, dir.path()), self.limit, &[]).await?;
        self.heed(&output).await;
        if output.robot() {
            return Err(FetchError::Robot);
        }
        if output.failed() {
            return Err(FetchError::Failed(output.error_text()));
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.path())?.filter_map(|entry| Some(entry.ok()?.path())).collect();
        files.retain(|file| file.extension().is_some_and(|ext| ext == "json3"));
        files.sort();
        Ok(files.iter().map(std::fs::read_to_string).collect::<Result<_, _>>()?)
    }
}

#[async_trait::async_trait]
impl AudioDownload for YtDlp {
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        known_youtube_video(video_id)
    }

    async fn paused(&self) -> bool {
        downloads_paused(self.dir()).await
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        check_video_id(video_id)?;
        if self.paused().await {
            return Err(FetchError::Robot);
        }
        let began = unix_now();
        let files = audio_paths(dir, video_id);
        let partials = partial_files(&files);
        let result = self.run_download(&download_args(video_id, dir), self.limit, &partials, &files).await;
        let written = files.iter().find(|file| file.is_file()).cloned();
        let failure = match (result, &written) {
            (Ok(output), _) if output.robot() => FetchError::Robot,
            (Ok(output), _) if output.failed() => FetchError::Failed(output.error_text()),
            (Ok(_), Some(file)) => {
                // Not the mark of a download refused while this one ran.
                forget_robot(self.dir(), |refused| refused < began).await;
                return Ok(file.clone());
            }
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

/// The yt-dlp the app keeps for its whole life, provisioned ([`YtDlp::new`]) by the first `download`
/// that is not paused, never earlier (`known` runs nothing). A failed provisioning is that call's error and
/// leaves it unprovisioned: a session ends on that error, so each session tries at most once and the
/// next session tries again.
pub struct OnDemandYtDlp {
    ytdlp: OnDemand<YtDlp, FetchError>,
    /// `<cache>/bin`: the marks of earlier runs are there before yt-dlp is provisioned.
    dir: PathBuf,
}

impl OnDemandYtDlp {
    /// Provisions nothing: the binary lives in `<cache>/bin`.
    pub fn new(cache: PathBuf) -> Self {
        let dir = cache.join("bin");
        let ytdlp = OnDemand::new(move || {
            let cache = cache.clone();
            Box::pin(async move {
                let started = std::time::Instant::now();
                let ytdlp = YtDlp::new(&cache).await?;
                tracing::info!(at_ms = crate::timeline::at_ms(), ms = started.elapsed().as_millis() as u64, "yt-dlp ready");
                Ok(ytdlp)
            })
        });
        Self { ytdlp, dir }
    }
}

#[async_trait::async_trait]
impl Subtitles for OnDemandYtDlp {
    async fn subtitles(&self, video_id: &str, lang: &str) -> Result<Vec<String>, FetchError> {
        if self.paused().await {
            return Err(FetchError::Robot);
        }
        self.ytdlp.get().await?.subtitles(video_id, lang).await
    }
}

#[async_trait::async_trait]
impl AudioDownload for OnDemandYtDlp {
    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        known_youtube_video(video_id)
    }

    async fn paused(&self) -> bool {
        downloads_paused(&self.dir).await
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        if self.paused().await {
            return Err(FetchError::Robot);
        }
        self.ytdlp.get().await?.download(video_id, dir).await
    }
}
