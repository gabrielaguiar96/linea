//! Which languages are translated into which: one table, the server's own file, so that nobody asks for what it would refuse.
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::Target;

/// Each target and the languages of the lyrics translated into it, those that were measured
/// (`docs/spikes/sync-gate/results/translation.md`).
const TABLE: &str = include_str!("../../../server/translate/languages.json");

pub(crate) fn table() -> &'static HashMap<String, Vec<String>> {
    static READ: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    READ.get_or_init(|| serde_json::from_str(TABLE).expect("a test reads it"))
}

/// Whether lyrics in `language` (ISO-639-1) are translated into `target`.
pub fn is_translated(language: &str, target: Target) -> bool {
    table().get(target.code()).is_some_and(|languages| languages.iter().any(|one| one == language))
}
