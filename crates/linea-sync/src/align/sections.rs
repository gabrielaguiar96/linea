//! Splits the lyrics where the audio's offset changes. A clip is the studio recording with scenes
//! inserted or parts cut: its offset from the LRC is constant by sections, changes seldom, and an
//! inserted scene is a pause of the voice, or of all sound, longer than the LRC's.

use std::cmp::Reverse;
use std::ops::Range;

use super::gate::median;
use super::{js_round, Anchor, HeardAudio, LyricLine};

/// A thousand is one anchor, of a line the lyrics have once, that disagrees with its section.
type Cost = i64;
/// An anchor this far from its section's offset disagrees with it altogether; nearer, in
/// proportion. Two sections differ by at least as much: less is drift, not a scene.
const AGREE_MS: i64 = 1_500;
/// A line whose text the lyrics repeat may have been matched to another repetition of it.
const REPEATED_WEIGHT: Cost = 500;
const UNIQUE_WEIGHT: Cost = 1_000;
/// A change nothing explains must win over more than two anchors. (The last thousandth: in a tie,
/// fewer sections.)
const CHANGE: Cost = 2_201;
/// A change a pause explains, over more than one.
const CHANGE_AT_PAUSE: Cost = 1_101;
/// More for a change whose audio, added or taken, was not all transcribed yet: the anchors that
/// would deny it may be there.
const UNHEARD: Cost = 1_000;
/// Each line a change leaves without a place, after the new section begins or before the old one
/// ends: a cut takes them with it, a chorus matched to another repetition pretends to.
const LEFT_OUT: Cost = 150;
/// A line that would start where there is no sound, and its change to where the sound returns. Next
/// to nothing: they decide where the anchors say nothing, and never against one. When one more
/// anchor after it keeps the offset, it is the line's own time that is off.
const IN_QUIET: Cost = 2;
const CHANGE_AT_RETURN: Cost = 1;
/// How far from the end of the pause a line may start and still be the one the voice returns with.
const ONSET_MS: i64 = 500;
/// The offsets tried are the anchors' own, those most anchors agree with first: one this near one
/// already taken is the same (a section's own is the median of its anchors anyway), and no song has
/// this many. They bound the work on a long one.
const SAME_OFFSET_MS: i64 = 100;
const MAX_OFFSETS: usize = 64;
/// More than any answer costs.
const NEVER: Cost = Cost::MAX / 4;

/// Consecutive lines with one offset.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Section {
    pub lines: Range<usize>,
    /// The median of the anchors that agree with the section; where the sound returns, for the one
    /// section that needs none.
    pub offset_ms: i64,
    /// It starts where the voice, or the sound, returns from a pause that explains it.
    pub explained: bool,
}

/// What was heard of the audio so far.
pub(super) struct Voice {
    duration_ms: i64,
    /// The transcribed spans, `[start, end)`, merged.
    covered: Vec<(i64, i64)>,
    /// The silences between two heard words and the quiet spans, by end, each inside one covered
    /// span: what was not transcribed yet is not a pause.
    pauses: Vec<(i64, i64)>,
    /// Where the sound almost vanishes, with no word heard, until it returns.
    quiet: Vec<(i64, i64)>,
}

impl Voice {
    pub fn new(audio: &HeardAudio) -> Self {
        let ms = |t: u64| t.min(i64::MAX as u64) as i64;
        let mut covered: Vec<(i64, i64)> = Vec::with_capacity(audio.covered.len());
        let mut spans: Vec<(i64, i64)> = audio.covered.iter().map(|&(s, e)| (ms(s), ms(e))).collect();
        spans.sort_unstable();
        for (start, end) in spans {
            match covered.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => covered.push((start, end)),
            }
        }
        let mut voice = Self { duration_ms: ms(audio.duration_ms), covered, pauses: Vec::new(), quiet: Vec::new() };
        // The end of the words so far: one may end inside the one before it.
        let mut said = None;
        for word in audio.words {
            let (start, end) = (ms(word.start_ms), ms(word.end_ms));
            if let Some(from) = said.filter(|&from| from < start && voice.heard(from, start)) {
                voice.pauses.push((from, start));
            }
            said = said.max(Some(end));
        }
        for &(start, end) in audio.quiet {
            let (start, end) = (ms(start), ms(end));
            // The sound returns inside what was transcribed; the quiet may have begun before it.
            let Some(&(from, _)) = voice.covered.iter().find(|&&(s, e)| s < end && end < e) else { continue };
            let start = start.max(from);
            let first = audio.words.partition_point(|w| ms(w.start_ms) < start);
            if end < voice.duration_ms && audio.words.get(first).is_none_or(|w| ms(w.start_ms) >= end - ONSET_MS) {
                // A line that would start just before it has no time to be sung either.
                voice.quiet.push((start - ONSET_MS, end));
            }
        }
        voice.pauses.extend(&voice.quiet);
        voice.pauses.sort_unstable_by_key(|&(_, end)| end);
        voice
    }

    /// Everything from `from` to `to` that the audio has was transcribed.
    pub fn heard(&self, from: i64, to: i64) -> bool {
        let (from, to) = (from.max(0), to.min(self.duration_ms));
        from >= to || self.covered.iter().any(|&(start, end)| start <= from && to <= end)
    }

    /// The length of the longest pause the voice returns from at `at`; 0 when it does not.
    pub fn pause_before(&self, at: i64) -> i64 {
        let first = self.pauses.partition_point(|&(_, end)| end < at - ONSET_MS);
        self.pauses[first..].iter().take_while(|&&(_, end)| end <= at + ONSET_MS).map(|&(start, end)| end - start).max().unwrap_or(0)
    }

    /// The quiet span that ends at `at` has the line that would start at `without`.
    fn returns(&self, at: i64, without: i64) -> bool {
        self.quiet.iter().any(|&(start, end)| (end - at).abs() <= ONSET_MS && start <= without && without < end - AGREE_MS)
    }

    /// The pause that ends at `at` has room for what a change from `old` to `new` adds.
    fn explains(&self, at: i64, old: i64, new: i64) -> bool {
        new - old >= AGREE_MS && self.pause_before(at) >= new - old
    }
}

