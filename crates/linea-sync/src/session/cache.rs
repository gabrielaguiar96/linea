//! What sessions heard, kept per upload in `<cache>/sync/words/<video id>.json`: the words and
//! the time ranges they cover, written after every chunk. A later session for the same video
//! starts from there and only transcribes what is left. Also the sweep of temporary directories
//! that a session could not remove (Windows keeps a file open by the decoder from being deleted).
//!
//! Blocking file I/O: callers run it on the blocking pool.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::coverage::Coverage;
use crate::align::Word;

/// The prefix of a session's temporary directory in `<cache>/sync/tmp`.
pub(crate) const TMP_PREFIX: &str = "session-";
/// A temporary directory this old belongs to no running session (a download is at most 60 s).
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);

/// The words heard in one upload and the ranges they cover. A chunk that was lost to the speech
/// server is not in `covered`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Heard {
    /// The decoded audio's length; 0 until the audio was decoded once.
    pub duration_ms: u64,
    pub covered: Coverage,
    pub words: Vec<Word>,
}

impl Heard {
    /// Every part of the audio was heard: no download is needed.
    pub(crate) fn complete(&self) -> bool {
        self.duration_ms > 0 && self.covered.complete(self.duration_ms)
    }
}

#[derive(Serialize, Deserialize)]
struct StoredWord {
    text: String,
    start_ms: u64,
    end_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    duration_ms: u64,
    covered: Vec<(u64, u64)>,
    words: Vec<StoredWord>,
}

/// `<cache>/sync/words/<id>.json`, for an id that cannot leave that directory.
pub(crate) fn words_file(cache: &Path, video_id: &str) -> Option<PathBuf> {
    let safe = !video_id.is_empty() && video_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then(|| cache.join("sync").join("words").join(format!("{video_id}.json")))
}

/// What was kept for this upload; `None` when there is nothing readable.
pub(crate) fn load(path: &Path) -> Option<Heard> {
    let stored: Stored = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some(Heard {
        duration_ms: stored.duration_ms,
        covered: Coverage::from_spans(&stored.covered),
        words: stored.words.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms, end_ms: w.end_ms }).collect(),
    })
}

/// Written to a temporary file of its own in the same directory and renamed over `path`: a reader
/// never sees half a file, and two sessions writing at once never share a temporary file (the
/// last rename wins).
pub(crate) fn store(path: &Path, heard: &Heard) -> std::io::Result<()> {
    let stored = Stored {
        duration_ms: heard.duration_ms,
        covered: heard.covered.spans().to_vec(),
        words: heard.words.iter().map(|w| StoredWord { text: w.text.clone(), start_ms: w.start_ms, end_ms: w.end_ms }).collect(),
    };
    let json = serde_json::to_vec(&stored).map_err(std::io::Error::other)?;
    let dir = path.parent().ok_or_else(|| std::io::Error::other("no parent directory"))?;
    std::fs::create_dir_all(dir)?;
    let mut part = tempfile::Builder::new().prefix(".words-").suffix(".part").tempfile_in(dir)?;
    part.write_all(&json)?;
    part.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Removes the session directories in `tmp` last modified more than an hour before `now`.
pub(crate) fn sweep_stale(tmp: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(tmp) else { return };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(TMP_PREFIX);
        let modified = entry.metadata().and_then(|m| m.modified()).ok();
        let stale = modified.is_some_and(|m| now.duration_since(m).is_ok_and(|age| age > STALE_AFTER));
        if ours && stale {
            if let Err(error) = std::fs::remove_dir_all(entry.path()) {
                tracing::warn!(%error, dir = %entry.path().display(), "cannot remove an old sync directory");
            }
        }
    }
}
