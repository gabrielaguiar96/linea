//! Which translation is of which line. The app and the server cut the same lyrics into lines each in its own way, so a line is
//! known by what it says and never by its place: what does not match has no translation, and none lands on its neighbour.
use std::collections::HashMap;

use linea_core::playback::TranslationRequest;
use sha2::{Digest, Sha256};

/// What each line says, by the line's key.
pub(crate) type Verses = HashMap<String, String>;

/// The first 16 digits of the sha256 of the line's letters and numbers, as they are; `None` for a line with none. The same as
/// `keyOf` in `server/translate/src/verses.ts`: `server/translate/contract/lyrics.json` holds both to it.
pub(crate) fn key_of(line: &str) -> Option<String> {
    let said: String = line.chars().filter(|c| c.is_alphabetic() || c.is_numeric()).collect();
    (!said.is_empty()).then(|| Sha256::digest(said).iter().take(8).map(|byte| format!("{byte:02x}")).collect())
}

/// `verses` by the id of the lines of `request`: a line sung more than once has it each time.
pub(crate) fn of_lines(verses: &Verses, request: &TranslationRequest) -> HashMap<String, String> {
    let said = |(id, text): &(String, String)| Some((id.clone(), verses.get(&key_of(text)?)?.clone()));
    request.lines.iter().filter_map(said).collect()
}
