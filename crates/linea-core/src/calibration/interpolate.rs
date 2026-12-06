// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 2016-2177)
#![allow(clippy::needless_range_loop)]
#[allow(unused_imports)]
use super::*;

/// Interpolate timestamps for all lines from matched anchor positions: matched lines
/// take their Whisper ts; gaps warp LRCLIB spacing between anchors; intro/outro use the
/// LRCLIB ts + nearest-anchor offset; a final pass enforces monotonicity.
///
/// CONTRACT: `matched_positions` must contain ONLY true (inlier) anchors — pinning a
/// wrong-segment outlier here would reintroduce the per-line baking the global fit was
/// built to reject. On the production ASR path it is the section-aware FALLBACK called by
/// `calibrated_timestamps` for the trusted-but-mediocre-inlier regime; the callers
/// (`calibrated_timestamps`, tests) own the inlier filtering.
#[allow(clippy::needless_range_loop)]
pub(crate) fn interpolate_line_timestamps(
    matched_positions: &[(usize, u64)],
    total_lines: usize,
    original_timestamps: &[Option<u64>],
) -> Vec<u64> {
    debug_assert!(!matched_positions.is_empty());
    debug_assert!(matched_positions.windows(2).all(|w| w[0].0 <= w[1].0));

    let mut result = vec![0u64; total_lines];

    // Fill matched lines directly.
    for &(idx, ts) in matched_positions {
        result[idx] = ts;
    }

    // Single anchor: all lines get that timestamp.
    if matched_positions.len() == 1 {
        let ts = matched_positions[0].1;
        result.fill(ts);
        return result;
    }

    // For intro lines (before first matched line): use original LRCLIB
    // timestamp + offset, where offset = first_whisper_ts - first_lrclib_ts.
    // This preserves the relative spacing from LRCLIB for intros instead of
    // extrapolating backwards with slope (which collapses to 0 for long intros).
    let (first_idx, first_ts) = matched_positions[0];
    let first_lrclib_ts = original_timestamps.get(first_idx).copied().flatten();
    if let Some(lrclib_ts) = first_lrclib_ts {
        let offset = first_ts as i64 - lrclib_ts as i64;
        for i in 0..first_idx {
            if let Some(orig_ts) = original_timestamps.get(i).copied().flatten() {
                let adjusted = orig_ts as i64 + offset;
                result[i] = adjusted.max(0) as u64;
            }
            // If no original timestamp, leave as 0 (will be fixed by monotonicity pass).
        }
    } else {
        // Fallback: no LRCLIB timestamp at first anchor, use slope extrapolation.
        let (second_idx, second_ts) = matched_positions[1];
        let span = (second_idx - first_idx) as f64;
        let slope = (second_ts as f64 - first_ts as f64) / span;
        for i in 0..first_idx {
            let offset = (first_idx - i) as f64;
            let extrapolated = first_ts as f64 - offset * slope;
            result[i] = (extrapolated.round() as i64).max(0) as u64;
        }
    }

    // Interpolate between consecutive matched pairs. Prefer warping the LRCLIB
    // original timeline onto the two accurate Whisper endpoints, which preserves
    // the real, non-uniform line spacing (lines sung quickly vs held long, plus
    // instrumental gaps) instead of assuming even spacing — even spacing lands
    // held/late lines too early (the perceived drift). This matches the intro/
    // outro handling, which already trusts LRCLIB's relative spacing. Fall back
    // to index-linear per line only when LRCLIB timestamps for the gap are
    // unavailable or non-monotonic.
    for window in matched_positions.windows(2) {
        let (idx_before, ts_before) = window[0];
        let (idx_after, ts_after) = window[1];
        let index_span = (idx_after - idx_before) as f64;
        // LRCLIB span across this gap, used to warp when both endpoints are known.
        let lrclib_gap = match (
            original_timestamps.get(idx_before).copied().flatten(),
            original_timestamps.get(idx_after).copied().flatten(),
        ) {
            (Some(b), Some(a)) if a > b => Some((b, (a - b) as f64)),
            _ => None,
        };
        for i in (idx_before + 1)..idx_after {
            let ratio = match (lrclib_gap, original_timestamps.get(i).copied().flatten()) {
                // Warp: position the line where LRCLIB places it within the gap.
                (Some((b, lrclib_span)), Some(orig))
                    if orig >= b && (orig - b) as f64 <= lrclib_span =>
                {
                    (orig - b) as f64 / lrclib_span
                }
                // Fallback: even (index-linear) spacing.
                _ => (i - idx_before) as f64 / index_span,
            };
            let interpolated = ts_before as f64 + ratio * (ts_after as f64 - ts_before as f64);
            result[i] = interpolated.round() as u64;
        }
    }

    // For outro lines (after last matched line): use original LRCLIB
    // timestamp + offset, where offset = last_whisper_ts - last_lrclib_ts.
    // Preserves relative spacing from LRCLIB for outros.
    let (last_idx, last_ts) = matched_positions[matched_positions.len() - 1];
    let last_lrclib_ts = original_timestamps.get(last_idx).copied().flatten();
    if let Some(lrclib_ts) = last_lrclib_ts {
        let offset = last_ts as i64 - lrclib_ts as i64;
        for i in (last_idx + 1)..total_lines {
            if let Some(orig_ts) = original_timestamps.get(i).copied().flatten() {
                let adjusted = orig_ts as i64 + offset;
                result[i] = adjusted.max(0) as u64;
            }
        }
    } else {
        // Fallback: no LRCLIB timestamp at last anchor, use slope extrapolation.
        let (prev_idx, prev_ts) = matched_positions[matched_positions.len() - 2];
        let span = (last_idx - prev_idx) as f64;
        let slope = (last_ts as f64 - prev_ts as f64) / span;
        for i in (last_idx + 1)..total_lines {
            let offset = (i - last_idx) as f64;
            let extrapolated = last_ts as f64 + offset * slope;
            result[i] = extrapolated.round() as u64;
        }
    }

    // Enforce monotonicity: each timestamp must be >= previous.
    // Whisper anchors may not be monotonically ordered, and
    // interpolation between non-monotonic anchors can produce
    // decreasing sequences. Clamping ensures the quality gate
    // sees a valid timeline.
    for i in 1..total_lines {
        if result[i] < result[i - 1] {
            result[i] = result[i - 1];
        }
    }

    result
}

