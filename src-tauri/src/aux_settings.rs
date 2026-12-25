//! What the person wants under the lyrics (`AuxPrefs`), kept for the next run. The app keeps it, and nobody else: the tray
//! changes it, and the hub shows it. A file of its own, since the window's page writes all of `settings.json`.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use linea_core::disk::write_whole;
use linea_core::playback::AuxPrefs;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::app_state::AppContext;

/// What changes of it; what is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuxChange {
    pub romanize: Option<bool>,
}

pub struct AuxStore {
    path: PathBuf,
    now: Mutex<AuxPrefs>,
}

impl AuxStore {
    /// `aux-lines.json` in `dir`; what a person who never chose has, when there is none. (Not `aux.json`: Windows takes no
    /// file whose name is `aux`, whatever comes after its dot.)
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("aux-lines.json");
        let prefs = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Self { path, now: Mutex::new(prefs) }
    }

    fn now(&self) -> MutexGuard<'_, AuxPrefs> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> AuxPrefs {
        *self.now()
    }

    /// Kept for the next run too, and answered as it is now. One the disk does not take still holds for this run.
    pub fn change(&self, AuxChange { romanize }: AuxChange) -> AuxPrefs {
        let mut now = self.now();
        *now = AuxPrefs { romanize: romanize.unwrap_or(now.romanize) };
        let saved = serde_json::to_vec(&*now).map_err(std::io::Error::other).and_then(|bytes| write_whole(&self.path, &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, "what goes under the lyrics was not saved");
        }
        *now
    }
}

/// The one way to change it: kept, shown and marked in the tray.
pub fn set_aux(app: &AppHandle, change: AuxChange) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    let prefs = context.aux.change(change);
    context.hub.set_aux_prefs(prefs);
    crate::window::tray_romanize(app, prefs.romanize);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_chose_is_there_the_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuxStore::open(dir.path());
        assert!(store.get().romanize, "on for who never chose");
        assert!(!store.change(AuxChange { romanize: Some(false) }).romanize);
        assert!(!store.change(AuxChange::default()).romanize, "what is left out stays");
        assert!(!store.get().romanize);
        assert!(!AuxStore::open(dir.path()).get().romanize);
    }

    #[test]
    fn a_file_nobody_can_read_is_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("aux-lines.json"), "{").unwrap();
        assert_eq!(AuxStore::open(dir.path()).get(), AuxPrefs::default());
    }
}
