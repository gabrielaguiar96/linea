//! Splits the lyrics where the audio's offset changes. A clip is the studio recording with scenes
//! inserted or parts cut: its offset from the LRC is constant by sections, changes seldom, and an
//! inserted scene is a pause of the voice, or of all sound, longer than the LRC's.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::ops::Range;

use super::gate::median;
use super::anchors::may_be;
use super::tokenize::tokenize;
use super::{js_round, Anchor, HeardAudio, LyricLine};

/// A thousand is one anchor, of a line the lyrics have once, that disagrees with its section.
type Cost = i64;
/// An anchor this far from its section's offset disagrees with it altogether; nearer, in
/// proportion. Two sections differ by at least as much: less is drift, not a scene.
pub(super) const AGREE_MS: i64 = 1_500;
/// A line whose text the lyrics repeat may have been matched to another repetition of it: it counts for
/// half against the offsets by which another line with its words is being sung there. The others it
/// denies as a line the lyrics have once does, but only between two of those: a song may repeat its
/// chorus past the end of the lyrics, and nothing in them would explain it.
const REPEATED_WEIGHT: Cost = 500;
const UNIQUE_WEIGHT: Cost = 1_000;
/// A change nothing explains must win over more than two anchors.
const CHANGE: Cost = 2_200;
/// A change a pause explains, over more than one.
const CHANGE_AT_PAUSE: Cost = 1_100;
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

/// What an answer costs up to a line, and how many times its offset changes: in a tie, fewer.
type Total = (Cost, u32);
/// More than any answer costs.
const NEVER: Total = (Cost::MAX / 4, 0);

fn with_change((cost, changes): Total, change: Cost) -> Total {
    (cost + change, changes + 1)
}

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
    /// Where a line that would start has no time to be sung before the sound returns, or no sound at
    /// all: the quiet spans with no word heard, and just before them.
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
                voice.pauses.push((start, end));
                voice.quiet.push(((start - ONSET_MS).max(from), end));
            }
        }
        voice.pauses.sort_unstable_by_key(|&(_, end)| end);
        voice
    }

    /// Everything from `from` to `to` that the audio has was transcribed.
    pub fn heard(&self, from: i64, to: i64) -> bool {
        let (from, to) = (from.max(0), to.min(self.duration_ms));
        from >= to || self.covered.iter().any(|&(start, end)| start <= from && to <= end)
    }

    /// The whole track was transcribed.
    pub fn whole(&self) -> bool {
        self.heard(0, self.duration_ms)
    }

    /// The length of the longest pause the voice returns from at `at`; 0 when it does not.
    pub fn pause_before(&self, at: i64) -> i64 {
        let first = self.pauses.partition_point(|&(_, end)| end < at - ONSET_MS);
        self.pauses[first..].iter().take_while(|&&(_, end)| end <= at + ONSET_MS).map(|&(start, end)| end - start).max().unwrap_or(0)
    }

    /// The sound returns at `at` for a line that would start at `without`, where there is none.
    pub fn returns(&self, at: i64, without: i64) -> bool {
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
    /// As they are shown: never decreasing, whatever order the LRC has.
    stamps: Vec<Option<i64>>,
    /// The stamps there are, and how many come before each line.
    timed: Vec<i64>,
    timed_before: Vec<usize>,
    anchor_of: Vec<Option<&'a Anchor>>,
    /// What each line's anchor counts for, at least.
    weights: Vec<Cost>,
    /// The offsets, `(from, to)`, by which another line with the words of each line is sung where the
    /// line's anchor was heard. `None` when that does not tell: the lyrics have the line once, or no such
    /// line was heard before it, or none after it. All are until the whole track was transcribed: what would explain an
    /// anchor may be in the audio still to come.
    elsewhere: Vec<Option<Vec<(i64, i64)>>>,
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
    let mut latest = 0;
    let mut shown = |stamp: u64| {
        latest = latest.max(stamp as i64);
        latest
    };
    let stamps: Vec<Option<i64>> = lines.iter().map(|l| l.timestamp_ms.map(&mut shown)).collect();
    let before = |count: &mut usize, stamp: &Option<i64>| Some(std::mem::replace(count, *count + stamp.is_some() as usize));
    let lyrics = Lyrics {
        elsewhere: match voice.whole() {
            true => elsewhere(lines, &stamps, &anchor_of, occurrences),
            false => vec![None; lines.len()],
        },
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
        let mut first = if own.is_empty() { start.line } else { from };
        let mut explained = start.state.returns_with.is_some();
        if let (Some(before), Some(last)) = (sections.last_mut(), last) {
            if let (Some(next), false) = (own.first(), explained) {
                (first, explained) = lyrics.boundary(before, last, start, next, voice);
            }
            before.lines.end = first;
        }
        let heard: Vec<f64> = own.iter().map(|a| offset_of(a) as f64).collect();
        let offset_ms = median(&heard).map_or(start.state.offset, |m| js_round(m) as i64);
        sections.push(Section { lines: first..end, offset_ms, explained });
    }
    sections
}