/// Keep only the matched anchors that the trusted fit treats as INLIERS, i.e. whose Whisper
/// timestamp lands on the fitted line within the same absolute cutoff the fit's classifier
/// uses (`FIT_OUTLIER_ABS_MS`). Anchors whose line has no LRCLIB original timestamp are
/// dropped (they have no `x` to interpolate from). This is what makes piecewise interpolation
/// SAFE: the wrong-segment outliers the global fit rejected are never pinned per-line.
///
/// (Conservative by construction: the fit's classifier uses `max(MAD-based, abs)` against the
/// Theil-Sen line, so this fixed-`abs` test against the refit line can only ever drop a
/// borderline point the fit kept — it can never admit one the fit rejected.)
pub(crate) fn inlier_matched_positions(
    matched_positions: &[(usize, u64)],
    original_timestamps: &[Option<u64>],
    fit: &GlobalFit,
) -> Vec<(usize, u64)> {
    matched_positions
        .iter()
        .copied()
        .filter(
            |&(idx, whisper_ts)| match original_timestamps.get(idx).copied().flatten() {
                Some(orig) => {
                    let predicted = fit.a * (orig as f64) + fit.b;
                    (whisper_ts as f64 - predicted).abs() <= FIT_OUTLIER_ABS_MS
                }
                None => false,
            },
        )
        .collect()
}
