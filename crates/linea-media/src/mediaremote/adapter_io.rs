//! The adapter process: `stream` feeds the cache; `get` re-reads after a seek; `send`/`seek` act.
//! The stream child dies with the source (killed on drop) and restarts with backoff if it exits.
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};

use super::{adapter_args, needs_recheck, now_playing_from_payload, payload_from_stream_line, restart_delay, SOURCE_PREFIX};
use crate::latest::{now_ms, Latest};

const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const SCRIPT: &str = "mediaremote-adapter.pl";
/// After a seek, re-read with `get` at +0.5 s, +1.5 s and +3 s.
const RECHECK_AFTER_MS: [u64; 3] = [500, 1_000, 1_500];
/// A stream that lived this long was healthy: the next restart starts from the shortest wait.
const HEALTHY_RUN: Duration = Duration::from_secs(30);

/// `$LINEA_MEDIAREMOTE_DIR`, when it holds the framework and the script.
fn adapter_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LINEA_MEDIAREMOTE_DIR")?);
    (dir.join(FRAMEWORK).is_dir() && dir.join(SCRIPT).is_file()).then_some(dir)
}

fn adapter(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("/usr/bin/perl");
    command.arg(dir.join(SCRIPT)).arg(dir.join(FRAMEWORK)).args(args).stdin(Stdio::null()).stderr(Stdio::null());
    command
}

/// Re-read with `get` after a seek and keep any report at least as fresh as the cached one.
fn spawn_recheck(dir: PathBuf, latest: Latest) {
    std::thread::spawn(move || {
        for wait in RECHECK_AFTER_MS {
            std::thread::sleep(Duration::from_millis(wait));
            let Ok(output) = adapter(&dir, &["get", "--micros", "--no-artwork"]).output() else { return };
            let Ok(payload) = serde_json::from_slice(&output.stdout) else { continue };
            let read_at = now_ms();
            let Some(fresh) = now_playing_from_payload(&payload, read_at) else { continue };
            if latest.current().is_none_or(|cached| fresh.position_at_ms >= cached.position_at_ms) {
                latest.update(Ok(vec![fresh]), read_at);
            }
        }
    });
}

/// Run `stream` until the source stops; restart it with backoff when it exits.
fn run_stream(dir: PathBuf, latest: Latest, child_slot: Arc<Mutex<Option<Child>>>, stop: Arc<AtomicBool>) {
    let mut attempt = 0;
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let spawned = adapter(&dir, &["stream", "--no-diff", "--micros", "--no-artwork"]).stdout(Stdio::piped()).spawn();
        match spawned {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                *child_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
                for line in stdout.map(BufReader::new).into_iter().flat_map(|reader| reader.lines()).map_while(Result::ok) {
                    let Some(payload) = payload_from_stream_line(&line) else { continue };
                    let read_at = now_ms();
                    let track = now_playing_from_payload(&payload, read_at);
                    if track.as_ref().is_some_and(|next| needs_recheck(latest.current().as_ref(), next)) {
                        spawn_recheck(dir.clone(), latest.clone());
                    }
                    latest.update(Ok(track.into_iter().collect()), read_at);
                }
                if let Some(mut child) = child_slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            Err(error) => tracing::warn!(%error, "cannot start mediaremote-adapter"),
        }
        if stop.load(Ordering::SeqCst) {
            return;
        }
        latest.update(Err("mediaremote-adapter stopped".into()), now_ms());
        if started.elapsed() >= HEALTHY_RUN {
            attempt = 0;
        }
        std::thread::sleep(restart_delay(attempt));
        attempt = attempt.saturating_add(1);
    }
}

/// The macOS source: the adapter's `stream`, kept in a cache.
pub struct MediaRemoteSource {
    dir: PathBuf,
    latest: Latest,
    child: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
}

impl MediaRemoteSource {
    /// `None` when `$LINEA_MEDIAREMOTE_DIR` does not hold the adapter (bundling it is plan 8).
    pub fn start() -> Option<Arc<Self>> {
        let Some(dir) = adapter_dir() else {
            tracing::warn!("LINEA_MEDIAREMOTE_DIR does not hold mediaremote-adapter: no system source");
            return None;
        };
        let source = Arc::new(Self {
            dir: dir.clone(),
            latest: Latest::default(),
            child: Arc::default(),
            stop: Arc::default(),
        });
        let (latest, child, stop) = (source.latest.clone(), source.child.clone(), source.stop.clone());
        let spawned = std::thread::Builder::new().name("linea-media-mediaremote".into()).spawn(move || run_stream(dir, latest, child, stop));
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start the mediaremote reader");
            return None;
        }
        Some(source)
    }
}

impl Drop for MediaRemoteSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl NowPlayingSource for MediaRemoteSource {
    fn name(&self) -> &'static str {
        "mediaremote"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.latest.current()
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        if !self.current().is_some_and(|np| np.source.starts_with(SOURCE_PREFIX)) {
            return false;
        }
        let args = adapter_args(action);
        let applied = adapter(&self.dir, &args.iter().map(String::as_str).collect::<Vec<_>>())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if applied && matches!(action, PlaybackAction::Seek(_)) {
            spawn_recheck(self.dir.clone(), self.latest.clone());
        }
        applied
    }
}
