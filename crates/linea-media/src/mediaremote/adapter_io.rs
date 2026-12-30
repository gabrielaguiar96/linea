//! The adapter process: `stream` feeds the cache; `get` re-reads after a seek; `send`/`seek` act.
//! The stream runs behind a watchdog, so it dies with the app even when the app crashes.
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use linea_core::playback::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};

use super::apple_events::{takes_a_volume, MacMixer};
use super::stream::{run_stream, spawn_adapter, StreamControl};
use super::{adapter_args, needs_recheck, now_playing_from_payload, payload_from_stream_line, process_runs, AdapterPaths, Feed, RecheckGate, SOURCE_PREFIX};
use crate::latest::{now_ms, Latest};
use crate::own::{is_own_session, OwnIdentity};
use crate::volume::Kept;
use crate::wake::Wake;

const PERL: &str = "/usr/bin/perl";
/// After a seek, re-read with `get` at +0.5 s, +1.5 s and +3 s.
const RECHECK_AFTER_MS: [u64; 3] = [500, 1_000, 1_500];

fn script_args(paths: &AdapterPaths, args: &[&str]) -> Vec<String> {
    let mut all = vec![paths.script.to_string_lossy().into_owned(), paths.framework.to_string_lossy().into_owned()];
    all.extend(args.iter().map(|a| a.to_string()));
    all
}

/// A short-lived adapter command (`get`, `send`, `seek`).
fn adapter(paths: &AdapterPaths, args: &[&str]) -> Command {
    let mut command = Command::new(PERL);
    command.args(script_args(paths, args)).stdin(Stdio::null()).stderr(Stdio::null());
    command
}

struct Shared {
    paths: AdapterPaths,
    feed: Feed,
    control: Arc<StreamControl>,
    rechecks: RecheckGate,
}

impl Shared {
    /// The process whose volume is that of `track`'s player, of an app that takes one.
    fn turns(&self, track: &NowPlaying) -> Option<i32> {
        takes_a_volume(&track.source).then(|| self.feed.pid_of(track))??.try_into().ok()
    }
}

/// Re-read with `get` after a seek. A newer recheck replaces this one; a stop ends it.
fn spawn_recheck(shared: Arc<Shared>) {
    let generation = shared.rechecks.begin();
    std::thread::spawn(move || {
        for wait in RECHECK_AFTER_MS {
            if !shared.control.sleep(Duration::from_millis(wait)) || !shared.rechecks.is_current(generation) {
                return;
            }
            let Ok(output) = adapter(&shared.paths, &["get", "--micros", "--no-artwork"]).output() else { return };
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
    kept: Kept<MacMixer>,
}

impl MediaRemoteSource {
    /// `None` when the adapter is not at `paths`. `may_ask`: the person may be asked about another app's volume.
    pub fn start(paths: AdapterPaths, own: OwnIdentity, may_ask: bool) -> Option<Arc<Self>> {
        if !paths.present() {
            tracing::warn!("no system source: mediaremote-adapter missing at {}, {}", paths.framework.display(), paths.script.display());
            return None;
        }
        tracing::info!("mediaremote adapter: {}", paths.framework.display());
        let shared = Arc::new(Shared { paths, feed: Feed::new(Latest::event_driven(own), Box::new(process_runs)), control: Arc::default(), rechecks: RecheckGate::default() });
        let (reader, heard) = (shared.clone(), Wake::default());
        let changed = heard.clone();
        let spawned = std::thread::Builder::new().name("linea-media-mediaremote".into()).spawn(move || {
            let stream_args = script_args(&reader.paths, &["stream", "--no-diff", "--micros", "--no-artwork"]);
            let on_line = |line: &str| {
                let Some(payload) = payload_from_stream_line(line) else { return };
                let read_at = now_ms();
                let track = now_playing_from_payload(&payload, read_at);
                let latest = &reader.feed.latest;
                if track.as_ref().is_some_and(|next| !is_own_session(next, latest.own()) && needs_recheck(latest.current().as_ref(), next)) {
                    spawn_recheck(reader.clone());
                }
                reader.feed.report(&payload, track, read_at);
                changed.ring();
            };
            let on_exit = || reader.feed.stopped(now_ms());
            run_stream(reader.control.clone(), || spawn_adapter(PERL, &stream_args), on_line, on_exit);
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start the mediaremote reader");
            return None;
        }
        let plays = shared.clone();
        let who = move || plays.feed.current(now_ms()).and_then(|track| Some((plays.turns(&track)?, track.playing)));
        let kept = Kept::start(MacMixer { may_ask }, Box::new(who), heard);
        Some(Arc::new(Self { shared, kept }))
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

    fn answered(&self) -> bool {
        self.shared.feed.latest.answered()
    }

    fn release(&self) -> bool {
        self.shared.feed.latest.release()
    }

    /// The track comes as events, seen or not; the volume does not.
    fn watched(&self, seen: bool) {
        self.kept.wake.watched(seen);
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        let track = self.current();
        let volume = track.as_ref().and_then(|track| self.kept.volume.of(&self.shared.turns(track)?));
        (track, volume)
    }

    fn ask_volume(&self) -> Option<u8> {
        self.kept.volume.ask()
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.kept.volume.set(percent)
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        if !self.current().is_some_and(|np| np.source.starts_with(SOURCE_PREFIX)) {
            return false;
        }
        let args = adapter_args(action);
        let applied = adapter(&self.shared.paths, &args.iter().map(String::as_str).collect::<Vec<_>>())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if applied && matches!(action, PlaybackAction::Seek(_)) {
            spawn_recheck(self.shared.clone());
        }
        applied
    }
}
