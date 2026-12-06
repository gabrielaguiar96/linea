// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 2179-2529)
#![allow(clippy::needless_range_loop)]
#[allow(unused_imports)]
use super::*;

/// One detected section in the multi-section fit. Keyed on LRCLIB `x` (the original
/// lyric timeline), it carries the per-section intercept `b` for `whisper ≈ a0*x + b`,
/// where `a0` is the SHARED global slope. This lives ONLY during baking; it is never
/// serialized and is unrelated to the video-time-keyed, cached `CalibrationSection`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Section {
    pub(crate) x_start: f64,
    pub(crate) x_end: f64,
    pub(crate) b: f64,
}

/// Robust per-section intercept: median of the detrended residual `y - a0*x` over the
/// section's anchors, sharing the global slope `a0`. The median resists a wrong-segment
/// outlier that slipped into a section. Returns 0.0 for an empty section (caller never
/// passes one).
pub(crate) fn fit_section_intercept(section_pts: &[(f64, f64)], a0: f64) -> f64 {
    let mut residuals: Vec<f64> = section_pts.iter().map(|(x, y)| y - a0 * x).collect();
    median_f64(&mut residuals).unwrap_or(0.0)
}

/// Tempo slope robust to an intercept STEP: the median of ADJACENT-pair slopes over the
/// x-sorted anchors. A pause shifts the intercept, so exactly ONE adjacent pair (the one
/// straddling the step) has an inflated slope; every other adjacent pair reflects the true
/// tempo, and the median discards the lone anomaly. This is why we do NOT reuse the global
/// fit's least-squares slope `fit.a` here: that LS slope is contaminated UPWARD by a step
/// (a balanced 7/5 step yields fit.a≈1.3), which would tilt the detrended residuals and
/// hide the very plateaus we need to detect. Returns `None` with too few distinct-x points.
pub(crate) fn step_robust_slope(pts: &[(f64, f64)]) -> Option<f64> {
    let mut sorted: Vec<(f64, f64)> = pts.to_vec();
    sorted.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut adj: Vec<f64> = Vec::new();
    for w in sorted.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        if (x1 - x0).abs() > f64::EPSILON {
            adj.push((y1 - y0) / (x1 - x0));
        }
    }
    median_f64(&mut adj)
}

/// Median absolute deviation of the detrended residual from the section intercept —
/// the section's typical internal scatter, used to size the cleanliness bar.
pub(crate) fn section_residual_mad(section_pts: &[(f64, f64)], a0: f64, b: f64) -> f64 {
    let mut devs: Vec<f64> = section_pts
        .iter()
        .map(|(x, y)| (y - (a0 * x + b)).abs())
        .collect();
    median_f64(&mut devs).unwrap_or(0.0)
}

/// Fraction of a section's anchors that do NOT lie within `FIT_OUTLIER_ABS_MS` of the
/// section intercept. A CLEAN intercept plateau has 0.0; a MIXED region (the wrong-side
/// remnant of an imbalanced split, e.g. 2 pre-pause anchors stranded in the post-pause
/// section) has a high fraction. The median-MAD alone misses this (3 clean of 5 keep the
/// median at 0), so this purity gate is what actually refuses a dirty split.
pub(crate) fn section_outlier_fraction(section_pts: &[(f64, f64)], a0: f64, b: f64) -> f64 {
    if section_pts.is_empty() {
        return 0.0;
    }
    let off = section_pts
        .iter()
        .filter(|(x, y)| (y - (a0 * x + b)).abs() > FIT_OUTLIER_ABS_MS)
        .count();
    off as f64 / section_pts.len() as f64
}

