// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/calibration.mjs
// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/parity.mjs (how `line_times` carries offsets)
//! Offset gate over word anchors, and per-section offsets for each lyric line.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use super::sections::{split, Voice};
use super::tokenize::fold;
use super::{js_round, Anchor, Gate, LyricLine, Word};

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

/// Normalised text per line, and how many lines share each text.
struct LineKeys {
    keys: Vec<String>,
    occurrences: HashMap<String, usize>,
}

impl LineKeys {
    fn new(lines: &[LyricLine]) -> Self {
        let keys: Vec<String> = lines.iter().map(|l| normalize_text(&l.text)).collect();
        let mut occurrences = HashMap::new();
        for key in &keys {
            *occurrences.entry(key.clone()).or_insert(0) += 1;
        }
        Self { keys, occurrences }
    }

    fn occurrences_by_line(&self) -> Vec<usize> {
        self.keys.iter().map(|key| self.occurrences[key]).collect()
    }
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

fn gate_with_keys(anchors: &[Anchor], keys: &LineKeys) -> Gate {
    let points = best_per_line(anchors, keys.keys.len());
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
    let unique: HashSet<&str> = inliers
        .iter()
        .map(|a| keys.keys[a.line].as_str())
        .filter(|key| keys.occurrences.get(*key) == Some(&1))
        .collect();
    if unique.len() < MIN_UNIQUE_LINES {
        return verdict(false, "repeated-lines-only");
    }
    verdict(true, "trusted")
}

/// Offset-only gate for the first chunks, when there are too few anchors for a global fit: at
/// least 3 anchors within 500 ms of the median offset, 60% of all anchors, from at least 2 lines
/// that occur once in the lyrics. Any offset that passes is applied, however small. Anchors of
/// lines `lines` does not have are ignored.
pub fn early_offset_gate(anchors: &[Anchor], lines: &[LyricLine]) -> Gate {
    gate_with_keys(anchors, &LineKeys::new(lines))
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
/// `words` are the words heard so far and `covered` the parts of the audio they come from: a silence
/// is a pause of the voice only where the audio was heard.
pub fn line_times(lines: &[LyricLine], anchors: &[Anchor], words: &[Word], covered: &[(u64, u64)]) -> Option<Vec<Option<u64>>> {
    let keys = LineKeys::new(lines);
    let sections = split(lines, &best_per_line(anchors, lines.len()), &keys.occurrences_by_line(), &Voice::new(words, covered));
    let global = gate_with_keys(anchors, &keys);
    let mut any_trusted = global.trusted;
    let mut offsets: Vec<i64> = vec![0; lines.len()];
    for section in &sections {
        let own: Vec<Anchor> = anchors.iter().filter(|a| section.lines.contains(&a.line)).cloned().collect();
        let local: Vec<(usize, i64)> = section
            .lines
            .clone()
            .filter_map(|i| {
                let stamp = lines[i].timestamp_ms? as f64;
                let near: Vec<Anchor> =
                    own.iter().filter(|a| (a.lyric_ms as f64 - stamp).abs() <= LOCAL_RADIUS_MS).cloned().collect();
                let gate = gate_with_keys(&near, &keys);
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