/// The words of each line, each by its number, which is quicker to compare.
pub(super) fn word_numbers(lines: &[LyricLine]) -> Vec<Vec<usize>> {
    let mut numbers: HashMap<String, usize> = HashMap::new();
    let mut number = |word: String| {
        let next = numbers.len();
        *numbers.entry(word).or_insert(next)
    };
    lines.iter().map(|l| tokenize(&l.text).into_iter().map(&mut number).collect()).collect()
}

/// [`Lyrics::elsewhere`], with the whole track transcribed.
fn elsewhere(lines: &[LyricLine], stamps: &[Option<i64>], anchor_of: &[Option<&Anchor>], occurrences: &[usize]) -> Vec<Option<Vec<(i64, i64)>>> {
    let words = word_numbers(lines);
    // The anchors of the lines the lyrics have once, by line.
    let once: Vec<&Anchor> = anchor_of.iter().zip(occurrences).filter(|&(_, &n)| n == 1).filter_map(|(a, _)| *a).collect();
    let of = |(line, anchor): (usize, &Option<&Anchor>)| {
        // One the lyrics have once counts whole anyway.
        let anchor = anchor.filter(|_| occurrences[line] > 1)?;
        let before = once.iter().any(|a| a.line < line && a.audio_ms < anchor.audio_ms);
        let after = once.iter().any(|a| a.line > line && a.audio_ms > anchor.audio_ms);
        if !(before && after) {
            return None;
        }
        let heard = anchor.audio_ms as i64;
        let others = (0..lines.len()).filter(|&other| other != line && may_be(&words[line], &words[other]));
        let sung_there = others.filter_map(|other| {
            let start = stamps[other]?;
            let end = stamps[other + 1..].iter().flatten().next().copied().unwrap_or(start);
            Some((heard - end - AGREE_MS, heard - start + AGREE_MS))
        });
        Some(sung_there.collect())
    };
    anchor_of.iter().enumerate().map(of).collect()
}

