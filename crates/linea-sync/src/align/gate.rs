// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/calibration.mjs
// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/parity.mjs (how `line_times` carries offsets)
//! Offset gate over word anchors, and per-section offsets for each lyric line.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use super::anchors::in_common;
use super::sections::{agrees, split, word_numbers, Section, Voice, AGREE_MS};
use linea_core::text::fold;
use super::{js_round, Anchor, Gate, HeardAudio, LyricLine};

const EARLY_MIN_INLIERS: usize = 3;
const EARLY_INLIER_WINDOW_MS: f64 = 500.0;
const EARLY_MIN_INLIER_RATIO: f64 = 0.6;
const MIN_UNIQUE_LINES: usize = 2;
const LOCAL_RADIUS_MS: f64 = 25_000.0;

fn parens() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\([^)]*\)").expect("parens regex"))
}

fn not_text() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\p{L}\p{N}' ]+").expect("not-text regex"))
}

fn spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("spaces regex"))
}

/// `normalizeText` of the benchmark script: the key that tells whether two lyric lines are the same.
fn normalize_text(text: &str) -> String {
    let composed = fold(text);
    let no_parens = parens().replace_all(&composed, " ");
    let spaced = not_text().replace_all(&no_parens, " ");
    spaces().replace_all(&spaced, " ").trim().to_string()
}

/// How many lines share each line's normalised text.
fn occurrences(lines: &[LyricLine]) -> Vec<usize> {
    let keys: Vec<String> = lines.iter().map(|l| normalize_text(&l.text)).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for key in &keys {
        *count.entry(key).or_insert(0) += 1;
    }
    keys.iter().map(|key| count[key.as_str()]).collect()
}

pub(super) fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    Some(if n % 2 == 1 { sorted[(n - 1) / 2] } else { (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0 })
}

fn offset_of(anchor: &Anchor) -> f64 {
    anchor.audio_ms as f64 - anchor.lyric_ms as f64
}

/// One anchor per line: the best score wins, order of first appearance is kept. An anchor of a line
/// the lyrics do not have is ignored.
fn best_per_line(anchors: &[Anchor], line_count: usize) -> Vec<&Anchor> {
    let mut points: Vec<&Anchor> = Vec::new();
    let mut slot_of_line: HashMap<usize, usize> = HashMap::new();
    for anchor in anchors.iter().filter(|a| a.line < line_count) {
        match slot_of_line.get(&anchor.line) {
            Some(&slot) => {
                if anchor.score > points[slot].score {
                    points[slot] = anchor;
                }
            }
            None => {
                slot_of_line.insert(anchor.line, points.len());
                points.push(anchor);
            }
        }
    }
    points
}

/// `points` has at most one anchor per line; `occurrences[i]` is how many lines share line `i`'s text.
fn gate_of(points: &[&Anchor], occurrences: &[usize]) -> Gate {
    let offsets: Vec<f64> = points.iter().map(|a| offset_of(a)).collect();
    let Some(offset) = median(&offsets) else {
        return Gate { trusted: false, offset_ms: None, inliers: 0, reason: "no-anchors" };
    };
    let inliers: Vec<&Anchor> =
        points.iter().copied().filter(|a| (offset_of(a) - offset).abs() <= EARLY_INLIER_WINDOW_MS).collect();
    let inlier_offsets: Vec<f64> = inliers.iter().map(|a| offset_of(a)).collect();
    let refined = median(&inlier_offsets).unwrap_or(offset);
    let offset_ms = Some(js_round(refined) as i64);
    let verdict = |trusted: bool, reason: &'static str| Gate { trusted, offset_ms, inliers: inliers.len(), reason };
    if inliers.len() < EARLY_MIN_INLIERS {
        return verdict(false, "too-few-inliers");
    }
    if (inliers.len() as f64 / points.len() as f64) < EARLY_MIN_INLIER_RATIO {
        return verdict(false, "low-inlier-ratio");
    }
    if inliers.iter().filter(|a| occurrences[a.line] == 1).count() < MIN_UNIQUE_LINES {
        return verdict(false, "repeated-lines-only");
    }
    verdict(true, "trusted")
}

