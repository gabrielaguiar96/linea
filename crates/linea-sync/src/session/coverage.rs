//! Which parts of the track are already transcribed, and where the next chunk goes (spec 4.4):
//! 15 s chunks with 2 s of overlap, the first from 2 s before the playhead, then ahead to the end,
//! then `[0, first start)`; a seek outside what is covered moves the next chunk to the playhead. A
//! chunk is only handed out once its audio is there: the first one there in that order.

use crate::align::{merge_words, Word};

const CHUNK_MS: u64 = 15_000;
const OVERLAP_MS: u64 = 2_000;

/// The covered time ranges `[start, end)`, sorted, disjoint and not touching.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Coverage {
    spans: Vec<(u64, u64)>,
}

/// The audio there is to choose a chunk from.
#[derive(Debug, Clone)]
pub(crate) struct Available {
    /// Where there is audio, in ms.
    pub have: Coverage,
    /// Where the track ends, once that is known.
    pub end: Option<u64>,
    /// More may come: a chunk cut short by the end of what is there waits for the rest of it.
    pub more: bool,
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

    /// All of `[start, end)` is covered.
    pub(super) fn holds(&self, start: u64, end: u64) -> bool {
        start >= end || self.span_at(start).is_some_and(|(_, e)| end <= e)
    }

    /// Where the first span that begins at or after `t` begins.
    pub(super) fn next_start(&self, t: u64) -> Option<u64> {
        self.spans.iter().map(|&(s, _)| s).find(|&s| s >= t)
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

    /// The next chunk, or `None` when nothing that is there is left to cover. In this order, the first
    /// one whose audio is there:
    /// - The playhead outside the covered spans (the start, or a seek): from `playhead − 2 s`.
    /// - Ahead of the last chunk (before the first chunk, ahead of the playhead: a session resumed
    ///   inside what was kept), from 2 s before each gap after it; past the end, the gaps from 0.
    ///
    /// A chunk is at most 15 s and stops 2 s into the next covered span. With all the audio there, the
    /// chunks are the same whatever order it came in.
    pub(crate) fn next_chunk(&self, audio: &Available, playhead: Option<u64>, last_end: Option<u64>) -> Option<(u64, u64)> {
        let playhead = playhead.filter(|&p| audio.end.is_none_or(|end| p < end));
        let here = playhead.filter(|&p| !self.contains(p)).and_then(|p| self.chunk(audio, p, p.saturating_sub(OVERLAP_MS)));
        let from_gap = |gap: u64| self.chunk(audio, gap, if gap > 0 && self.contains(gap - 1) { gap.saturating_sub(OVERLAP_MS) } else { gap });
        here.or_else(|| self.gaps(&audio.have, last_end.or(playhead).unwrap_or(0)).into_iter().find_map(from_gap))
            .or_else(|| self.gaps(&audio.have, 0).into_iter().find_map(from_gap))
    }

    /// Where each part of `have` that is not covered begins, from `from` on.
    fn gaps(&self, have: &Coverage, from: u64) -> Vec<u64> {
        let mut gaps = Vec::new();
        for &(start, end) in &have.spans {
            let mut t = start.max(from);
            while let Some(gap) = self.first_gap(t, end) {
                gaps.push(gap);
                t = self.next_start(gap).unwrap_or(end);
            }
        }
        gaps
    }

    /// The chunk that covers `at`, from `from` or from where the audio around `at` begins.
    fn chunk(&self, audio: &Available, at: u64, from: u64) -> Option<(u64, u64)> {
        let (first, last) = audio.have.span_at(at)?;
        let start = from.max(first);
        let next = self.next_start(start + 1).map_or(u64::MAX, |next| next.saturating_add(OVERLAP_MS));
        let end = (start + CHUNK_MS).min(next).min(audio.end.unwrap_or(u64::MAX));
        match end <= last {
            true => Some((start, end)),
            false => (!audio.more).then_some((start, last)),
        }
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