/// Detect intercept-STEP sections in the anchor cloud, sharing the global slope `a0`.
///
/// A pause shifts the intercept, not the tempo, so we detrend each anchor to
/// `r_i = y_i - a0*x_i` and look for a clean STEP in `r` along the LRCLIB-`x` axis —
/// NOT a time gap. We recursively split the anchor range at the `x` boundary that
/// maximizes `|median(r after) - median(r before)|`, accepting a split ONLY when every
/// gate clears independently:
///   * the step `Δb >= SECTION_MIN_STEP_MS` (above `FIT_OUTLIER_ABS_MS`, so scatter never
///     splits);
///   * EACH side has `>= SECTION_MIN_ANCHORS` anchors;
///   * each side's within-section residual MAD is small (a clean plateau, not noise).
///     Recursion is capped at `MAX_SECTIONS`. Returns the `x`-ordered sections, or EMPTY
///     when no split clears the gates (=> the caller falls through to the single global fit).
///     Never returns exactly one section.
pub(crate) fn detect_sections(pts: &[(f64, f64)], a0: f64) -> Vec<Section> {
    // Sort by LRCLIB x; ties keep input order (stable).
    let mut sorted: Vec<(f64, f64)> = pts.to_vec();
    sorted.sort_by(|p, q| p.0.total_cmp(&q.0));

    let mut sections = split_recursive(&sorted, a0);
    if sections.len() < 2 {
        return Vec::new();
    }
    // x-ordered, each section keeps its ANCHORED x-bounds (first..last anchor x). The gap
    // BETWEEN consecutive sections' bounds is the pause region; the caller interpolates the
    // intercept across it. Intro before the first / outro after the last extend the nearest
    // section's intercept.
    sections.sort_by(|s, t| s.x_start.total_cmp(&t.x_start));
    sections
}

/// Recursively split a SORTED (by x) point slice at the best intercept step. Returns the
/// accepted leaf sections (>= 1). A leaf that cannot be split cleanly becomes one section.
pub(crate) fn split_recursive(sorted: &[(f64, f64)], a0: f64) -> Vec<Section> {
    let leaf = |pts: &[(f64, f64)]| -> Section {
        let b = fit_section_intercept(pts, a0);
        Section {
            x_start: pts.first().map(|p| p.0).unwrap_or(0.0),
            x_end: pts.last().map(|p| p.0).unwrap_or(0.0),
            b,
        }
    };

    // True if this point slice is a CLEAN single intercept plateau: small typical scatter
    // AND few anchors off the intercept. This is the leaf-acceptance criterion.
    let is_clean_plateau = |pts: &[(f64, f64)]| -> bool {
        let b = fit_section_intercept(pts, a0);
        section_residual_mad(pts, a0, b) <= SECTION_MAX_TRUST_RESIDUAL_MS
            && section_outlier_fraction(pts, a0, b) <= SECTION_MAX_OUTLIER_FRACTION
    };

    // Cannot host two independently-corroborated sides => leaf.
    if sorted.len() < SECTION_MIN_ANCHORS * 2 {
        return vec![leaf(sorted)];
    }

    // Find the split index k that, among boundaries whose intercept STEP clears the bar and
    // both sides have >= SECTION_MIN_ANCHORS, MINIMIZES the total within-segment L1 deviation
    // `sum|r_i - b_left| + sum|r_i - b_right|` (an L1 changepoint objective). Minimizing
    // scatter — rather than maximizing the median step, which ties across many k — lands the
    // boundary exactly between two clean plateaus (the true pause), not one anchor early/late
    // (which would strand a wrong-section anchor). Split BETWEEN distinct x only (a pause is a
    // real boundary in lyric time, not mid-tie). A side may still contain further steps,
    // refined by the recursion below; every resulting leaf is then validated as a clean
    // plateau, so a dirty/imbalanced split is rejected wholesale.
    let within_deviation = |pts: &[(f64, f64)], b: f64| -> f64 {
        pts.iter()
            .map(|(x, y)| (y - (a0 * x + b)).abs())
            .sum::<f64>()
    };
    let n = sorted.len();
    let mut best_k: Option<usize> = None;
    let mut best_cost = f64::INFINITY;
    for k in SECTION_MIN_ANCHORS..=(n - SECTION_MIN_ANCHORS) {
        if (sorted[k].0 - sorted[k - 1].0).abs() < f64::EPSILON {
            continue;
        }
        let (left_pts, right_pts) = sorted.split_at(k);
        let bl = fit_section_intercept(left_pts, a0);
        let br = fit_section_intercept(right_pts, a0);
        if (br - bl).abs() < SECTION_MIN_STEP_MS {
            continue;
        }
        let cost = within_deviation(left_pts, bl) + within_deviation(right_pts, br);
        if cost < best_cost {
            best_cost = cost;
            best_k = Some(k);
        }
    }

    let Some(k) = best_k else {
        return vec![leaf(sorted)];
    };

    let (left_pts, right_pts) = sorted.split_at(k);

    // Accept this split provisionally; recurse into each side for further pause-steps.
    let mut out = split_recursive(left_pts, a0);
    out.extend(split_recursive(right_pts, a0));

    // VALIDATE: every resulting section must be a clean plateau, each must carry enough
    // anchors, and the section count must stay within the cap. If ANY check fails, distrust
    // the whole split and collapse to a single section (=> detect_sections returns empty and
    // the caller falls back to the global fit). This is what makes a dirty/imbalanced split
    // reject cleanly instead of baking a stranded wrong-section offset.
    let all_clean = out.iter().all(|s| {
        let pts: Vec<(f64, f64)> = sorted
            .iter()
            .copied()
            .filter(|(x, _)| *x >= s.x_start && *x <= s.x_end)
            .collect();
        pts.len() >= SECTION_MIN_ANCHORS && is_clean_plateau(&pts)
    });
    if !all_clean || out.len() > MAX_SECTIONS {
        return vec![leaf(sorted)];
    }
    out
}