/// Offset-only gate for the first chunks, when there are too few anchors for a global fit: at
/// least 3 anchors within 500 ms of the median offset, 60% of all anchors, from at least 2 lines
/// that occur once in the lyrics. Any offset that passes is applied, however small. Anchors of
/// lines `lines` does not have are ignored.
pub fn early_offset_gate(anchors: &[Anchor], lines: &[LyricLine]) -> Gate {
    gate_of(&best_per_line(anchors, lines.len()), &occurrences(lines))
}

/// Two anchors with audio between them that was not all transcribed yet: whatever offset changes
/// between them changes at a line nobody heard. Of the offsets of the two, each line in between
/// takes the one nearer to where it was `shown`, unless a pause already tells where the change is.
fn stay_as_shown(
    offsets: &mut [i64],
    shown: &[Option<u64>],
    lines: &[LyricLine],
    points: &[&Anchor],
    sections: &[Section],
    voice: &Voice,
) {
    // One that disagrees with its line's own offset tells nothing.
    let mut points: Vec<&Anchor> = points.iter().copied().filter(|a| agrees(a, offsets[a.line])).collect();
    points.sort_unstable_by_key(|a| a.line);
    for pair in points.windows(2) {
        let (last, next) = (pair[0], pair[1]);
        let told = |s: &Section| s.explained && last.line < s.lines.start && s.lines.start <= next.line;
        if voice.heard(last.audio_ms as i64, next.audio_ms as i64) || sections.iter().any(told) {
            continue;
        }
        let (old, new) = (offsets[last.line], offsets[next.line]);
        for i in last.line + 1..next.line {
            let (Some(stamp), Some(Some(at))) = (lines[i].timestamp_ms, shown.get(i)) else { continue };
            let (before, after) = (stamp as i64 + old, stamp as i64 + new);
            // Not with the old one if it would start after the next anchor.
            let stays = before.abs_diff(*at as i64) < after.abs_diff(*at as i64) && before < next.lyric_ms as i64 + new;
            offsets[i] = if stays { old } else { new };
        }
    }
}

/// Until the whole track was transcribed, lines leave where they are `shown` only for a place that explains
/// something heard that the shown one does not: a verse the lyrics repeat explains two places as well, and
/// the one on the screen stays. Each run of lines that would move together is a choice of its own, so a
/// scene still moves the lines after it, and only them. After [`stay_as_shown`], which tells where the
/// changes between them are: nothing takes a line that stays from its place.
fn keep_unless_better(offsets: &mut [i64], shown: &[Option<u64>], lines: &[LyricLine], points: &[&Anchor], voice: &Voice) {
    if voice.whole() {
        return;
    }
    // The lines with a time, and where each is shown.
    let timed: Vec<(usize, i64)> = shown.iter().enumerate().filter_map(|(i, t)| Some((i, (*t)? as i64))).collect();
    let old = |&(i, at): &(usize, i64)| at - lines[i].timestamp_ms.unwrap_or_default() as i64;
    let moves = |line: &(usize, i64), offsets: &[i64]| (offsets[line.0] - old(line)).abs() >= AGREE_MS;
    if !timed.iter().any(|line| moves(line, offsets)) {
        return;
    }
    let words = word_numbers(lines);
    // Whether the line shown where the anchor was heard has as many of its words as were heard.
    let explained = |a: &Anchor| {
        let heard = js_round(a.score * words[a.line].len() as f64) as usize;
        let mut there = timed.iter().filter(|(_, at)| (at - a.audio_ms as i64).abs() < AGREE_MS);
        there.any(|&(i, _)| in_common(&words[a.line], &words[i]) >= heard)
    };
    let together = |a: &(usize, i64), b: &(usize, i64)| {
        moves(a, offsets) == moves(b, offsets) && (offsets[a.0] - offsets[b.0]).abs() < AGREE_MS
    };
    let runs: Vec<&[(usize, i64)]> = timed.chunk_by(together).filter(|run| moves(&run[0], offsets)).collect();
    for run in runs {
        let own = points.iter().copied().filter(|a| (run[0].0..=run[run.len() - 1].0).contains(&a.line));
        let (tied, better): (Vec<&Anchor>, Vec<&Anchor>) = own.filter(|a| agrees(a, offsets[a.line])).partition(|a| explained(a));
        // Lines shown one on top of the other are at no place of their own.
        let piled = timed.windows(2).any(|two| run.contains(&two[1]) && two[0].1 == two[1].1 && old(&two[0]) > old(&two[1]));
        // Lines nothing was heard of have no tie to keep: they go with the ones around them.
        if !tied.is_empty() && better.is_empty() && !piled {
            for line in run {
                offsets[line.0] = old(line);
            }
        }
    }
}

