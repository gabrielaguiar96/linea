//! Whether the lyrics go onto the browser's video by themselves. The app keeps it, and nobody else: the extension's page
//! shows and changes it through the bridge. A file of its own, since the window's page writes all of `settings.json`.
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use linea_core::disk::kept::KeptFile;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub attach_to_video: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { attach_to_video: true }
    }
}

pub struct PreferenceStore {
    file: KeptFile<Preferences>,
    now: Mutex<Kept>,
}

struct Kept {
    preferences: Preferences,
    /// The file is there: the extension was here once, or the person chose.
    met: bool,
}

impl PreferenceStore {
    /// `extension.json` in `dir`; what a person who never chose has, when there is none.
    pub fn open(dir: &Path) -> Self {
        let (file, saved) = KeptFile::open(dir.join("extension.json"), "the extension's preference");
        let preferences = saved.as_deref().and_then(|bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default();
        Self { file, now: Mutex::new(Kept { preferences, met: saved.is_some() }) }
    }

    fn now(&self) -> MutexGuard<'_, Kept> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Preferences {
        self.now().preferences
    }

    /// Whether the extension was ever here, in this run or before.
    pub fn met(&self) -> bool {
        self.now().met
    }

    /// The extension is here.
    pub fn meet(&self) {
        let mut now = self.now();
        if !now.met {
            let as_it_is = now.preferences;
            self.keep(&mut now, as_it_is);
        }
    }

    /// Kept for the next run too.
    pub fn set(&self, to: Preferences) {
        self.keep(&mut self.now(), to);
    }

    fn keep(&self, now: &mut Kept, to: Preferences) {
        *now = Kept { preferences: to, met: true };
        self.file.keep(to);
    }

    /// The app is ending: what was chosen is on the disk before this returns.
    pub fn settle(&self) {
        self.file.settle();
    }
}
