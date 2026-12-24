//! Whether the lyrics go onto the browser's video by themselves. The app keeps it, and nobody else: the extension's page
//! shows and changes it through the bridge. A file of its own, since the window's page writes all of `settings.json`.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::settings::write_atomic;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub attach_to_video: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { attach_to_video: true }
    }
}

pub struct PreferenceStore {
    path: PathBuf,
    now: Mutex<Preferences>,
}

impl PreferenceStore {
    /// `extension.json` in `dir`; what a person who never chose has, when there is none.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("extension.json");
        let now = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Self { path, now: Mutex::new(now) }
    }

    fn now(&self) -> MutexGuard<'_, Preferences> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Preferences {
        *self.now()
    }

    /// Kept for the next run too. One the disk does not take still holds for this one.
    pub fn set(&self, to: Preferences) {
        let mut now = self.now();
        *now = to;
        let saved = serde_json::to_vec(&to).map_err(std::io::Error::other).and_then(|bytes| write_atomic(&self.path, &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, "the extension's preference was not saved");
        }
    }
}