/// The time of each line in the audio. The lyrics are split in sections of one offset each
/// ([`split`]: a clip with inserted scenes or cuts has more than one), and nothing crosses from one
/// section to another. Inside a section every line takes the gate offset of the section's anchors
/// within 25 s of it, which follows the slow drift of an LRC and leaves a song of one section as it
/// was before there were sections; a line whose surroundings are not trusted takes the offset of the
/// section's nearest trusted line by index, or the section's own offset when none is. `None` when no
/// surroundings trust and neither does the whole song. Lines without a timestamp stay `None`; the
/// times never decrease. Anchors of lines `lines` does not have are ignored.
///
/// `shown` is the last answer for these lines, if there was one. Until the whole track was transcribed, it
/// stays unless another place explains something heard that it does not ([`keep_unless_better`]), and where
/// the audio that would tell where a section begins is still to come; then it changes nothing.
pub fn line_times(lines: &[LyricLine], anchors: &[Anchor], audio: &HeardAudio, shown: Option<&[Option<u64>]>) -> Option<Vec<Option<u64>>> {
    let occurrences = occurrences(lines);
    let points = best_per_line(anchors, lines.len());
    let voice = Voice::new(audio);
    let sections = split(lines, &points, &occurrences, &voice);
    let global = gate_of(&points, &occurrences);
    let mut any_trusted = global.trusted;
    let mut offsets: Vec<i64> = vec![0; lines.len()];
    for section in &sections {
        let own: Vec<&Anchor> = points.iter().copied().filter(|a| section.lines.contains(&a.line)).collect();
        let local: Vec<(usize, i64)> = section
            .lines
            .clone()
            .filter_map(|i| {
                let stamp = lines[i].timestamp_ms? as f64;
                let near: Vec<&Anchor> =
                    own.iter().copied().filter(|a| (a.lyric_ms as f64 - stamp).abs() <= LOCAL_RADIUS_MS).collect();
                let gate = gate_of(&near, &occurrences);
                gate.offset_ms.filter(|_| gate.trusted).map(|offset| (i, offset))
            })
            .collect();
        any_trusted |= !local.is_empty();
        let fallback = if sections.len() == 1 { global.offset_ms.unwrap_or(section.offset_ms) } else { section.offset_ms };
        for i in section.lines.clone() {
            offsets[i] = local.iter().min_by_key(|(k, _)| k.abs_diff(i)).map_or(fallback, |&(_, offset)| offset);
        }
    }
    if !any_trusted {
        return None;
    }
    // One that lacks the time of a line is of other lyrics.
    let same = |shown: &&[Option<u64>]| shown.iter().map(Option::is_some).eq(lines.iter().map(|l| l.timestamp_ms.is_some()));
    if let Some(shown) = shown.filter(same) {
        stay_as_shown(&mut offsets, shown, lines, &points, &sections, &voice);
        keep_unless_better(&mut offsets, shown, lines, &points, &voice);
    }
    let mut previous: i64 = 0;
    let times = lines
        .iter()
        .zip(offsets)
        .map(|(line, offset)| {
            previous = previous.max(line.timestamp_ms? as i64 + offset);
            Some(previous as u64)
        })
        .collect();
    Some(times)
}
