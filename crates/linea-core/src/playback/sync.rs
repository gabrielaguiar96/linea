//! The audio sync as the hub sees it: a provider starts one session per track and sends its status
//! and the line times it heard. The session itself (`linea_sync::session`) is wired in by the app;
//! these types mirror its request and updates so that the core does not depend on it.

use std::sync::Arc;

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

/// The found lyrics `original` with the line times of one `Times`, always recomputed from the
/// original: each line takes its time (a line without one has no time), the times are the audio's
/// (`calibration_offset_ms = 0`, `Calibrated`), and the lyrics are synced, lyrics without timing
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