fn offset_of(anchor: &Anchor) -> i64 {
    anchor.audio_ms as i64 - anchor.lyric_ms as i64
}

pub(super) fn agrees(anchor: &Anchor, offset: i64) -> bool {
    (offset_of(anchor) - offset).abs() < AGREE_MS
}

/// An offset a section may have.
#[derive(Clone, Copy)]
struct State {
    offset: i64,
    /// No anchor has it: with it this line, which would start in a quiet span, starts as the sound
    /// returns. It begins there or not at all.
    returns_with: Option<usize>,
}

/// Where a state starts.
struct Start {
    line: usize,
    state: State,
}

struct Lyrics<'a> {
    stamps: Vec<Option<i64>>,
    /// The stamps there are, and how many come before each line.
    timed: Vec<i64>,
    timed_before: Vec<usize>,
    anchor_of: Vec<Option<&'a Anchor>>,
    /// What each line's anchor counts for.
    weights: Vec<Cost>,
    /// Lines with something to sing: an empty one may mark where a pause begins.
    sung: Vec<bool>,
}

/// Splits `lines` in sections, in order and without gaps. `anchors` has at most one per line;
/// `occurrences[i]` is how many lines share line `i`'s text.
pub(super) fn split(lines: &[LyricLine], anchors: &[&Anchor], occurrences: &[usize], voice: &Voice) -> Vec<Section> {
    let mut anchor_of: Vec<Option<&Anchor>> = vec![None; lines.len()];
    for &anchor in anchors {
        anchor_of[anchor.line] = Some(anchor);
    }
    let stamps: Vec<Option<i64>> = lines.iter().map(|l| l.timestamp_ms.map(|t| t as i64)).collect();
    let before = |count: &mut usize, stamp: &Option<i64>| Some(std::mem::replace(count, *count + stamp.is_some() as usize));
    let lyrics = Lyrics {
        timed: stamps.iter().flatten().copied().collect(),
        timed_before: stamps.iter().scan(0, before).collect(),
        stamps,
        anchor_of,
        weights: occurrences.iter().map(|&n| if n == 1 { UNIQUE_WEIGHT } else { REPEATED_WEIGHT }).collect(),
        sung: lines.iter().map(|l| l.text.chars().any(char::is_alphanumeric)).collect(),
    };
    let starts = lyrics.cheapest(voice);
    let mut sections: Vec<Section> = Vec::with_capacity(starts.len());
    for (k, start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(lines.len(), |next| next.line);
        // The last line known to be sung before this section. An anchor after it that agrees with
        // this section is of this section, wherever the cheapest change was; but where the sound
        // returns is where it returns.
        let last = sections.last().map(|before| lyrics.last_agreeing(before));
        let from = last.map_or(0, |last| last.filter(|_| start.state.returns_with.is_none()).map_or(start.line, |a| a.line + 1));
        let own: Vec<&Anchor> =
            lyrics.anchor_of[from..end].iter().flatten().copied().filter(|a| agrees(a, start.state.offset)).collect();
        if sections.is_empty() && own.is_empty() && k + 1 < starts.len() {
            continue;
        }
        let (mut first, mut explained) = (from, start.state.returns_with.is_some());
        if let (Some(before), Some(last)) = (sections.last_mut(), last) {
            match own.first() {
                _ if explained => {}
                Some(next) => (first, explained) = lyrics.boundary(before, last, start, next, voice),
                // Only on the way to the next one: it has no evidence of its own.
                None => {
                    before.lines.end = end;
                    continue;
                }
            }
            before.lines.end = first;
        }
        let heard: Vec<f64> = own.iter().map(|a| offset_of(a) as f64).collect();
        let offset_ms = median(&heard).map_or(start.state.offset, |m| js_round(m) as i64);
        sections.push(Section { lines: first..end, offset_ms, explained });
    }
    sections
}

