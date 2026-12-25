// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs
//! Monotonic word alignment of lyric tokens to heard tokens. A lyric line becomes an anchor when
//! enough of its words were heard together, starting at its first or second word. Ties (repeated
//! choruses) resolve toward the smallest offset from the LRC time.

use super::tokenize;
use super::{js_round, Anchor, LyricLine, Word};

const MIN_LINE_FRACTION: f64 = 0.4;
const MIN_LINE_WORDS: usize = 2;
/// Two matched words of a line farther apart than the lyrics' own pace, by more than this, were not
/// sung together: one of them is another word, matched because it is the same.
const SLACK_MS: f64 = 1_500.0;
/// The time to the next line tells that pace, in ms a word, between these: a solo after a line does not
/// slow its words, nor does a second voice right after it hurry them.
const PACE_MS: (f64, f64) = (400.0, 2_000.0);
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

/// How many words of a line of `count` must be heard for it to be an anchor.
fn needed(count: usize) -> usize {
    MIN_LINE_WORDS.max((MIN_LINE_FRACTION * count as f64).ceil() as usize)
}

/// Whether the line of words `other`, sung, may be heard as the line of words `line`: it has as many of
/// them, in the same order, as an anchor needs.
pub(super) fn may_be(line: &[usize], other: &[usize]) -> bool {
    in_common(line, other) >= needed(line.len())
}

/// How many words two lines have in common, in the same order.
pub(super) fn in_common(line: &[usize], other: &[usize]) -> usize {
    // The longest common subsequence, one row of it at a time.
    let mut common = vec![0; other.len() + 1];
    for word in line {
        let mut diagonal = 0;
        for (k, same) in other.iter().map(|w| w == word).enumerate() {
            let above = common[k + 1];
            common[k + 1] = if same { diagonal + 1 } else { above.max(common[k]) };
            diagonal = above;
        }
    }
    common[other.len()]
}

/// The matched words of a line: their position in it, when they were heard.
type Run = [(usize, f64)];

/// The runs of `matched` words sung together, at up to `pace_ms` a word: the longest, all those of its
/// length.
fn together(matched: &Run, pace_ms: f64) -> Vec<&Run> {
    let near = |a: &(usize, f64), b: &(usize, f64)| b.1 - a.1 <= SLACK_MS + (b.0 - a.0) as f64 * pace_ms;
    let longest = matched.chunk_by(near).map(<[_]>::len).max().unwrap_or(0);
    matched.chunk_by(near).filter(|run| run.len() == longest).collect()
}

/// When a line whose words were heard as `run` starts: the first of them, taken back by the median step
/// between two of them for each word before it.
fn start_of(run: &Run) -> f64 {
    let mut steps: Vec<f64> =
        run.windows(2).filter(|w| w[1].0 > w[0].0).map(|w| (w[1].1 - w[0].1) / (w[1].0 as f64 - w[0].0 as f64)).collect();
    steps.sort_by(|a, b| a.total_cmp(b));
    let (first_pos, first_time) = run[0];
    first_time - first_pos as f64 * steps.get(steps.len() / 2).copied().unwrap_or(0.0)
}

/// Of `runs` as long as each other, the one that tells where their line, stamped `stamp`, starts: only the
/// first can, the others begin past its second word. It does when it puts the line where one of the lines
/// `around` it is, by the offsets of the nearest ones before and after it that leave no doubt, and no other
/// run puts it somewhere else one of them is. The LRC's own time tells nothing: a scene of a clip may have
/// moved them all.
fn untied<'a>(runs: &[&'a Run], stamp: f64, around: [Option<f64>; 2]) -> Option<&'a Run> {
    let fits = |run: &Run| around.iter().flatten().any(|offset| (start_of(run) - stamp - offset).abs() <= SLACK_MS);
    let (first, others) = runs.split_first()?;
    let elsewhere = |run: &Run| (start_of(run) - start_of(first)).abs() > SLACK_MS;
    (fits(first) && !others.iter().any(|run| elsewhere(run) && fits(run))).then_some(first)
}

/// The words of the lyrics times the words heard that are compared, at most: a byte each. Twenty minutes (the longest track
/// that is synced) of seven words a second, with no pause, are 70 million; what is over this is no song's lyrics.
const MAX_CELLS: usize = 100_000_000;

/// Where the best matching goes from a word of the lyrics and one heard.
#[derive(Clone, Copy)]
enum Way {
    Match,
    SkipLyric,
    SkipHeard,
}

