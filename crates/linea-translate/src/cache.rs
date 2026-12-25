//! Translations already made, on this machine only: one file per lyrics, model, prompt and target.

use std::path::PathBuf;

use linea_core::disk::{keep_under, read_kept, write_whole};
use sha2::{Digest, Sha256};

use crate::prompt::PROMPT_VERSION;
use crate::provision::model_asset;
use crate::{Engine, Target};

/// Some 6 000 songs; the ones unread for longest go first.
const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// What each line says, by its place; `None` for one without a translation to show.
pub type Lines = Vec<Option<String>>;

#[derive(Debug, Clone)]
pub struct TranslationCache {
    dir: PathBuf,
}

impl TranslationCache {
    /// Touches nothing: the folder is made by the first [`put`](Self::put).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The hash of all that a translation depends on: another word in one line is another translation.
    pub fn key(engine: Engine, source: &str, target: Target, lines: &[String]) -> String {
        // The model's sha256 stands for its name and revision.
        let of = serde_json::json!([model_asset(engine).sha256, PROMPT_VERSION, source, target, lines]).to_string();
        Sha256::digest(of).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }

    pub async fn get(&self, key: &str) -> Option<Lines> {
        let path = self.path(key);
        let read = move || serde_json::from_slice(&read_kept(&path).ok()?).ok();
        tokio::task::spawn_blocking(read).await.ok()?
    }

    /// A translation that cannot be kept is made again: that is no error of the song's.
    pub async fn put(&self, key: &str, lines: &Lines) {
        let (dir, path, json) = (self.dir.clone(), self.path(key), serde_json::json!(lines).to_string());
        let write = move || match write_whole(&path, json.as_bytes()) {
            Ok(()) => keep_under(&dir, MAX_BYTES),
            Err(error) => tracing::warn!(%error, "cannot keep a translation"),
        };
        let _ = tokio::task::spawn_blocking(write).await;
    }
}