impl Lyrics<'_> {
    /// The offsets to try, in order: the anchors' own, and those that take a line out of a quiet span.
    fn states(&self, voice: &Voice) -> Vec<State> {
        let mut offsets: Vec<(i64, Cost)> =
            self.anchor_of.iter().zip(&self.weights).filter_map(|(a, &weight)| Some((offset_of((*a)?), weight))).collect();
        offsets.sort_unstable();
        // What the anchors around each offset would cost less with it than with a far one.
        let mut from = 0;
        let mut supported: Vec<(Cost, i64)> = offsets
            .iter()
            .map(|&(offset, _)| {
                from += offsets[from..].partition_point(|o| o.0 <= offset - AGREE_MS);
                let near = offsets[from..].iter().take_while(|o| o.0 < offset + AGREE_MS);
                (near.map(|&(o, weight)| weight * (AGREE_MS - (o - offset).abs()) / AGREE_MS).sum(), offset)
            })
            .collect();
        supported.sort_unstable_by_key(|&(support, offset)| (Reverse(support), offset));
        let mut states: Vec<State> = Vec::new();
        for (_, offset) in supported {
            if states.len() < MAX_OFFSETS && states.iter().all(|s| (s.offset - offset).abs() >= SAME_OFFSET_MS) {
                states.push(State { offset, returns_with: None });
            }
        }
        states.sort_unstable_by_key(|s| s.offset);
        let anchored = states.len();
        for &(start, end) in &voice.quiet {
            // The first line that would start in it, by each offset; the next ones follow it.
            let mut found = vec![false; anchored];
            for (line, stamp) in self.stamps.iter().enumerate().filter(|&(line, _)| line > 0 && self.in_quiet(line)) {
                let Some(stamp) = stamp else { continue };
                let inside = among(&states[..anchored], start - stamp, end - AGREE_MS - stamp);
                if inside.clone().any(|s| !found[s]) {
                    states.push(State { offset: end - stamp, returns_with: Some(line) });
                }
                found[inside].fill(true);
            }
        }
        states.sort_unstable_by_key(|s| (s.offset, s.returns_with));
        states
    }

    /// Whether `line` says something about where there is no sound: it is sung, and was not heard.
    fn in_quiet(&self, line: usize) -> bool {
        self.sung[line] && self.anchor_of[line].is_none()
    }

    /// The cheapest way to give every line an offset (Viterbi over the lines): each anchor that
    /// disagrees with its line's offset costs, each line that would start where there is no sound,
    /// and each change of offset.
    fn cheapest(&self, voice: &Voice) -> Vec<Start> {
        let states = self.states(voice);
        let mut cost: Vec<Cost> = states.iter().map(|s| if s.returns_with.is_some() { NEVER } else { 0 }).collect();
        // Per line and state, the state of the line before.
        let mut came_from: Vec<u32> = Vec::with_capacity(self.stamps.len() * states.len());
        // The states a section may already have, cheapest first.
        let mut by_cost: Vec<usize> = (0..states.len()).filter(|&s| states[s].returns_with.is_none()).collect();
        for (line, stamp) in self.stamps.iter().enumerate() {
            let mut next = cost.clone();
            let from = came_from.len();
            came_from.extend(0..states.len() as u32);
            if let (Some(stamp), true) = (*stamp, line > 0) {
                by_cost.sort_by_key(|&s| cost[s]);
                let least = by_cost.first().map_or(0, |&s| cost[s]);
                let quiet = !voice.quiet.is_empty() && self.in_quiet(line);
                let begins = |s: &&(usize, &State)| s.1.returns_with.is_none_or(|own| own == line);
                for (to, &State { offset: new, .. }) in states.iter().enumerate().filter(|s| begins(&s)) {
                    if least + if quiet { CHANGE_AT_RETURN } else { CHANGE_AT_PAUSE } >= next[to] {
                        continue;
                    }
                    let pause = voice.pause_before(stamp + new);
                    let change = match pause {
                        AGREE_MS.. if quiet => CHANGE_AT_RETURN,
                        AGREE_MS.. => CHANGE_AT_PAUSE,
                        _ => CHANGE,
                    };
                    for &state in &by_cost {
                        if cost[state] + change >= next[to] {
                            break;
                        }
                        let old = states[state].offset;
                        if (new - old).abs() < AGREE_MS {
                            continue;
                        }
                        let total = cost[state]
                            + if quiet && voice.returns(stamp + new, stamp + old) {
                                CHANGE_AT_RETURN
                            } else if new > old && pause >= new - old {
                                // The pause has room for what the change adds: with the old offset
                                // the line would start inside it, with the new one it starts as the
                                // voice returns.
                                CHANGE_AT_PAUSE
                            } else {
                                self.unexplained(line, stamp, old, new, voice)
                            };
                        // A tie keeps the earlier change: the first line the voice returns with.
                        if total < next[to] {
                            next[to] = total;
                            came_from[from + to] = state as u32;
                        }
                    }
                }
            }
            if let Some(anchor) = self.anchor_of[line] {
                for (total, state) in next.iter_mut().zip(&states) {
                    *total += self.weights[line] * (offset_of(anchor) - state.offset).abs().min(AGREE_MS) / AGREE_MS;
                }
            }
            if let Some(stamp) = stamp.filter(|_| self.in_quiet(line)) {
                for &(start, end) in &voice.quiet {
                    for total in &mut next[among(&states, start - stamp, end - AGREE_MS - stamp)] {
                        *total += IN_QUIET;
                    }
                }
            }
            cost = next;
            by_cost.extend((0..states.len()).filter(|&s| states[s].returns_with == Some(line) && cost[s] < NEVER));
        }

        let Some(mut state) = (0..states.len()).min_by_key(|&s| cost[s]) else {
            return vec![Start { line: 0, state: State { offset: 0, returns_with: None } }];
        };
        let mut starts = Vec::new();
        for line in (0..self.stamps.len()).rev() {
            let previous = came_from[line * states.len() + state] as usize;
            if previous != state {
                starts.push(Start { line, state: states[state] });
                state = previous;
            }
        }
        starts.push(Start { line: 0, state: states[state] });
        starts.reverse();
        starts
    }

    /// The cost of a change at `line`, stamped `stamp`, that no pause explains.
    fn unexplained(&self, line: usize, stamp: i64, old: i64, new: i64, voice: &Voice) -> Cost {
        let (before, after) = self.timed.split_at(self.timed_before[line]);
        let last = before.last().copied().unwrap_or(stamp);
        // The same overlap, seen from each side.
        let late = before.len() - before.partition_point(|t| t + old <= stamp + new);
        let early = after.partition_point(|t| t + new < last + old);
        let heard = voice.heard(stamp + new.min(old), stamp + new.max(old));
        CHANGE + if heard { 0 } else { UNHEARD } + LEFT_OUT * late.max(early) as Cost
    }

    fn last_agreeing(&self, section: &Section) -> Option<&Anchor> {
        self.anchor_of[section.lines.clone()].iter().rev().flatten().copied().find(|a| agrees(a, section.offset_ms))
    }

    /// The first line of the section `start` begins, whose first anchor is `next`, given the `last`
    /// anchor of the section `before` it, and whether a pause explains it.
    fn boundary(&self, before: &Section, last: Option<&Anchor>, start: &Start, next: &Anchor, voice: &Voice) -> (usize, bool) {
        let from = last.map_or(before.lines.start, |a| a.line);
        let (old, new) = (last.map_or(before.offset_ms, offset_of), offset_of(next));
        // The line the voice returns with, after a pause that has room for the change: the cheapest
        // one, or, when the section drifts away from its first anchor, the first one by that anchor.
        let returns = |i: usize, old: i64, new: i64| self.stamps[i].is_some_and(|t| voice.explains(t + new, old, new));
        let mut gap = from + 1..=next.line;
        if gap.contains(&start.line) && returns(start.line, before.offset_ms, start.state.offset) {
            return (start.line, true);
        }
        if let Some(line) = gap.find(|&i| returns(i, old, new)) {
            return (line, true);
        }
        // Each line goes with the nearest anchor, but none stays behind that would start after the
        // new section is already being sung.
        let too_late = |i: usize| self.stamps[i].is_some_and(|t| t + before.offset_ms >= next.audio_ms as i64);
        ((from + 1..next.line).find(|&i| next.line - i < i - from || too_late(i)).unwrap_or(next.line), false)
    }
}

/// The states with an offset in `[from, to)`; `states` are by offset.
fn among(states: &[State], from: i64, to: i64) -> Range<usize> {
    let start = states.partition_point(|s| s.offset < from);
    start..states.partition_point(|s| s.offset < to).max(start)
}