/// `stamps[i]` is the time of line `i`; lines without one take no part in the matching. `timed`: they
/// are the lyrics' own, so they tell the pace of each line, and only the words sung [`together`] count.
fn match_lines(texts: &[&str], stamps: &[Option<f64>], words: &[Word], tie_penalty_per_ms: f64, timed: bool) -> Vec<RawAnchor> {
    let mut token_counts = vec![0usize; texts.len()];
    let mut paces = vec![f64::INFINITY; texts.len()];
    let mut lyric_tokens: Vec<LyricToken> = Vec::new();
    for (line, text) in texts.iter().enumerate() {
        let tokens = tokenize(text);
        token_counts[line] = tokens.len();
        let Some(stamp) = stamps[line] else { continue };
        let next_start = stamps.get(line + 1).copied().flatten().unwrap_or(stamp + 4000.0);
        let per_token = f64::max(150.0, (next_start - stamp) / f64::max(1.0, tokens.len() as f64));
        if let (true, Some(next)) = (timed, stamps[line + 1..].iter().flatten().find(|next| **next > stamp)) {
            paces[line] = ((next - stamp) / f64::max(1.0, tokens.len() as f64)).clamp(PACE_MS.0, PACE_MS.1);
        } else if timed {
            paces[line] = PACE_MS.1;
        }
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

    let (n, m) = (lyric_tokens.len(), heard.len());
    let gain = |i: usize, j: usize| -> f64 {
        if close_enough_units(&lyric_tokens[i].units, &heard[j].units) {
            1.0 - tie_penalty_per_ms * (heard[j].time_ms - lyric_tokens[i].time_ms).abs()
        } else {
            f64::NEG_INFINITY
        }
    };
    if n.saturating_mul(m) > MAX_CELLS {
        tracing::warn!(at_ms = crate::timeline::at_ms(), lyric = n, heard = m, "too many words to compare");
        return Vec::new();
    }
    // The best score from each place on, a row of lyric words at a time, and which way it goes from there, by the
    // reference's rule order: match, then skip lyric, then skip heard.
    let mut below = vec![0.0f64; m + 1];
    let mut row = vec![0.0f64; m + 1];
    let mut ways = vec![Way::SkipHeard; n * m];
    for i in (0..n).rev() {
        row[m] = 0.0;
        for j in (0..m).rev() {
            let take = gain(i, j) + below[j + 1];
            let best = below[j].max(row[j + 1]).max(take);
            row[j] = best;
            ways[i * m + j] = if take > f64::NEG_INFINITY && best == take {
                Way::Match
            } else if best == below[j] {
                Way::SkipLyric
            } else {
                Way::SkipHeard
            };
        }
        std::mem::swap(&mut below, &mut row);
    }

    let mut matched_by_line: Vec<(usize, Vec<(usize, f64)>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        match ways[i * m + j] {
            Way::Match => {
                let token = &lyric_tokens[i];
                if matched_by_line.last().map(|(line, _)| *line) != Some(token.line) {
                    matched_by_line.push((token.line, Vec::new()));
                }
                matched_by_line.last_mut().expect("just pushed").1.push((token.pos, heard[j].time_ms));
                i += 1;
                j += 1;
            }
            Way::SkipLyric => i += 1,
            Way::SkipHeard => j += 1,
        }
    }

    let stamp_of = |line: usize| stamps[line].expect("only stamped lines are matched");
    let runs: Vec<(usize, Vec<&Run>)> = matched_by_line.iter().map(|(line, matched)| (*line, together(matched, paces[*line]))).collect();
    let is_anchor = |line: usize, run: &Run| run.len() >= needed(token_counts[line]) && run[0].0 <= 1;
    // The offsets of the lines whose words were heard at one place only.
    let sure: Vec<Option<f64>> = runs
        .iter()
        .map(|(line, runs)| match runs[..] {
            [run] if is_anchor(*line, run) => Some(start_of(run) - stamp_of(*line)),
            _ => None,
        })
        .collect();
    let mut anchors = Vec::new();
    for (k, (line, runs)) in runs.iter().enumerate() {
        let line = *line;
        let run = match runs[..] {
            [run] => Some(run),
            _ => untied(runs, stamp_of(line), [sure[..k].iter().rev().flatten().next().copied(), sure[k..].iter().flatten().next().copied()]),
        };
        let Some(run) = run.filter(|run| is_anchor(line, run)) else { continue };
        anchors.push(RawAnchor {
            line,
            audio_ms: js_round(start_of(run)),
            lyric_ms: stamp_of(line),
            score: run.len() as f64 / token_counts[line] as f64,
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
    match_lines(&texts, &stamps, words, TIE_PENALTY_PER_MS, true)
        .into_iter()
        .map(|a| Anchor {
            line: a.line,
            audio_ms: a.audio_ms.max(0.0) as u64,
            lyric_ms: a.lyric_ms as u64,
            score: a.score,
        })
        .collect()
}

/// The lines `words` say, by their text alone, and when.
pub(crate) fn lines_said(lines: &[LyricLine], words: &[Word]) -> Vec<(usize, u64)> {
    match_texts(lines, words).into_iter().map(|anchor| (anchor.line, anchor.audio_ms.max(0.0) as u64)).collect()
}

fn match_texts(lines: &[LyricLine], words: &[Word]) -> Vec<RawAnchor> {
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let stamps: Vec<Option<f64>> = (0..lines.len()).map(|i| Some(i as f64)).collect();
    match_lines(&texts, &stamps, words, 0.0, false)
}

/// Unsynced lyrics have no times to break ties with: a tie penalty of 0 turns the same monotonic
/// matching into a forced alignment of the whole lyric against the whole transcript. Lines without
/// an anchor are interpolated between their anchored neighbours and stay `None` outside them.
pub fn align_unsynced(lines: &[LyricLine], words: &[Word]) -> Vec<Option<u64>> {
    let mut times: Vec<Option<f64>> = vec![None; lines.len()];
    for anchor in match_texts(lines, words) {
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
