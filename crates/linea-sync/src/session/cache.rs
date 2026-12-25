//! What sessions heard, kept per upload in `<cache>/sync/words/<video id>.json`: the words and the
//! time ranges they cover, written after every chunk heard in audio that is known to be the song's
//! ([`Supply::sure`](super::supply::Supply::sure)), and never what was heard in any other. A later
//! session for the same video starts from there and only transcribes what is left. Also the sweep of
//! what a session could not remove: temporary directories (Windows keeps a file open by the decoder from
//! being deleted) and words files left half-written by a crash.
//!
//! Blocking file I/O: callers run it on the blocking pool.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use linea_core::disk;
use serde::{Deserialize, Serialize};

use super::coverage::Coverage;
use crate::align::Word;
use crate::audio::{quiet_spans, Levels, FRAME_MS};

/// The prefix of a session's temporary directory in `<cache>/sync/tmp`.
pub(crate) const TMP_PREFIX: &str = "session-";
/// The name of a words file being written, before it is renamed into place.
const PART_PREFIX: &str = ".words-";
const PART_SUFFIX: &str = ".part";
/// A temporary directory or file this old belongs to no running session (a download is at most
/// 60 s, a words file is written in milliseconds).
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);

/// What the words of a file were heard by, and as what language: words heard otherwise are of no use, and are heard again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hearing {
    pub model: &'static str,
    pub language: &'static str,
}

/// The words heard in one upload and the ranges they cover. A chunk that was lost to the speech
/// server is not in `covered`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Heard {
    /// The audio's length; 0 until its end was heard or downloaded once. Never a guess: [`Heard::complete`]
    /// goes by it.
    pub duration_ms: u64,
    pub covered: Coverage,
    pub words: Vec<Word>,
    /// Where the audio is quiet ([`crate::audio::quiet_spans`]), of all of it, whatever `covered`
    /// says; `None` in what was kept before it was measured, or before all of it was there. The audio is
    /// not downloaded again only for it: a session that still has something to hear measures it, any
    /// other goes on without.
    pub quiet: Option<Vec<(u64, u64)>>,
    /// Until all of the audio was there: how loud what there was of it is. Never written: only what was
    /// heard in audio known to be the song's is, and that is all of it.
    pub levels: Levels,
}

impl Heard {
    /// Every part of the audio was heard: no download is needed.
    pub(crate) fn complete(&self) -> bool {
        self.duration_ms > 0 && self.covered.complete(self.duration_ms)
    }

    /// Once there are levels for all of the audio, they give `quiet`, the same as measured on the whole
    /// file.
    pub(crate) fn measured(&mut self, levels: Levels) {
        self.levels = levels;
        let frames = (self.duration_ms / FRAME_MS as u64) as usize;
        if let Some(all) = self.levels.get(..frames).filter(|all| self.duration_ms > 0 && all.iter().all(Option::is_some)) {
            self.quiet = Some(quiet_spans(all));
            self.levels = Levels::new();
        }
    }

    /// Where the audio is known to be quiet.
    pub(crate) fn quiet(&self) -> Vec<(u64, u64)> {
        self.quiet.clone().unwrap_or_else(|| quiet_spans(&self.levels))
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
    // Both are in every file that is read: one from before they were has them missing, and is not.
    model: String,
    language: String,
    duration_ms: u64,
    covered: Vec<(u64, u64)>,
    words: Vec<StoredWord>,
    #[serde(default)]
    quiet: Option<Vec<(u64, u64)>>,
}

/// `<cache>/sync/words/<id>.json`, for an id that cannot leave that directory.
pub(crate) fn words_file(cache: &Path, video_id: &str) -> Option<PathBuf> {
    let safe = !video_id.is_empty() && video_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then(|| cache.join("sync").join("words").join(format!("{video_id}.json")))
}

/// Every path [`load`] read, in order (tests: how often a session reads its kept words).
#[cfg(test)]
pub(crate) static LOADED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Every path [`store`] wrote, in order (tests: how often a session writes what it heard).
#[cfg(test)]
pub(crate) static STORED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// What was kept for this upload; `None` when there is nothing readable, or it was heard otherwise than `by`.
pub(crate) fn load(path: &Path, by: Hearing) -> Option<Heard> {
    #[cfg(test)]
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
    let stored: Stored = serde_json::from_slice(&disk::read_kept(path).ok()?).ok()?;
    if (stored.model.as_str(), stored.language.as_str()) != (by.model, by.language) {
        return None;
    }
    Some(Heard {
        duration_ms: stored.duration_ms,
        covered: Coverage::from_spans(&stored.covered),
        words: stored.words.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms, end_ms: w.end_ms }).collect(),
        quiet: stored.quiet,
        levels: Levels::new(),
    })
}

/// Written whole ([`disk::write_whole_named`]): two sessions that write at once never mix.
pub(crate) fn store(path: &Path, by: Hearing, heard: &Heard) -> std::io::Result<()> {
    #[cfg(test)]
    STORED.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
    let stored = Stored {
        model: by.model.into(),
        language: by.language.into(),
        duration_ms: heard.duration_ms,
        covered: heard.covered.spans().to_vec(),
        words: heard.words.iter().map(|w| StoredWord { text: w.text.clone(), start_ms: w.start_ms, end_ms: w.end_ms }).collect(),
        quiet: heard.quiet.clone(),
    };
    let json = serde_json::to_vec(&stored).map_err(std::io::Error::other)?;
    disk::write_whole_named(path, &json, PART_PREFIX, PART_SUFFIX)
}

/// Removes what crashed sessions left in `sync` (`<cache>/sync`), last modified more than an hour
/// before `now`: session directories in `tmp/` and half-written word files in `words/`. The words themselves stay under
/// their limit here too, once a session and not at each of its chunks.
pub(crate) fn sweep_stale(sync: &Path, now: SystemTime) {
    sweep(&sync.join("tmp"), now, |name| name.starts_with(TMP_PREFIX));
    sweep(&sync.join("words"), now, |name| name.starts_with(PART_PREFIX) && name.ends_with(PART_SUFFIX));
    disk::keep_under(&sync.join("words"), disk::MAX_WORDS_BYTES);
}

fn sweep(dir: &Path, now: SystemTime, ours: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let modified = entry.metadata().and_then(|m| m.modified()).ok();
        let stale = modified.is_some_and(|m| now.duration_since(m).is_ok_and(|age| age > STALE_AFTER));
        if !(ours(&entry.file_name().to_string_lossy()) && stale) {
            continue;
        }
        let removed = match entry.file_type() {
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(entry.path()),
            _ => std::fs::remove_file(entry.path()),
        };
        if let Err(error) = removed {
            tracing::warn!(at_ms = crate::timeline::at_ms(), %error, path = %entry.path().display(), "cannot remove an old sync leftover");
        }
    }
}
