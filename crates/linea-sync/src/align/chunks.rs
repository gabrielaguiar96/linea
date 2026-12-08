// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/chunks.mjs
// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs (mergeWordStreams)
use super::Word;

const CHUNK_MS: u64 = 15_000;
const OVERLAP_MS: u64 = 2_000;

/// 15 s chunks with 2 s of overlap, from `start_ms` to the end of the song.
pub fn chunk_plan(duration_ms: u64, start_ms: u64) -> Vec<(u64, u64)> {
    let mut plan = Vec::new();
    let mut start = start_ms;
    while start < duration_ms {
        let end = duration_ms.min(start + CHUNK_MS);
        plan.push((start, end));
        if end >= duration_ms {
            break;
        }
        start = end - OVERLAP_MS;
    }
    plan
}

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