/// Aggregate inlier residual of the SINGLE global fit over the anchors: median absolute
/// `|y - (a*x + b)|` across inlier points (those within `FIT_OUTLIER_ABS_MS`), plus the
/// inlier count. Used by the non-regression guard to compare against the multi-section fit.
pub(crate) fn global_inlier_residual(pts: &[(f64, f64)], a: f64, b: f64) -> (f64, usize) {
    let mut resids: Vec<f64> = pts
        .iter()
        .map(|(x, y)| (y - (a * x + b)).abs())
        .filter(|r| *r <= FIT_OUTLIER_ABS_MS)
        .collect();
    let count = resids.len();
    (median_f64(&mut resids).unwrap_or(0.0), count)
}

/// Aggregate inlier residual of the MULTI-section fit: for each anchor, score it against
/// ITS section's intercept (shared slope `a0`), keep those within `FIT_OUTLIER_ABS_MS`,
/// and take the median absolute residual + count.
pub(crate) fn multi_section_inlier_residual(
    pts: &[(f64, f64)],
    sections: &[Section],
    a0: f64,
) -> (f64, usize) {
    let b_for = |x: f64| -> f64 {
        sections
            .iter()
            .find(|s| x >= s.x_start && x <= s.x_end)
            .or_else(|| sections.last())
            .map(|s| s.b)
            .unwrap_or(0.0)
    };
    let mut resids: Vec<f64> = pts
        .iter()
        .map(|(x, y)| (y - (a0 * x + b_for(*x))).abs())
        .filter(|r| *r <= FIT_OUTLIER_ABS_MS)
        .collect();
    let count = resids.len();
    (median_f64(&mut resids).unwrap_or(0.0), count)
}

