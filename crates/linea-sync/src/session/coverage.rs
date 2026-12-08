//! Which parts of the track are already transcribed, and where the next chunk goes (spec 4.4):
//! 15 s chunks with 2 s of overlap, the first from 2 s before the playhead, then ahead to the end,
//! then `[0, first start)`; a seek outside what is covered moves the next chunk to the playhead.

use crate::align::{merge_words, Word};

const CHUNK_MS: u64 = 15_000;
const OVERLAP_MS: u64 = 2_000;

/// The covered time ranges `[start, end)`, sorted, disjoint and not touching.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Coverage {
    spans: Vec<(u64, u64)>,
}

impl Coverage {
    pub(crate) fn from_spans(spans: &[(u64, u64)]) -> Self {
        let mut coverage = Self::default();
        for &(start, end) in spans {
            coverage.add(start, end);
        }
        coverage
    }

    pub(crate) fn spans(&self) -> &[(u64, u64)] {
        &self.spans
    }

    /// Nothing of `[0, duration)` is left.
    pub(crate) fn complete(&self, duration: u64) -> bool {
        self.first_gap(0, duration).is_none()
    }

    fn span_at(&self, t: u64) -> Option<(u64, u64)> {
        self.spans.iter().copied().find(|&(s, e)| s <= t && t < e)
    }

    fn contains(&self, t: u64) -> bool {
        self.span_at(t).is_some()
    }

    pub(crate) fn add(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        self.spans.push((start, end));
        self.spans.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.spans.len());
        for &(s, e) in &self.spans {
            match merged.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        self.spans = merged;
    }

    /// The first instant at or after `from`, before `duration`, that no span covers.
    pub(super) fn first_gap(&self, from: u64, duration: u64) -> Option<u64> {
        let mut t = from;
        for &(s, e) in &self.spans {
            if s <= t && t < e {
                t = e;
            }
        }
        (t < duration).then_some(t)
    }

    /// The next chunk, or `None` when the whole track is covered.
    /// - The playhead outside the covered spans (the start, or a seek): from `playhead − 2 s`.
    /// - Otherwise ahead of the last chunk (before the first chunk, ahead of the playhead: a
    ///   session resumed inside what was kept), from 2 s before the first gap after it; past the
    ///   end, the first gap from 0.
    ///
    /// A chunk is at most 15 s and stops 2 s into the next covered span.
    pub(crate) fn next_chunk(&self, duration: u64, playhead: Option<u64>, last_end: Option<u64>) -> Option<(u64, u64)> {
        self.first_gap(0, duration)?;
        let playhead = playhead.filter(|&p| p < duration);
        let start = match playhead.filter(|&p| !self.contains(p)) {
            Some(p) => p.saturating_sub(OVERLAP_MS),
            None => {
                let ahead = last_end.or(playhead);
                let gap = ahead.and_then(|from| self.first_gap(from, duration)).or_else(|| self.first_gap(0, duration))?;
                if gap > 0 && self.contains(gap - 1) {
                    gap.saturating_sub(OVERLAP_MS)
                } else {
                    gap
                }
            }
        };
        let mut end = (start + CHUNK_MS).min(duration);
        if let Some(next) = self.spans.iter().map(|&(s, _)| s).find(|&s| s > start) {
            end = end.min(next + OVERLAP_MS);
        }
        Some((start, end))
    }

    // Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/run-quality.mjs (runCase: cut at chunk.startMs + OVERLAP_MS / 2)
    /// The part of chunk `[start, end)` whose words replace the ones already heard: an end that
    /// overlaps a covered span gives up half of the overlap to it, as the spike's forward merge
    /// does (`start + 1 s` after a chunk that overlaps by 2 s).
    fn owned(&self, start: u64, end: u64) -> (u64, u64) {
        let lo = match self.span_at(start) {
            Some((_, e)) => start + (e.min(end) - start) / 2,
            None => start,
        };
        let hi = match end.checked_sub(1).and_then(|last| self.span_at(last)) {
            Some((s, _)) => {
                let from = s.max(start);
                from + (end - from) / 2
            }
            None => end,
        };
        (lo, hi.max(lo))
    }

    /// `words` with the words heard in chunk `[start, end)` (absolute times) merged in, in any
    /// order of chunks: the words already heard outside the chunk's own part are kept.
    pub(crate) fn merge(&self, words: &[Word], start: u64, end: u64, mut heard: Vec<Word>) -> Vec<Word> {
        heard.sort_by_key(|w| w.start_ms);
        let (lo, hi) = self.owned(start, end);
        // existing[< lo] ++ heard[lo..hi) ++ existing[>= hi]
        merge_words(&merge_words(words, &heard, lo), words, hi)
    }
}
