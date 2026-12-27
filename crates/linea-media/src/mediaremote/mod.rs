//! macOS: the system now-playing session (MediaRemote), read through mediaremote-adapter, the
//! only working path since macOS 15.4 (BSD-3, see THIRD_PARTY.md). `/usr/bin/perl` runs the
//! adapter script with its framework. The clock is the adapter's `timestamp`. The parser is
//! pure and builds everywhere; the process talk is macOS-only.

// The parser is only called by this platform's reader; elsewhere it is exercised by the tests.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(target_os = "macos")]
mod adapter_io;
#[cfg(target_os = "macos")]
mod apple_events;
mod paths;
#[cfg(unix)]
mod stream;
#[cfg(all(test, unix))]
mod stream_tests;
#[cfg(test)]
mod tests;

#[cfg(target_os = "macos")]
pub use adapter_io::MediaRemoteSource;
pub use paths::AdapterPaths;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use linea_core::playback::{NowPlaying, PlaybackAction};
use serde_json::Value;

use crate::latest::Latest;
use crate::own::is_own_session;

const SOURCE_PREFIX: &str = "mediaremote:";
/// `mediaremote:com.apple.Music` → `com.apple.Music`; `None` for another platform's source.
pub(crate) fn bundle_of(source: &str) -> Option<&str> {
    source.strip_prefix(SOURCE_PREFIX)
}

/// A position this far from where the previous report predicts is a seek, not drift.
const SEEK_JUMP_MS: u64 = 1_000;

