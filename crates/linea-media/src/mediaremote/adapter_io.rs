//! The adapter process: `stream` feeds the cache; `get` re-reads after a seek; `send`/`seek` act.
//! The stream runs behind a watchdog, so it dies with the app even when the app crashes.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};

use super::stream::{run_stream, spawn_adapter, StreamControl};
use super::{adapter_args, needs_recheck, now_playing_from_payload, payload_from_stream_line, Feed, RecheckGate, SOURCE_PREFIX};
use crate::latest::{now_ms, Latest};
use crate::own::{is_own_session, OwnIdentity};

/// Whether process `pid` still runs (`kill -0`; the app's own processes are the user's).
fn running(pid: u32) -> bool {
    Command::new("/bin/kill").args(["-0", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success())
}

const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const SCRIPT: &str = "mediaremote-adapter.pl";
const PERL: &str = "/usr/bin/perl";
/// After a seek, re-read with `get` at +0.5 s, +1.5 s and +3 s.
const RECHECK_AFTER_MS: [u64; 3] = [500, 1_000, 1_500];

/// `$LINEA_MEDIAREMOTE_DIR`, when it holds the framework and the script.
fn adapter_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LINEA_MEDIAREMOTE_DIR")?);
    (dir.join(FRAMEWORK).is_dir() && dir.join(SCRIPT).is_file()).then_some(dir)
}

fn script_args(dir: &Path, args: &[&str]) -> Vec<String> {
    let mut all = vec![dir.join(SCRIPT).to_string_lossy().into_owned(), dir.join(FRAMEWORK).to_string_lossy().into_owned()];
    all.extend(args.iter().map(|a| a.to_string()));
    all
}

/// A short-lived adapter command (`get`, `send`, `seek`).
fn adapter(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(PERL);
    command.args(script_args(dir, args)).stdin(Stdio::null()).stderr(Stdio::null());
    command
}

struct Shared {
    dir: PathBuf,
    feed: Feed,
    control: Arc<StreamControl>,
    rechecks: RecheckGate,
}

/// Re-read with `get` after a seek. A newer recheck replaces this one; a stop ends it.
fn spawn_recheck(shared: Arc<Shared>) {
    let generation = shared.rechecks.begin();
    std::thread::spawn(move || {
        for wait in RECHECK_AFTER_MS {
            if !shared.control.sleep(Duration::from_millis(wait)) || !shared.rechecks.is_current(generation) {
                return;
            }
            let Ok(output) = adapter(&shared.dir, &["get", "--micros", "--no-artwork"]).output() else { return };
            let Ok(payload) = serde_json::from_slice(&output.stdout) else { continue };
            if let Some(fresh) = now_playing_from_payload(&payload, now_ms()) {
                shared.feed.latest.refresh_if_newer(fresh);
            }
        }
    });
}

/// The macOS source: the adapter's `stream`, kept in a cache.
pub struct MediaRemoteSource {
    shared: Arc<Shared>,
}

impl MediaRemoteSource {
    /// `None` when `$LINEA_MEDIAREMOTE_DIR` does not hold the adapter (bundling it is plan 8).
    pub fn start() -> Option<Arc<Self>> {
        let Some(dir) = adapter_dir() else {
            tracing::warn!("LINEA_MEDIAREMOTE_DIR does not hold mediaremote-adapter: no system source");
            return None;
        };
        let shared = Arc::new(Shared { dir, feed: Feed::new(Latest::event_driven(OwnIdentity::current()), Box::new(running)), control: Arc::default(), rechecks: RecheckGate::default() });
        let reader = shared.clone();
        let spawned = std::thread::Builder::new().name("linea-media-mediaremote".into()).spawn(move || {
            let stream_args = script_args(&reader.dir, &["stream", "--no-diff", "--micros", "--no-artwork"]);
            let on_line = |line: &str| {
                let Some(payload) = payload_from_stream_line(line) else { return };
                let read_at = now_ms();
                let track = now_playing_from_payload(&payload, read_at);
                let latest = &reader.feed.latest;
                if track.as_ref().is_some_and(|next| !is_own_session(next, latest.own()) && needs_recheck(latest.current().as_ref(), next)) {
                    spawn_recheck(reader.clone());
                }
                reader.feed.report(&payload, track, read_at);
            };
            let on_exit = || reader.feed.stopped(now_ms());
            run_stream(reader.control.clone(), || spawn_adapter(PERL, &stream_args), on_line, on_exit);
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start the mediaremote reader");
            return None;
        }
        Some(Arc::new(Self { shared }))
    }
}

impl Drop for MediaRemoteSource {
    fn drop(&mut self) {
        self.shared.control.stop();
    }
}

impl NowPlayingSource for MediaRemoteSource {
    fn name(&self) -> &'static str {
        "mediaremote"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.shared.feed.current(now_ms())
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        if !self.current().is_some_and(|np| np.source.starts_with(SOURCE_PREFIX)) {
            return false;
        }
        let args = adapter_args(action);
        let applied = adapter(&self.shared.dir, &args.iter().map(String::as_str).collect::<Vec<_>>())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if applied && matches!(action, PlaybackAction::Seek(_)) {
            spawn_recheck(self.shared.clone());
        }
        applied
    }
}
