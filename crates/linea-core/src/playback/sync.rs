//! The audio sync as the hub sees it: a provider starts one session per track and sends its status
//! and the line times it heard. The session itself (`linea_sync::session`) is wired in by the app;
//! these types mirror its request and updates so that the core does not depend on it.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::mpsc;

use crate::types::{LyricDocument, LyricLine, LyricTimingQuality};

/// The track to sync (`linea_sync::session::SyncRequest`). `source` is the now-playing source id
/// as the source reports it (`mediaremote:com.google.Chrome`, ...), and `title` and `artist` are
/// the source's too: the session's rule for the equivalent upload reads them as they are.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRequestCore {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    /// The found lyrics' lines; each `Times` has one entry per line, in this order.
    pub lines: Vec<LyricLine>,
    /// The YouTube video playing ([`NowPlaying::video_id`](super::NowPlaying)): the session takes
    /// that video's audio and does not search for an equivalent upload.
    pub video_id: Option<String>,
    /// When the hub detected the track: the session logs each step in ms since then, on the same
    /// clock as the hub's own lines.
    pub detected_at: std::time::Instant,
}

/// `linea_sync::session::SyncStatus`, with the same JSON:
/// `{"status": "finding-audio" | "downloading-audio" | "preparing" | "transcribing" | "corrected" | "unavailable", "percent"?, "reason"?}`.
/// `Corrected` comes with the first `Times` and no other status follows it: from then on the shown
/// lyrics are synced. `Unavailable` ends a session that never sent `Times` (the lyrics keep the
/// provider's timing); for lyrics without timing that is also the end when fewer than half of
/// their lines could be timed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum SyncStatus {
    FindingAudio,
    /// The audio of the upload found is downloading (and then decoding).
    DownloadingAudio,
    /// The speech model is downloading (first use).
    Preparing { percent: u8 },
    Transcribing,
    Corrected,
    Unavailable { reason: String },
}

/// How many times the sync of a recording was started again by itself, after a failure that passes.
#[derive(Debug, Default)]
pub(crate) struct Tries {
    /// After the network's.
    network: usize,
    /// After YouTube took this network for a robot's.
    robot: usize,
}

impl Tries {
    /// How long after a session ended by `reason` another one is worth starting while the same recording plays, and counts it;
    /// `None`, never: what it said would be said again. The network comes back in a while, and each try costs a search and a
    /// download, so they are few and further and further apart. A robot's pause is of 30 minutes (`linea_sync::fetch`), and
    /// nothing is asked of YouTube before it ends. Each of the two has its own count, whatever the order they come in: they
    /// are four in all.
    pub(crate) fn again(&mut self, reason: &str) -> Option<Duration> {
        let (tries, seconds): (_, &[u64]) = match reason {
            "search" | "download" | "model" => (&mut self.network, &[15, 60, 180]),
            "robot" => (&mut self.robot, &[30 * 60 + 5]),
            _ => return None,
        };
        let wait = seconds.get(*tries)?;
        *tries += 1;
        Some(Duration::from_secs(*wait))
    }

    pub(crate) fn any(&self) -> bool {
        self.network + self.robot > 0
    }
}

/// `linea_sync::session::SyncUpdate`.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncEvent {
    Status(SyncStatus),
    /// The time of each line in the audio: the whole current answer, not a change to the last one.
    /// The session sends one only when the lyrics can be shown synced with it (for lyrics without
    /// timing: at least half of the lines have a time, linea-sync's rule), so every `Times` is
    /// shown as synced lyrics.
    Times(Vec<Option<u64>>),
}

/// Starts the audio sync of a track's lyrics.
pub trait SyncProvider: Send + Sync {
    /// Starts the session for `request` and returns at once: the work runs on its own task. The
    /// hub calls this under its lock, so `playhead` (the track's position now, `None` when nothing
    /// plays) must only be read from that task, never from `start` itself. The session stops when
    /// the receiver is dropped. Updates follow the order and the `Times` rule of [`SyncEvent`].
    fn start(&self, request: SyncRequestCore, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> mpsc::Receiver<SyncEvent>;
}

/// Times for the found lyrics from the captions a person wrote for the very video that plays: there before the audio's,
/// which put them right.
#[async_trait::async_trait]
pub trait CaptionTimes: Send + Sync {
    /// One entry per line of `lines`, whose own times are the ones they are shown at. `None`: the video has no captions in
    /// their language, or none that say what they say.
    async fn times(&self, video_id: &str, lines: Vec<LyricLine>) -> Option<Vec<Option<u64>>>;
}

/// The times `heard`, and the `written` ones for the lines that were not: each between the heard ones around it, so that
/// the lines stay in order.
pub(crate) fn filled(mut heard: Vec<Option<u64>>, written: &[Option<u64>]) -> Vec<Option<u64>> {
    let mut before = 0;
    for i in 0..heard.len() {
        if heard[i].is_none() {
            let after = heard[i..].iter().flatten().next().copied().unwrap_or(u64::MAX);
            heard[i] = written.get(i).copied().flatten().map(|at| at.clamp(before, after.max(before)));
        }
        before = heard[i].unwrap_or(before);
    }
    heard
}

/// The found lyrics `original` with the line times of one `Times`, always recomputed from the
/// original: each line takes its time (a line without one has no time), the times are the video's own, by its audio or
/// its captions (`calibration_offset_ms = 0`, `Calibrated`), and the lyrics are synced, lyrics without timing
/// included: the session only sends times that can be shown (`SyncEvent::Times`), so there is no
/// threshold here. A line's word times move with it by the same amount;
/// a line that had no time or gets none has no word times to move, so it loses them. `None` when
/// `times` does not have one entry per line.
pub(crate) fn with_times(original: &LyricDocument, times: &[Option<u64>]) -> Option<LyricDocument> {
    let shown = timed(original, times)?;
    Some(LyricDocument { synced: true, timing_quality: LyricTimingQuality::Calibrated, ..shown })
}

/// `original` with its lines, and their words, at `times`, and no offset.
pub(crate) fn timed(original: &LyricDocument, times: &[Option<u64>]) -> Option<LyricDocument> {
    if times.len() != original.lines.len() {
        tracing::warn!(lines = original.lines.len(), times = times.len(), "sync times do not match the lyrics; ignored");
        return None;
    }
    let mut shown = original.clone();
    for (line, time) in shown.lines.iter_mut().zip(times) {
        match (line.timestamp_ms, *time) {
            (Some(was), Some(now)) => {
                let delta = now as i64 - was as i64;
                for word in &mut line.words {
                    word.start_ms = shifted(word.start_ms, delta);
                    word.end_ms = shifted(word.end_ms, delta);
                }
            }
            _ => line.words.clear(),
        }
        line.timestamp_ms = *time;
    }
    shown.calibration_offset_ms = 0;
    Some(shown)
}

fn shifted(ms: u64, delta: i64) -> u64 {
    (ms as i64 + delta).max(0) as u64
}
