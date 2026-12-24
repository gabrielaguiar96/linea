//! Splits the lyrics where the audio's offset changes. A clip is the studio recording with scenes
//! inserted or parts cut: its offset from the LRC is constant by sections, changes seldom, and an
//! inserted scene is a pause of the voice longer than the LRC's.

use std::ops::Range;

use super::gate::median;
use super::{js_round, Anchor, LyricLine, Word};

/// A thousand is one anchor, of a line the lyrics have once, that disagrees with its section.
type Cost = i64;
/// An anchor this far from its section's offset disagrees with it altogether; nearer, in
/// proportion. Two sections differ by at least as much: less is drift, not a scene.
const AGREE_MS: i64 = 1_500;
/// A line whose text the lyrics repeat may have been matched to another repetition of it.
const REPEATED_WEIGHT: Cost = 500;
const UNIQUE_WEIGHT: Cost = 1_000;
/// A change nothing explains must win over more than two anchors.
const CHANGE: Cost = 2_200;
/// A change a pause of the voice explains, over more than one.
const CHANGE_AT_PAUSE: Cost = 1_100;
/// More for a change whose audio, added or taken, was not all transcribed yet: the anchors that
/// would deny it may be there.
const UNHEARD: Cost = 1_000;
/// Each line a change leaves without a place, after the new section begins or before the old one
/// ends: a cut takes them with it, a chorus matched to another repetition pretends to.
const LEFT_OUT: Cost = 250;
/// How far from the end of the pause a line may start and still be the one the voice returns with.
const ONSET_MS: i64 = 500;

/// Consecutive lines with one offset.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Section {
    pub lines: Range<usize>,
    /// The median of the anchors that agree with the section.
    pub offset_ms: i64,
}

/// What was heard of the audio so far.
pub(super) struct Voice {
    /// The transcribed spans, `[start, end)`.
    covered: Vec<(i64, i64)>,
    /// The silences between two heard words, each inside one covered span: what was not transcribed
    /// yet is not a pause.
    pauses: Vec<(i64, i64)>,
}

impl Voice {
    pub fn new(words: &[Word], covered: &[(u64, u64)]) -> Self {
        let covered: Vec<(i64, i64)> = covered.iter().map(|&(s, e)| (s as i64, e.min(i64::MAX as u64) as i64)).collect();
        let mut voice = Self { covered, pauses: Vec::new() };
        voice.pauses = words
            .windows(2)
            .map(|pair| (pair[0].end_ms as i64, pair[1].start_ms as i64))
            .filter(|&(from, to)| from < to && voice.heard(from, to))
            .collect();
        voice
    }

    /// Everything from `from` to `to` was transcribed.
    fn heard(&self, from: i64, to: i64) -> bool {
        self.covered.iter().any(|&(start, end)| start <= from && to <= end)
    }

    /// The length of the longest pause the voice returns from at `at`; 0 when it does not.
    fn pause_before(&self, at: i64) -> i64 {
        self.pauses.iter().filter(|&&(_, end)| (end - at).abs() <= ONSET_MS).map(|&(start, end)| end - start).max().unwrap_or(0)
    }
}

fn offset_of(anchor: &Anchor) -> i64 {
    anchor.audio_ms as i64 - anchor.lyric_ms as i64
}

fn agrees(anchor: &Anchor, offset: i64) -> bool {
    (offset_of(anchor) - offset).abs() < AGREE_MS
}

/// Where an offset starts: at its first line, and because of a pause or not.
struct Start {
    line: usize,
    offset: i64,
    explained: bool,
}

struct Lyrics<'a> {
    stamps: Vec<Option<i64>>,
    anchor_of: Vec<Option<&'a Anchor>>,
    /// What each line's anchor counts for.
    weights: Vec<Cost>,
}

/// Splits `lines` in sections, in order and without gaps. `anchors` has at most one per line;
/// `occurrences[i]` is how many lines share line `i`'s text.
pub(super) fn split(lines: &[LyricLine], anchors: &[&Anchor], occurrences: &[usize], voice: &Voice) -> Vec<Section> {
    let mut anchor_of: Vec<Option<&Anchor>> = vec![None; lines.len()];
    for &anchor in anchors {
        anchor_of[anchor.line] = Some(anchor);
    }
    let lyrics = Lyrics {
        stamps: lines.iter().map(|l| l.timestamp_ms.map(|t| t as i64)).collect(),
        anchor_of,
        weights: occurrences.iter().map(|&n| if n == 1 { UNIQUE_WEIGHT } else { REPEATED_WEIGHT }).collect(),
    };
    let starts = lyrics.cheapest(voice);
    let mut sections: Vec<Section> = Vec::with_capacity(starts.len());
    for (k, start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(lines.len(), |next| next.line);
        let own: Vec<&Anchor> =
            lyrics.anchor_of[start.line..end].iter().flatten().copied().filter(|a| agrees(a, start.offset)).collect();
        let heard: Vec<f64> = own.iter().map(|a| offset_of(a) as f64).collect();
        let mut first = start.line;
        if let (Some(before), Some(next)) = (sections.last_mut(), own.first()) {
            let last = lyrics.last_agreeing(before);
            if last.is_some_and(|a| !voice.heard(a.audio_ms as i64, next.audio_ms as i64)) {
                // It changed somewhere in what was not transcribed yet. The session came to it from
                // the later section, whose offset those lines have had so far: they keep it.
                first = last.map_or(first, |a| a.line + 1);
            } else if !start.explained {
                first = lyrics.nearest_boundary(before, last, next);
            }
            before.lines.end = first;
        }
        let offset_ms = median(&heard).map_or(start.offset, |m| js_round(m) as i64);
        sections.push(Section { lines: first..end, offset_ms });
    }
    sections
}

