//! What the person wants under the lyrics (`AuxPrefs`), kept for the next run. The app keeps it, and nobody else: the tray
//! changes it, and the hub shows it. A file of its own, since the window's page writes all of `settings.json`.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use linea_core::disk::write_whole;
use linea_core::playback::AuxPrefs;
use tauri::{AppHandle, Manager};

use crate::app_state::AppContext;

pub struct AuxStore {
    path: PathBuf,
    now: Mutex<AuxPrefs>,
}

impl AuxStore {
    /// `lyrics.json` in `dir`; what a person who never chose has, when there is none. (Never `aux.json`: Windows takes no
    /// file by that name.)
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("lyrics.json");
        let prefs = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Self { path, now: Mutex::new(prefs) }
    }

    fn now(&self) -> MutexGuard<'_, AuxPrefs> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> AuxPrefs {
        *self.now()
    }

    /// Kept for the next run too. One the disk does not take still holds for this one.
    pub fn set(&self, to: AuxPrefs) {
        let mut now = self.now();
        *now = to;
        let saved = serde_json::to_vec(&to).map_err(std::io::Error::other).and_then(|bytes| write_whole(&self.path, &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, "what goes under the lyrics was not saved");
        }
    }
}

/// The one way to change it: kept, shown and marked in the tray.
pub fn prefer(app: &AppHandle, to: AuxPrefs) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    context.aux.set(to);
    context.hub.set_aux_prefs(to);
    crate::window::tray_romanize(app, to.romanize);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_chose_is_there_the_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuxStore::open(dir.path());
        assert!(store.get().romanize, "on for who never chose");
        store.set(AuxPrefs { romanize: false });
        assert!(!store.get().romanize);
        assert!(!AuxStore::open(dir.path()).get().romanize);
    }

    #[test]
    fn a_file_nobody_can_read_is_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("lyrics.json"), "{").unwrap();
        assert_eq!(AuxStore::open(dir.path()).get(), AuxPrefs::default());
    }
}