fn text(payload: &Value, key: &str) -> Option<String> {
    payload.get(key).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

fn micros_to_ms(payload: &Value, key: &str) -> Option<u64> {
    payload.get(key).and_then(Value::as_f64).filter(|v| *v >= 0.0).map(|us| (us / 1_000.0) as u64)
}

/// A `get --micros` / `stream --no-diff --micros` payload, read at unix ms `read_at_ms`, as a
/// track. `None` for an empty payload, an advertisement, or no title.
pub(crate) fn now_playing_from_payload(payload: &Value, read_at_ms: u64) -> Option<NowPlaying> {
    if payload.get("isAdvertisement").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let title = text(payload, "title")?;
    let bundle = text(payload, "bundleIdentifier").unwrap_or_default();
    Some(NowPlaying {
        source: format!("{SOURCE_PREFIX}{bundle}"),
        title,
        artist: text(payload, "artist").unwrap_or_default(),
        album: text(payload, "album"),
        duration_ms: micros_to_ms(payload, "durationMicros").filter(|ms| *ms > 0),
        position_ms: micros_to_ms(payload, "elapsedTimeMicros").unwrap_or(0),
        // The player's own date for its elapsed time (Chrome: its last event) beats the moment the
        // info reached MediaRemote, which trails it by 129-386 ms (measured on the Mac CI).
        position_at_ms: ["playbackDateEpochMicros", "timestampEpochMicros"]
            .iter()
            .find_map(|key| micros_to_ms(payload, key).filter(|ms| *ms > 0))
            .unwrap_or(read_at_ms),
        playing: payload.get("playing").and_then(Value::as_bool).unwrap_or(false),
        video_id: None,
        rate_permille: None,
    })
}

/// The payload of one `stream` line; `None` for anything that is not a data line.
pub(crate) fn payload_from_stream_line(line: &str) -> Option<Value> {
    let mut message: Value = serde_json::from_str(line.trim()).ok()?;
    (message.get("type").and_then(Value::as_str) == Some("data")).then(|| message.get_mut("payload").map(Value::take))?
}

/// Same track, and the new position is more than a second away from where the previous report
/// predicts: a seek. MediaRemote has reported a wrong position after a seek until the next
/// event (spike, results/clock.md), so a seek triggers fresh `get` reads.
pub(crate) fn needs_recheck(previous: Option<&NowPlaying>, next: &NowPlaying) -> bool {
    let Some(previous) = previous else { return false };
    if previous.source != next.source || previous.title != next.title || previous.artist != next.artist {
        return false;
    }
    previous.position_now(next.position_at_ms).abs_diff(next.position_ms) > SEEK_JUMP_MS
}

/// Wait before restart `attempt` (0-based) of a dead adapter: 1, 2, 4, 8 s, then every 30 s
/// (the rule lives in `linea-proc`, shared with the other supervised children).
pub(crate) fn restart_delay(attempt: u32) -> Duration {
    linea_proc::restart_delay(attempt)
}

/// The adapter command for a transport action (MediaRemote command ids: 0 play, 1 pause,
/// 4 next, 5 previous; `seek` takes microseconds).
pub(crate) fn adapter_args(action: PlaybackAction) -> Vec<String> {
    match action {
        PlaybackAction::Play => vec!["send".into(), "0".into()],
        PlaybackAction::Pause => vec!["send".into(), "1".into()],
        PlaybackAction::Next => vec!["send".into(), "4".into()],
        PlaybackAction::Previous => vec!["send".into(), "5".into()],
        PlaybackAction::Seek(ms) => vec!["seek".into(), ms.saturating_mul(1_000).to_string()],
    }
}

/// Lets only the newest post-seek re-read run: a seek from `act` and the stream's own seek report
/// would otherwise start two, and repeated seeks would pile them up.
#[derive(Default)]
pub(crate) struct RecheckGate(AtomicU64);

impl RecheckGate {
    pub(crate) fn begin(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn is_current(&self, generation: u64) -> bool {
        self.0.load(Ordering::SeqCst) == generation
    }
}

/// The process MediaRemote names as the now-playing app (`processIdentifier`), if any.
fn payload_pid(payload: &Value) -> Option<u32> {
    payload.get("processIdentifier").and_then(Value::as_u64).filter(|pid| *pid > 0).and_then(|pid| u32::try_from(pid).ok())
}

/// What a report with no track means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blank {
    /// MediaRemote blinked: the track may come back. Held (`Latest::event_driven`).
    Blink,
    /// The player quit: its track goes at once (`Latest::gone`).
    Quit,
}

/// The one rule that tells a blink from a quit, for a report with no track and again while a blink
/// is held: the app behind the blank is the one that owned the track (`owner_pid`, from its last
/// report) or, with no owner known, the one MediaRemote names in the blank report (`named_pid`).
/// While that app's process runs it is a blink; once it does not (or with no app at all), a quit.
pub(crate) fn blank(owner_pid: Option<u32>, named_pid: Option<u32>, running: impl Fn(u32) -> bool) -> Blank {
    match owner_pid.or(named_pid) {
        Some(pid) if running(pid) => Blank::Blink,
        _ => Blank::Quit,
    }
}

/// Whether process `pid` still runs: `kill(pid, 0)`, which sends nothing. `EPERM` means it runs as
/// another user (a system process), so it counts as running; `ESRCH` means it is gone. One system
/// call, no process spawned, so it is cheap enough to make under the feed's lock.
#[cfg(unix)]
pub(crate) fn process_runs(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only checks that the process exists and may be signalled; nothing is sent.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// How often a held blink re-checks that the app behind it still runs: an app may clear its
/// now-playing info a moment before its process exits (a quit read as a blink at first), and
/// MediaRemote sends nothing after that, so the check is repeated while the track is held.
pub(crate) const BLINK_RECHECK_MS: u64 = 250;

/// Whether a process still runs ([`process_runs`] in the app; a stand-in in the tests).
pub(crate) type Running = Box<dyn Fn(u32) -> bool + Send + Sync>;

/// A blink being held: the app the blank report named, and when the rule was last applied.
#[derive(Clone, Copy)]
struct Blinking {
    named_pid: Option<u32>,
    checked_at: u64,
}

#[derive(Default)]
struct FeedState {
    /// The process of the app whose track the cache holds, from its last report.
    owner_pid: Option<u32>,
    /// The process of each app that had a track, by its source: the track held may not be the last report's.
    pids: HashMap<String, u32>,
    blink: Option<Blinking>,
}

/// The Mac reader's side of its cache: what each report of the stream and the adapter stopping do
/// to it, and the re-check of a held blink. `running` tells whether a process still runs.
pub(crate) struct Feed {
    pub(crate) latest: Latest,
    state: Mutex<FeedState>,
    running: Running,
}

impl Feed {
    pub(crate) fn new(latest: Latest, running: Running) -> Self {
        Self { latest, state: Mutex::default(), running }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FeedState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One report (`payload`, with its track as `now_playing_from_payload` reads it), at `read_at`.
    /// A track of Linea's own webview is not another app's: it names no owner, and to the app whose
    /// track the cache holds it is a report with no track (the cache leaves the own track out and
    /// holds the other, `Latest::event_driven`), so the rule of [`blank`] decides it too, with no
    /// app named: a quit drops the track at once, and a blink is re-checked like any other. A blink
    /// already held goes on as it is.
    pub(crate) fn report(&self, payload: &Value, track: Option<NowPlaying>, read_at: u64) {
        let mut state = self.lock();
        match track {
            Some(track) if is_own_session(&track, self.latest.own()) => {
                if state.blink.is_none() {
                    match blank(state.owner_pid, None, &self.running) {
                        Blank::Blink => state.blink = Some(Blinking { named_pid: None, checked_at: read_at }),
                        Blank::Quit => self.quit(&mut state),
                    }
                }
                self.latest.update(Ok(vec![track]), read_at);
            }
            Some(track) => {
                state.owner_pid = payload_pid(payload);
                match state.owner_pid {
                    Some(pid) => drop(state.pids.insert(track.source.clone(), pid)),
                    None => drop(state.pids.remove(&track.source)),
                }
                state.blink = None;
                self.latest.update(Ok(vec![track]), read_at);
            }
            None => {
                let named_pid = payload_pid(payload);
                match blank(state.owner_pid, named_pid, &self.running) {
                    Blank::Blink => {
                        state.blink = Some(Blinking { named_pid, checked_at: read_at });
                        self.latest.update(Ok(Vec::new()), read_at);
                    }
                    Blank::Quit => self.quit(&mut state),
                }
            }
        }
    }

    /// The track at `now_ms`. While a blink is held, the rule of [`blank`] is applied again every
    /// `BLINK_RECHECK_MS`: once it says quit, the track goes.
    pub(crate) fn current(&self, now_ms: u64) -> Option<NowPlaying> {
        let mut state = self.lock();
        if let Some(blinking) = state.blink.filter(|b| now_ms.saturating_sub(b.checked_at) >= BLINK_RECHECK_MS) {
            match blank(state.owner_pid, blinking.named_pid, &self.running) {
                Blank::Blink => state.blink = Some(Blinking { checked_at: now_ms, ..blinking }),
                Blank::Quit => self.quit(&mut state),
            }
        }
        let current = self.latest.current_at(now_ms);
        if current.is_none() {
            state.blink = None; // the hold ran out: nothing left to check
        }
        current
    }

    /// The process of the app `track` is of.
    pub(crate) fn pid_of(&self, track: &NowPlaying) -> Option<u32> {
        self.lock().pids.get(&track.source).copied()
    }

    fn quit(&self, state: &mut FeedState) {
        *state = FeedState::default();
        self.latest.gone();
    }

    /// The adapter stopped at `now_ms` and is being restarted: the source does not answer.
    pub(crate) fn stopped(&self, now_ms: u64) {
        tracing::warn!("mediaremote-adapter stopped: its last track is held while it restarts");
        self.latest.unanswered(now_ms);
    }
}
