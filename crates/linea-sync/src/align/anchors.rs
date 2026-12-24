// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs
//! Monotonic word alignment of lyric tokens to heard tokens. A lyric line becomes an anchor when
//! enough of its words were heard, starting at its first or second word. Ties (repeated
//! choruses) resolve toward the smallest offset from the LRC time.

use super::tokenize::tokenize;
use super::{js_round, Anchor, LyricLine, Word};

const MIN_LINE_FRACTION: f64 = 0.4;
const MIN_LINE_WORDS: usize = 2;
/// Far below one match: it only breaks ties.
const TIE_PENALTY_PER_MS: f64 = 0.001 / 60_000.0;

/// Equal, or edit distance <= 1 with both words at least 4 letters long (JS string lengths, in
/// UTF-16 units, which is what the tokens are pre-encoded to).
pub(crate) fn close_enough_units(a: &[u16], b: &[u16]) -> bool {
    if a == b {
        return true;
    }
    if a.len() < 4 || b.len() < 4 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        match a.len().cmp(&b.len()) {
            std::cmp::Ordering::Greater => i += 1,
            std::cmp::Ordering::Less => j += 1,
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    edits + (a.len() - i) + (b.len() - j) <= 1
}

/// The first two units of a word and its last two. Two words that are close enough share one of
/// them: the one edit, in words of four letters or more, is in one half or in the other.
fn halves(units: &[u16]) -> (u32, u32) {
    let pair = |a: Option<&u16>, b: Option<&u16>| u32::from(a.copied().unwrap_or(0)) << 16 | u32::from(b.copied().unwrap_or(0));
    (pair(units.first(), units.get(1)), pair(units.last(), units.iter().rev().nth(1)))
}

struct RawAnchor {
    line: usize,
    audio_ms: f64,
    lyric_ms: f64,
    score: f64,
}

struct LyricToken {
    units: Vec<u16>,
    line: usize,
    pos: usize,
    time_ms: f64,
}

struct Heard {
    units: Vec<u16>,
    time_ms: f64,
}

/// `stamps[i]` is the time of line `i`; lines without one take no part in the matching.
fn match_lines(texts: &[&str], stamps: &[Option<f64>], words: &[Word], tie_penalty_per_ms: f64) -> Vec<RawAnchor> {
    let mut token_counts = vec![0usize; texts.len()];
    let mut lyric_tokens: Vec<LyricToken> = Vec::new();
    for (line, text) in texts.iter().enumerate() {
        let tokens = tokenize(text);
        token_counts[line] = tokens.len();
        let Some(stamp) = stamps[line] else { continue };
        let next_start = stamps.get(line + 1).copied().flatten().unwrap_or(stamp + 4000.0);
        let per_token = f64::max(150.0, (next_start - stamp) / f64::max(1.0, tokens.len() as f64));
        for (pos, token) in tokens.iter().enumerate() {
            lyric_tokens.push(LyricToken {
                units: token.encode_utf16().collect(),
                line,
                pos,
                time_ms: stamp + pos as f64 * per_token,
            });
        }
    }
    let mut heard: Vec<Heard> = Vec::new();
    for word in words {
        let tokens = tokenize(&word.text);
        let (start, end) = (word.start_ms as f64, word.end_ms as f64);
        for (k, token) in tokens.iter().enumerate() {
            heard.push(Heard {
                units: token.encode_utf16().collect(),
                time_ms: start + ((end - start) * k as f64) / tokens.len() as f64,
            });
        }
    }

    // Almost every pair is told apart by these alone.
    let lyric_halves: Vec<(u32, u32)> = lyric_tokens.iter().map(|t| halves(&t.units)).collect();
    let heard_halves: Vec<(u32, u32)> = heard.iter().map(|h| halves(&h.units)).collect();

    let (n, m) = (lyric_tokens.len(), heard.len());
    let width = m + 1;
    let gain = |i: usize, j: usize| -> f64 {
        let (lyric, word) = (lyric_halves[i], heard_halves[j]);
        if (lyric.0 == word.0 || lyric.1 == word.1) && close_enough_units(&lyric_tokens[i].units, &heard[j].units) {
            1.0 - tie_penalty_per_ms * (heard[j].time_ms - lyric_tokens[i].time_ms).abs()
        } else {
            f64::NEG_INFINITY
        }
    };
    let mut best = vec![0.0f64; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let skip_lyric = best[(i + 1) * width + j];
            let skip_heard = best[i * width + j + 1];
            let take = gain(i, j) + best[(i + 1) * width + j + 1];
            best[i * width + j] = skip_lyric.max(skip_heard).max(take);
        }
    }

    // Backtrack with the same rule order as the reference: match, then skip lyric, then skip heard.
    let mut matched_by_line: Vec<(usize, Vec<(usize, f64)>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let g = gain(i, j);
        if g > f64::NEG_INFINITY && best[i * width + j] == g + best[(i + 1) * width + j + 1] {
            let token = &lyric_tokens[i];
            if matched_by_line.last().map(|(line, _)| *line) != Some(token.line) {
                matched_by_line.push((token.line, Vec::new()));
            }
            matched_by_line.last_mut().expect("just pushed").1.push((token.pos, heard[j].time_ms));
            i += 1;
            j += 1;
        } else if best[i * width + j] == best[(i + 1) * width + j] {
            i += 1;
        } else {
            j += 1;
        }
    }

    let mut anchors = Vec::new();
    for (line, matched) in matched_by_line {
        let total = token_counts[line];
        let needed = MIN_LINE_WORDS.max((MIN_LINE_FRACTION * total as f64).ceil() as usize);
        if matched.len() < needed {
            continue;
        }
        let (first_pos, first_time) = matched[0];
        if first_pos > 1 {
            continue;
        }
        let mut gaps = Vec::new();
        for k in 1..matched.len() {
            let dp = matched[k].0 as f64 - matched[k - 1].0 as f64;
            if dp > 0.0 {
                gaps.push((matched[k].1 - matched[k - 1].1) / dp);
            }
        }
        gaps.sort_by(|a, b| a.total_cmp(b));
        let per_word = if gaps.is_empty() { 0.0 } else { gaps[gaps.len() / 2] };
        anchors.push(RawAnchor {
            line,
            audio_ms: js_round(first_time - first_pos as f64 * per_word),
            lyric_ms: stamps[line].expect("only stamped lines are matched"),
            score: matched.len() as f64 / total as f64,
        });
    }
    anchors.sort_by(|a, b| a.lyric_ms.total_cmp(&b.lyric_ms));
    anchors
}