impl Lyrics<'_> {
    /// The cheapest way to give every line an offset (Viterbi over the lines; the states are the
    /// anchors' own offsets): each anchor that disagrees with its line's offset costs, and so does
    /// each change of offset.
    fn cheapest(&self, voice: &Voice) -> Vec<Start> {
        let mut offsets: Vec<i64> = self.anchor_of.iter().flatten().map(|a| offset_of(a)).collect();
        offsets.sort_unstable();
        offsets.dedup();
        let mut cost: Vec<Cost> = vec![0; offsets.len()];
        // Per line and state, the state of the line before, and whether a pause explains the change.
        let mut came_from: Vec<Vec<(usize, bool)>> = Vec::with_capacity(self.stamps.len());
        for (line, stamp) in self.stamps.iter().enumerate() {
            let mut next = cost.clone();
            let mut from: Vec<(usize, bool)> = (0..offsets.len()).map(|s| (s, false)).collect();
            if let (Some(stamp), true) = (*stamp, line > 0) {
                for (to, &new) in offsets.iter().enumerate() {
                    let pause = voice.pause_before(stamp + new);
                    for (state, &old) in offsets.iter().enumerate() {
                        if (new - old).abs() < AGREE_MS || cost[state] + CHANGE_AT_PAUSE >= next[to] {
                            continue;
                        }
                        // The pause has room for what the change adds: with the old offset the
                        // line would start inside it, with the new one it starts as the voice returns.
                        let explained = new > old && pause >= new - old;
                        let total =
                            cost[state] + if explained { CHANGE_AT_PAUSE } else { self.unexplained(line, old, new, voice) };
                        // A tie keeps the earlier change: the first line the voice returns with.
                        if total < next[to] {
                            next[to] = total;
                            from[to] = (state, explained);
                        }
                    }
                }
            }
            if let Some(anchor) = self.anchor_of[line] {
                for (total, &offset) in next.iter_mut().zip(&offsets) {
                    *total += self.weights[line] * (offset_of(anchor) - offset).abs().min(AGREE_MS) / AGREE_MS;
                }
            }
            cost = next;
            came_from.push(from);
        }

        let Some(mut state) = (0..offsets.len()).min_by_key(|&s| cost[s]) else {
            return vec![Start { line: 0, offset: 0, explained: false }];
        };
        let mut starts = Vec::new();
        for (line, from) in came_from.iter().enumerate().rev() {
            let (previous, explained) = from[state];
            if previous != state {
                starts.push(Start { line, offset: offsets[state], explained });
                state = previous;
            }
        }
        starts.push(Start { line: 0, offset: offsets[state], explained: false });
        starts.reverse();
        starts
    }

    /// The cost of a change at `line` that no pause explains.
    fn unexplained(&self, line: usize, old: i64, new: i64, voice: &Voice) -> Cost {
        let Some(stamp) = self.stamps[line] else { return CHANGE };
        let before = || self.stamps[..line].iter().rev().flatten();
        let after = || self.stamps[line..].iter().flatten();
        let last = before().next().copied().unwrap_or(stamp);
        let late = before().take_while(|&&t| t + old > stamp + new).count();
        let early = after().take_while(|&&t| t + new < last + old).count();
        let heard = voice.heard(stamp + new.min(old), stamp + new.max(old));
        CHANGE + if heard { 0 } else { UNHEARD } + LEFT_OUT * (late + early) as Cost
    }

    fn last_agreeing(&self, section: &Section) -> Option<&Anchor> {
        self.anchor_of[section.lines.clone()].iter().rev().flatten().copied().find(|a| agrees(a, section.offset_ms))
    }

    /// The first line of the section of `next`, its first anchor, when no pause says where it
    /// starts, given the `last` anchor of the section before: each line goes with the nearest anchor, but none stays behind that would start after
    /// the new section is already being sung.
    fn nearest_boundary(&self, before: &Section, last: Option<&Anchor>, next: &Anchor) -> usize {
        let last = last.map_or(before.lines.start, |a| a.line);
        let too_late = |i: usize| self.stamps[i].is_some_and(|t| t + before.offset_ms >= next.audio_ms as i64);
        (last + 1..next.line).find(|&i| next.line - i < i - last || too_late(i)).unwrap_or(next.line)
    }
}