impl Lyrics<'_> {
    /// What the anchor of `line` costs a section with `offset`.
    fn denies(&self, line: usize, anchor: &Anchor, offset: i64) -> Cost {
        let unexplained = |ranges: &Vec<(i64, i64)>| !ranges.iter().any(|&(from, to)| from < offset && offset < to);
        let weight = if self.elsewhere[line].as_ref().is_some_and(unexplained) { UNIQUE_WEIGHT } else { self.weights[line] };
        weight * (offset_of(anchor) - offset).abs().min(AGREE_MS) / AGREE_MS
    }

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

    /// What a change from `old` to `new` at `line` costs when it is explained: with the old offset
    /// the line would start in a pause that has room for what the change adds, or where there is no
    /// sound, and with the new one it starts as the voice, or the sound, returns.
    fn explained(&self, line: usize, old: i64, new: i64, voice: &Voice) -> Option<Cost> {
        let stamp = self.stamps[line]?;
        if self.in_quiet(line) && voice.returns(stamp + new, stamp + old) {
            return Some(CHANGE_AT_RETURN);
        }
        voice.explains(stamp + new, old, new).then_some(CHANGE_AT_PAUSE)
    }

    /// Whether `line` says something about where there is no sound: it is sung, and was not heard.
    fn in_quiet(&self, line: usize) -> bool {
        self.sung[line] && self.anchor_of[line].is_none()
    }

    /// The cheapest way to give every line an offset (Viterbi over the lines): each anchor that
    /// disagrees with its line's offset costs, each line that would start where there is no sound,
    /// and each change of offset. A section ends only after an anchor agreed with it, or when the
    /// return of the sound began it: an offset nothing was heard with is no way to another one.
    fn cheapest(&self, voice: &Voice) -> Vec<Start> {
        let states = self.states(voice);
        let mut cost: Vec<Total> = states.iter().map(|s| if s.returns_with.is_some() { NEVER } else { (0, 0) }).collect();
        // Whether the section each state is in may end.
        let mut proven: Vec<bool> = vec![false; states.len()];
        // Per line and state, the state of the line before.
        let mut came_from: Vec<u32> = Vec::with_capacity(self.stamps.len() * states.len());
        // The states a section may already have, cheapest first.
        let mut by_cost: Vec<usize> = (0..states.len()).filter(|&s| states[s].returns_with.is_none()).collect();
        for (line, stamp) in self.stamps.iter().enumerate() {
            let (mut next, mut proven_next) = (cost.clone(), proven.clone());
            let from = came_from.len();
            came_from.extend(0..states.len() as u32);
            if let (Some(stamp), true) = (*stamp, line > 0) {
                by_cost.sort_by_key(|&s| cost[s]);
                let least = by_cost.first().map_or((0, 0), |&s| cost[s]);
                let quiet = !voice.quiet.is_empty() && self.in_quiet(line);
                for (to, &State { offset: new, returns_with }) in states.iter().enumerate() {
                    let begins = returns_with.is_none_or(|own| own == line);
                    if !begins || with_change(least, if quiet { CHANGE_AT_RETURN } else { CHANGE_AT_PAUSE }) >= next[to] {
                        continue;
                    }
                    let pause = voice.pause_before(stamp + new) >= AGREE_MS;
                    let change = match pause {
                        true if quiet => CHANGE_AT_RETURN,
                        true => CHANGE_AT_PAUSE,
                        false => CHANGE,
                    };
                    for &state in &by_cost {
                        if with_change(cost[state], change) >= next[to] {
                            break;
                        }
                        let old = states[state].offset;
                        if (new - old).abs() < AGREE_MS || !proven[state] {
                            continue;
                        }
                        let change = match pause.then(|| self.explained(line, old, new, voice)).flatten() {
                            // No anchor has this offset: only the return of the sound gives it.
                            change if returns_with.is_some() && change != Some(CHANGE_AT_RETURN) => continue,
                            Some(change) => change,
                            None => self.unexplained(line, stamp, old, new, voice),
                        };
                        // A tie keeps the earlier change: the first line the voice returns with.
                        let total = with_change(cost[state], change);
                        if total < next[to] {
                            next[to] = total;
                            proven_next[to] = returns_with.is_some();
                            came_from[from + to] = state as u32;
                        }
                    }
                }
            }
            if let Some(anchor) = self.anchor_of[line] {
                for ((total, proven), state) in next.iter_mut().zip(&mut proven_next).zip(&states) {
                    *proven |= agrees(anchor, state.offset);
                    total.0 += self.denies(line, anchor, state.offset);
                }
            }
            if let Some(stamp) = stamp.filter(|_| self.in_quiet(line)) {
                for &(start, end) in &voice.quiet {
                    for total in &mut next[among(&states, start - stamp, end - AGREE_MS - stamp)] {
                        total.0 += IN_QUIET;
                    }
                }
            }
            (cost, proven) = (next, proven_next);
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
        // The line a pause explains the change at: the cheapest one, or, when the section drifts away
        // from its first anchor, the first one by that anchor.
        let mut gap = from + 1..=next.line;
        if gap.contains(&start.line) && self.explained(start.line, before.offset_ms, start.state.offset, voice).is_some() {
            return (start.line, true);
        }
        if let Some(line) = gap.find(|&i| self.explained(i, old, new, voice).is_some()) {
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