/// Anchors for the lines that have a timestamp, ordered by lyric time. An audio time before the
/// start of the track is clamped to 0.
pub fn word_anchors(lines: &[LyricLine], words: &[Word]) -> Vec<Anchor> {
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let stamps: Vec<Option<f64>> = lines.iter().map(|l| l.timestamp_ms.map(|t| t as f64)).collect();
    match_lines(&texts, &stamps, words, TIE_PENALTY_PER_MS)
        .into_iter()
        .map(|a| Anchor {
            line: a.line,
            audio_ms: a.audio_ms.max(0.0) as u64,
            lyric_ms: a.lyric_ms as u64,
            score: a.score,
        })
        .collect()
}

/// Unsynced lyrics have no times to break ties with: a tie penalty of 0 turns the same monotonic
/// matching into a forced alignment of the whole lyric against the whole transcript. Lines without
/// an anchor are interpolated between their anchored neighbours and stay `None` outside them.
pub fn align_unsynced(lines: &[LyricLine], words: &[Word]) -> Vec<Option<u64>> {
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let stamps: Vec<Option<f64>> = (0..lines.len()).map(|i| Some(i as f64)).collect();
    let mut times: Vec<Option<f64>> = vec![None; lines.len()];
    for anchor in match_lines(&texts, &stamps, words, 0.0) {
        times[anchor.line] = Some(anchor.audio_ms);
    }
    let matched: Vec<usize> = times.iter().enumerate().filter_map(|(i, t)| t.map(|_| i)).collect();
    for pair in matched.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let (t_left, t_right) = (times[left].expect("matched"), times[right].expect("matched"));
        for (idx, slot) in times.iter_mut().enumerate().take(right).skip(left + 1) {
            let fraction = (idx - left) as f64 / (right - left) as f64;
            *slot = Some(js_round(t_left + fraction * (t_right - t_left)));
        }
    }
    times.into_iter().map(|t| t.map(|v| v.max(0.0) as u64)).collect()
}
