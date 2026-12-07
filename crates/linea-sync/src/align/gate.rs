// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/calibration.mjs
// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/parity.mjs (how `line_times` carries offsets)
//! Offset gate over word anchors, and per-section offsets for each lyric line.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::{js_round, Anchor, Gate, LyricLine};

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
    let lowered: String = text.nfkd().collect::<String>().to_lowercase();
    let stripped: String = lowered
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect();
    let composed: String = stripped.nfc().collect();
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
}

fn median(values: &[f64]) -> Option<f64> {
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

fn gate_with_keys(anchors: &[Anchor], keys: &LineKeys) -> Gate {
    // One anchor per line: the best score wins, order of first appearance is kept.
    let mut points: Vec<&Anchor> = Vec::new();
    let mut slot_of_line: HashMap<usize, usize> = HashMap::new();
    for anchor in anchors {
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
/// that occur once in the lyrics. Any offset that passes is applied, however small.
pub fn early_offset_gate(anchors: &[Anchor], lines: &[LyricLine]) -> Gate {
    gate_with_keys(anchors, &LineKeys::new(lines))
}

/// The time of each line in the audio. The sections rule: every line takes the gate offset of the
/// anchors within 25 s of it; a line whose section is not trusted takes the offset of the nearest
/// trusted line by index. The gate over the whole song is only the fallback, for when no section
/// trusts (a clip with inserted scenes never passes it as a whole). `None` when neither trusts.
/// Lines without a timestamp stay `None`; the times never decrease.
pub fn line_times(lines: &[LyricLine], anchors: &[Anchor]) -> Option<Vec<Option<u64>>> {
    let keys = LineKeys::new(lines);
    let global = gate_with_keys(anchors, &keys);
    let local: Vec<Option<i64>> = lines
        .iter()
        .map(|line| {
            let stamp = line.timestamp_ms? as f64;
            let near: Vec<Anchor> =
                anchors.iter().filter(|a| (a.lyric_ms as f64 - stamp).abs() <= LOCAL_RADIUS_MS).cloned().collect();
            let gate = gate_with_keys(&near, &keys);
            if gate.trusted { gate.offset_ms } else { None }
        })
        .collect();
    let fallback = if global.trusted { global.offset_ms } else { None };
    if local.iter().all(Option::is_none) && fallback.is_none() {
        return None;
    }
    let mut previous: i64 = 0;
    let times = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let stamp = line.timestamp_ms? as i64;
            let mut nearest: Option<usize> = None;
            for (k, offset) in local.iter().enumerate() {
                if offset.is_some() && nearest.is_none_or(|best| k.abs_diff(i) < best.abs_diff(i)) {
                    nearest = Some(k);
                }
            }
            let offset = match nearest {
                Some(k) => local[k]?,
                None => fallback?,
            };
            let time = (stamp + offset).max(previous);
            previous = time;
            Some(time as u64)
        })
        .collect();
    Some(times)
}
