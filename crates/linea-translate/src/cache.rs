//! The translations of the songs this person played, on their disk: they are there at once the next time, with no network too.
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::disk::{keep_under, read_kept, write_whole};
use linea_core::playback::TranslationRequest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::verse::Verses;

/// Some 5 000 songs; the ones unread for longest go first.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// After this the server is asked again: it may have a better one, or have taken it back.
const RECENT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Serialize, Deserialize)]
struct Page {
    /// Seconds since 1970, as it came from the server.
    asked_at: u64,
    lines: Verses,
}

pub(crate) struct Kept {
    pub lines: Verses,
    pub recent: bool,
}

pub(crate) struct TranslationCache {
    dir: PathBuf,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

impl TranslationCache {
    /// Touches nothing: the folder is made by the first [`put`](Self::put).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, request: &TranslationRequest) -> PathBuf {
        let of = serde_json::json!([request.source, request.id, request.target]).to_string();
        self.dir.join(format!("{:x}.json", Sha256::digest(of)))
    }

    pub async fn get(&self, request: &TranslationRequest) -> Option<Kept> {
        let path = self.path(request);
        let read = move || serde_json::from_slice::<Page>(&read_kept(&path).ok()?).ok();
        let page = tokio::task::spawn_blocking(read).await.ok()??;
        // A clock that went back makes it old, never recent for ever.
        let recent = now().checked_sub(page.asked_at).is_some_and(|age| age < RECENT.as_secs());
        Some(Kept { lines: page.lines, recent })
    }

    /// One that cannot be kept is asked for again: that is no error of the song's.
    pub async fn put(&self, request: &TranslationRequest, lines: &Verses) {
        self.put_at(request, lines, now()).await;
    }

    pub(crate) async fn put_at(&self, request: &TranslationRequest, lines: &Verses, asked_at: u64) {
        let (dir, path, page) = (self.dir.clone(), self.path(request), serde_json::json!({ "asked_at": asked_at, "lines": lines }).to_string());
        let write = move || match write_whole(&path, page.as_bytes()) {
            Ok(()) => keep_under(&dir, MAX_BYTES),
            Err(error) => tracing::warn!(%error, "cannot keep a translation"),
        };
        let _ = tokio::task::spawn_blocking(write).await;
    }

    pub async fn remove(&self, request: &TranslationRequest) {
        let path = self.path(request);
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(path)).await;
    }
}
