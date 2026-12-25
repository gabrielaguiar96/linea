// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs (mergeWordStreams)
use super::Word;

/// Overlapping chunks hear the same words twice: the earlier stream wins before the cut, the
/// incoming one after it.
pub fn merge_words(existing: &[Word], incoming: &[Word], cut_ms: u64) -> Vec<Word> {
    existing
        .iter()
        .filter(|w| w.start_ms < cut_ms)
        .chain(incoming.iter().filter(|w| w.start_ms >= cut_ms))
        .cloned()
        .collect()
}
