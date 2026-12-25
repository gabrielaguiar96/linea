//! What the person wants under the lyrics, kept for the next run. The app keeps it, and nobody else: the tray changes it, and
//! the hub shows it (`AuxPrefs`). A file of its own, since the window's page writes all of `settings.json`.
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use linea_core::disk::write_whole;
use linea_core::playback::{AuxPrefs, Target};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::app_state::AppContext;

/// The person's choices. One that the file leaves out is as nobody chose it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuxSettings {
    pub romanize: bool,
    /// Off until the person asks: from then on the models are downloaded, up to 2.5 GB of them.
    pub translate: bool,
    /// `None`: the system's language.
    pub translation_target: Option<Target>,
}

impl Default for AuxSettings {
    fn default() -> Self {
        Self { romanize: true, translate: false, translation_target: None }
    }
}

impl AuxSettings {
    /// What the hub is told, on a system in `locale`.
    fn prefs(&self, locale: Option<&str>) -> AuxPrefs {
        let target = self.translation_target.unwrap_or_else(|| Target::of_system(locale));
        AuxPrefs { romanize: self.romanize, translate: self.translate.then_some(target) }
    }

    fn with(&self, AuxChange { romanize, translate, target }: AuxChange) -> Self {
        Self {
            romanize: romanize.unwrap_or(self.romanize),
            translate: translate.unwrap_or(self.translate),
            translation_target: match target {
                None => self.translation_target,
                Some(TargetChoice::System) => None,
                Some(TargetChoice::Pt) => Some(Target::Pt),
                Some(TargetChoice::En) => Some(Target::En),
            },
        }
    }
}

/// The tray's "Translate to".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetChoice {
    System,
    Pt,
    En,
}

impl TargetChoice {
    pub fn of(target: Option<Target>) -> Self {
        match target {
            None => Self::System,
            Some(Target::Pt) => Self::Pt,
            Some(Target::En) => Self::En,
        }
    }
}

/// What changes of it; what is left out stays as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuxChange {
    pub romanize: Option<bool>,
    pub translate: Option<bool>,
    pub target: Option<TargetChoice>,
}

/// What the hub is told of `settings`, on this system.
fn prefs_here(settings: AuxSettings) -> AuxPrefs {
    settings.prefs(sys_locale::get_locale().as_deref())
}

pub struct AuxStore {
    path: PathBuf,
    now: Mutex<AuxSettings>,
}

impl AuxStore {
    /// `aux-lines.json` in `dir`; what a person who never chose has, when there is none. (Not `aux.json`: Windows takes no
    /// file whose name is `aux`, whatever comes after its dot.)
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("aux-lines.json");
        let kept = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Self { path, now: Mutex::new(kept) }
    }

    fn now(&self) -> MutexGuard<'_, AuxSettings> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> AuxSettings {
        *self.now()
    }

    /// What the hub is told of it.
    pub fn prefs(&self) -> AuxPrefs {
        prefs_here(self.get())
    }

    /// Kept for the next run too, and told to `tell` before any other change is made, so the last one told is the one that
    /// holds. One the disk does not take still holds for this run.
    pub fn change(&self, change: AuxChange, tell: impl FnOnce(AuxSettings)) {
        let mut now = self.now();
        *now = now.with(change);
        let saved = serde_json::to_vec(&*now).map_err(std::io::Error::other).and_then(|bytes| write_whole(&self.path, &bytes));
        if let Err(error) = saved {
            tracing::warn!(%error, "what goes under the lyrics was not saved");
        }
        tell(*now);
    }
}

/// The one way to change it: kept, shown and marked in the tray.
pub fn set_aux(app: &AppHandle, change: AuxChange) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    context.aux.change(change, |settings| context.hub.set_aux_prefs(prefs_here(settings)));
    // The tray is the main thread's, which may be waiting to make a change: it marks what holds once it gets there.
    let shown = app.clone();
    let marked = app.run_on_main_thread(move || {
        if let Some(context) = shown.try_state::<AppContext>() {
            crate::window::tray_aux(&shown, context.aux.get());
        }
    });
    if let Err(error) = marked {
        tracing::warn!(%error, "the tray does not show what goes under the lyrics");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_chose_is_there_the_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuxStore::open(dir.path());
        assert_eq!(store.get(), AuxSettings { romanize: true, translate: false, translation_target: None }, "for who never chose");
        let change = |change| {
            let mut told = None;
            store.change(change, |settings| {
                assert!(store.now.try_lock().is_err(), "another change could be told before this one");
                told = Some(settings);
            });
            assert_eq!(told, Some(store.get()));
            store.get()
        };
        let chosen = AuxSettings { romanize: false, translate: true, translation_target: Some(Target::En) };
        assert_eq!(change(AuxChange { romanize: Some(false), translate: Some(true), target: Some(TargetChoice::En) }), chosen);
        assert_eq!(change(AuxChange::default()), chosen, "what is left out stays");
        assert_eq!(AuxStore::open(dir.path()).get(), chosen);
        assert_eq!(change(AuxChange { romanize: Some(true), ..Default::default() }), AuxSettings { romanize: true, ..chosen });
    }

    #[test]
    fn a_file_nobody_can_read_is_no_choice() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("aux-lines.json"), "{").unwrap();
        assert_eq!(AuxStore::open(dir.path()).get(), AuxSettings::default());
        // One of before the translation, or of a later Linea.
        std::fs::write(dir.path().join("aux-lines.json"), r#"{"romanize":false,"later":1}"#).unwrap();
        assert_eq!(AuxStore::open(dir.path()).get(), AuxSettings { romanize: false, ..Default::default() });
    }

    #[test]
    fn a_change_reads_its_json() {
        let from = AuxSettings { translation_target: Some(Target::Pt), ..Default::default() };
        let target = |json: &str| from.with(serde_json::from_str(json).unwrap()).translation_target;
        for (json, expected) in [("{}", Some(Target::Pt)), (r#"{"target":null}"#, Some(Target::Pt)), (r#"{"target":"system"}"#, None), (r#"{"target":"en"}"#, Some(Target::En)), (r#"{"target":"pt"}"#, Some(Target::Pt))] {
            assert_eq!(target(json), expected, "{json}");
        }
        assert!(serde_json::from_str::<AuxChange>(r#"{"target":"fr"}"#).is_err());
    }

    #[test]
    fn the_hub_is_told_of_a_language_only_while_the_person_wants_a_translation() {
        let of = |translate, translation_target, locale| AuxSettings { romanize: true, translate, translation_target }.prefs(locale).translate;
        assert_eq!(of(false, Some(Target::Pt), Some("pt-BR")), None);
        assert_eq!((of(true, None, Some("pt-BR")), of(true, None, Some("ja"))), (Some(Target::Pt), Some(Target::En)));
        assert_eq!(of(true, Some(Target::En), Some("pt-BR")), Some(Target::En));
    }
}