/// Multi-SECTION transform: when a CONFIDENT intercept STEP exists, bake each line with
/// ITS section's offset (`a0*t + b_k`), interpolate the intercept across the un-anchored
/// pause gap between sections, extend the nearest section's intercept to the intro/outro,
/// and clamp to monotonic. Returns `None` (=> caller falls through) unless:
///   * `detect_sections` yields `>= 2` sections;
///   * EVERY section independently passes the per-section trust gate (>= SECTION_MIN_ANCHORS
///     anchors, section residual <= SECTION_MAX_TRUST_RESIDUAL_MS, shared in-range slope);
///   * the NON-REGRESSION guard holds: the multi-section fit is materially better than the
///     single global fit — `>= SECTION_MIN_RESID_IMPROVEMENT` lower aggregate inlier
///     residual, OR it rescues anchors the single fit rejected. This makes "never worse
///     than global" a hard invariant.
pub(crate) fn multi_section_timestamps(
    original_timestamps: &[Option<u64>],
    matched_positions: &[(usize, u64)],
    anchors: &[SyncCalibrationAnchor],
    fit: &GlobalFit,
) -> Option<Vec<u64>> {
    // Deduped (lrclib_x, whisper_y) points — same basis the global fit used.
    let pts = dedup_anchor_points(anchors);
    if pts.len() < SECTION_MIN_ANCHORS * 2 {
        return None;
    }

    // Step-robust tempo slope (NOT fit.a, which a step contaminates upward). A pause
    // shifts intercept, not tempo, so this stays ~1 and lets the detrend expose the step.
    let a0 = match step_robust_slope(&pts) {
        Some(a) if (FIT_SLOPE_MIN..=FIT_SLOPE_MAX).contains(&a) => a,
        _ => return None,
    };

    let sections = detect_sections(&pts, a0);
    if sections.len() < 2 {
        return None;
    }

    // Per-section TRUST: every section must independently clear the gate. `x_end` is the
    // last anchor's x (inclusive bound), so use a closed range here.
    for s in &sections {
        let in_section: Vec<(f64, f64)> = pts
            .iter()
            .copied()
            .filter(|(x, _)| *x >= s.x_start && *x <= s.x_end)
            .collect();
        if in_section.len() < SECTION_MIN_ANCHORS {
            return None;
        }
        let mad = section_residual_mad(&in_section, a0, s.b);
        if mad > SECTION_MAX_TRUST_RESIDUAL_MS {
            return None;
        }
        if section_outlier_fraction(&in_section, a0, s.b) > SECTION_MAX_OUTLIER_FRACTION {
            return None;
        }
    }

    // NON-REGRESSION GUARD: multi-section must be materially better than the single fit.
    let (global_resid, global_inliers) = global_inlier_residual(&pts, fit.a, fit.b);
    let (multi_resid, multi_inliers) = multi_section_inlier_residual(&pts, &sections, a0);
    let rescues_anchors = multi_inliers > global_inliers;
    let resid_improved = global_resid > 0.0
        && (global_resid - multi_resid) / global_resid >= SECTION_MIN_RESID_IMPROVEMENT;
    if !(rescues_anchors || resid_improved) {
        return None;
    }

    // Per-line intercept, sections x-ordered with ANCHORED bounds:
    //   * x inside section k's [x_start, x_end] -> b_k;
    //   * x in the pause GAP between section k's end and k+1's start -> linearly interpolate
    //     b_k -> b_{k+1} across the gap (a singer drifts gradually, not in a jump);
    //   * x before the first section -> b_0 (intro); after the last -> b_last (outro).
    // A final monotonicity clamp guards the invariant.
    let intercept_for_x = |x: f64| -> f64 {
        if x <= sections[0].x_start {
            return sections[0].b;
        }
        let last = sections.last().unwrap();
        if x >= last.x_end {
            return last.b;
        }
        for s in &sections {
            if x >= s.x_start && x <= s.x_end {
                return s.b;
            }
        }
        // In a gap between section k and k+1: interpolate.
        for pair in sections.windows(2) {
            let (prev, next) = (&pair[0], &pair[1]);
            if x > prev.x_end && x < next.x_start {
                let span = next.x_start - prev.x_end;
                let t = if span > f64::EPSILON {
                    (x - prev.x_end) / span
                } else {
                    0.0
                };
                return prev.b + t * (next.b - prev.b);
            }
        }
        // Unreachable, but stay total.
        last.b
    };

    let mut result = vec![0u64; original_timestamps.len()];
    for (i, orig) in original_timestamps.iter().enumerate() {
        result[i] = match orig {
            Some(t) => {
                let b = intercept_for_x(*t as f64);
                (a0 * (*t as f64) + b).round().max(0.0) as u64
            }
            None => {
                if i > 0 {
                    result[i - 1]
                } else {
                    0
                }
            }
        };
    }
    for i in 1..result.len() {
        if result[i] < result[i - 1] {
            result[i] = result[i - 1];
        }
    }
    // `matched_positions` is part of the contract but not needed here: the per-line
    // intercept is determined purely by each line's own LRCLIB x and its section.
    let _ = matched_positions;
    Some(result)
}
