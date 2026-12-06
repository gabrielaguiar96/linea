// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 1788-2015)
#![allow(clippy::needless_range_loop)]
#[allow(unused_imports)]
use super::*;


// ---- Robust global calibration fit (default path; replaces per-line ASR baking) ----
//
// Empirical basis (real driven-Chrome dogfood, 2026-06-20): for a CLEAN track the
// (lrclib_ts -> whisper_ts) anchors fit y = a*x + b with a~0.9985, b~-144ms, median
// inlier residual ~212ms over 12/17 inliers — LRCLIB's relative timing is already
// correct for the video; it needs only a tiny global offset. The ~30% OUTLIER anchors
// (a lyric line matched to the WRONG Whisper segment, ~60s off) are exactly what the old
// per-line baking pinned, producing the perceived drift. A GARBAGE track gave median
// residual ~27s and slope ~0.27 — rejected here, falling back to LRCLIB original timing.
pub(crate) const FIT_MIN_ANCHORS: usize = 4; // distinct-x deduped points needed to fit a real line
pub(crate) const FIT_MIN_INLIERS: usize = 5; // clean had 12; safe floor with margin
pub(crate) const FIT_MIN_INLIER_RATIO: f64 = 0.5; // clean 12/17=0.71 passes; scatter falls under
pub(crate) const FIT_MAX_TRUST_RESIDUAL_MS: f64 = 1500.0; // clean 212 passes ~7x; garbage 27000 fails
pub(crate) const FIT_OUTLIER_ABS_MS: f64 = 2000.0; // inlier within this even when MAD~0 (tight cluster)
pub(crate) const FIT_MAD_K: f64 = 3.0;
pub(crate) const FIT_SLOPE_MIN: f64 = 0.8; // clean a=0.9985 passes; garbage a=0.27 fails immediately
pub(crate) const FIT_SLOPE_MAX: f64 = 1.25;

// ---- Piecewise (anchor-interpolated) FALLBACK within the TRUSTED branch ----
//
// The global affine fit (whisper ≈ a*lrclib + b) stays the PRIMARY path: a clean track
// whose relative timing already matches LRCLIB needs only a tiny global offset, and the
// single transform preserves LRCLIB's spacing while rejecting wrong-segment outliers.
// But some tracks (e.g. "Bring Your Love", EHrt-gFgvXo) have LOCAL timing divergence: a
// global fit can be TRUSTED yet leave whole sections off because their relative spacing
// drifts from LRCLIB's. The signature is a trusted fit with a MEDIOCRE inlier ratio (many
// anchors land off the global line) but GOOD anchor coverage (enough true anchors spread
// across the song to interpolate locally). In that regime we prefer the section-aware
// interpolate_line_timestamps: well-anchored regions take their LOCAL (inlier) Whisper
// timing and gaps warp LRCLIB spacing BETWEEN true anchors — strictly better than forcing
// one affine slope/offset over a divergent section. A HIGH inlier ratio keeps the global
// transform (the fit already explains the data well, so piecewise would only add noise).
// This only ADDS a fallback inside the trusted branch; it does NOT touch the trust gate.
pub(crate) const FIT_PIECEWISE_MAX_RATIO: f64 = 0.8; // ratio < this (but fit still trusted) is "mediocre"
pub(crate) const FIT_PIECEWISE_MIN_INLIER_ANCHORS: usize = 8; // enough true anchors to interpolate locally

// ---- Multi-SECTION fit (confident intercept STEP within the trusted branch) ----
//
// A mid-song PAUSE shifts the timing of every line after it by a CONSTANT amount: the
// affine slope a stays ~1 (tempo is unchanged) but the intercept b jumps. The single
// global fit snaps b to the larger anchor cluster and REJECTS the smaller post-pause
// cluster as outliers (Madonna EHrt-gFgvXo: a=0.995, b=+34799, 17/25 inliers — the 8
// rejected outliers ARE the post-pause section at b+P). interpolate_line_timestamps
// (BUG B) then re-filters those same anchors out, so the post-pause section stays
// mis-synced. detect_sections finds the intercept STEP (not a time gap), fits one
// intercept per section sharing the global slope, and bakes the right offset per region.
//
// Hard invariants (so this can NEVER regress the global path):
//   * a discontinuity is a residual STEP, never a time gap — a pure instrumental gap
//     with the SAME offset stays ONE section (the NmGGDYyJ8tU flaw is excluded);
//   * each side of a split needs >= SECTION_MIN_ANCHORS independent anchors (the old
//     MIN_ANCHORS_PER_CLUSTER=2 baked 96s offsets off a single coincidental anchor);
//   * the step must clear SECTION_MIN_STEP_MS, set ABOVE FIT_OUTLIER_ABS_MS so normal
//     scatter never splits;
//   * EVERY section independently passes the per-section equivalent of global_fit_trusted;
//   * a NON-REGRESSION guard requires the multi-section fit to be materially better than
//     the single global fit (>= SECTION_MIN_RESID_IMPROVEMENT lower aggregate inlier
//     residual, OR it rescues anchors the single fit rejected) — else it returns None.
pub(crate) const SECTION_MIN_STEP_MS: f64 = 3000.0; // > FIT_OUTLIER_ABS_MS so scatter never splits
pub(crate) const SECTION_MIN_ANCHORS: usize = 5; // each side needs real corroboration, not 2 coincidences
pub(crate) const MAX_SECTIONS: usize = 4; // cap recursion; >4 pause-steps in one song is implausible
pub(crate) const SECTION_MIN_RESID_IMPROVEMENT: f64 = 0.20; // multi-section must be >=20% better, or rescue
pub(crate) const SECTION_MAX_TRUST_RESIDUAL_MS: f64 = 1500.0; // per-section residual gate (mirrors global)
pub(crate) const SECTION_MAX_OUTLIER_FRACTION: f64 = 0.20; // a clean plateau: <=20% of anchors off-intercept

#[derive(Debug, Clone, Copy)]
pub struct GlobalFit {
    pub a: f64,
    pub b: f64,
    pub median_abs_residual_ms: f64,
    pub inlier_count: usize,
    pub total: usize,
    pub inlier_ratio: f64,
}

pub(crate) fn median_f64(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// Dedup anchors to one (lrclib_x, whisper_y) point per lyric_id, keeping the
/// highest-score anchor (TRUE argmax — not the old buggy `score > 0.9` last-wins rule).
pub(crate) fn dedup_anchor_points(
    anchors: &[SyncCalibrationAnchor],
) -> Vec<(f64, f64)> {
    use std::collections::HashMap;
    let mut best: HashMap<&str, &SyncCalibrationAnchor> =
        HashMap::new();
    for a in anchors {
        match best.get(a.lyric_id.as_str()) {
            Some(prev) if prev.score >= a.score => {}
            _ => {
                best.insert(a.lyric_id.as_str(), a);
            }
        }
    }
    best.values()
        .map(|a| (a.lyric_position_ms as f64, a.video_position_ms as f64))
        .collect()
}

/// Robustly fit `whisper ≈ a*lrclib + b`: Theil-Sen slope (median of pairwise slopes)
/// + median intercept resist the high-leverage wrong-segment outliers, then classify
///   inliers (MAD with an absolute floor) and refit least-squares on the inliers for
///   precision. The residual / inlier-count / slope become the real trust signal.
///   Returns `None` when there are too few distinct-x points to fit a meaningful line.
pub(crate) fn fit_global_transform(
    anchors: &[SyncCalibrationAnchor],
) -> Option<GlobalFit> {
    let pts = dedup_anchor_points(anchors);
    let distinct_x: std::collections::BTreeSet<u64> = pts.iter().map(|(x, _)| *x as u64).collect();
    if distinct_x.len() < FIT_MIN_ANCHORS {
        return None;
    }

    // Theil-Sen slope: median of pairwise slopes over distinct-x pairs.
    let mut slopes: Vec<f64> = Vec::new();
    for i in 0..pts.len() {
        for j in (i + 1)..pts.len() {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[j];
            if (x1 - x0).abs() > f64::EPSILON {
                slopes.push((y1 - y0) / (x1 - x0));
            }
        }
    }
    let a0 = median_f64(&mut slopes)?;
    let mut intercepts: Vec<f64> = pts.iter().map(|(x, y)| y - a0 * x).collect();
    let b0 = median_f64(&mut intercepts)?;

    // Classify inliers via MAD around the robust line (abs floor avoids over-rejecting
    // a tight cluster where MAD~0).
    let residuals: Vec<f64> = pts.iter().map(|(x, y)| (y - (a0 * x + b0)).abs()).collect();
    let mut residuals_for_med = residuals.clone();
    let mad = median_f64(&mut residuals_for_med).unwrap_or(0.0);
    let cutoff = (FIT_MAD_K * 1.4826 * mad).max(FIT_OUTLIER_ABS_MS);
    let inliers: Vec<(f64, f64)> = pts
        .iter()
        .copied()
        .zip(residuals.iter())
        .filter(|(_, &r)| r <= cutoff)
        .map(|(p, _)| p)
        .collect();
    if inliers.len() < 2 {
        return None;
    }

    // Refit least-squares on the inliers for precision.
    let n = inliers.len() as f64;
    let sx: f64 = inliers.iter().map(|(x, _)| x).sum();
    let sy: f64 = inliers.iter().map(|(_, y)| y).sum();
    let sxx: f64 = inliers.iter().map(|(x, _)| x * x).sum();
    let sxy: f64 = inliers.iter().map(|(x, y)| x * y).sum();
    let denom = n * sxx - sx * sx;
    let (a, b) = if denom.abs() < f64::EPSILON {
        (a0, b0)
    } else {
        let a = (n * sxy - sx * sy) / denom;
        (a, (sy - a * sx) / n)
    };
    let mut inlier_residuals: Vec<f64> = inliers
        .iter()
        .map(|(x, y)| (y - (a * x + b)).abs())
        .collect();
    let median_abs_residual_ms = median_f64(&mut inlier_residuals).unwrap_or(0.0);

    Some(GlobalFit {
        a,
        b,
        median_abs_residual_ms,
        inlier_count: inliers.len(),
        total: pts.len(),
        inlier_ratio: inliers.len() as f64 / pts.len() as f64,
    })
}

/// Decide whether a fit is trustworthy enough to bake. Returns `(trusted, reason)`
/// where `reason` names the failing sub-gate for diagnostics.
pub(crate) fn global_fit_trusted(fit: &GlobalFit) -> (bool, &'static str) {
    if fit.inlier_count < FIT_MIN_INLIERS {
        return (false, "too-few-inliers");
    }
    if fit.inlier_ratio < FIT_MIN_INLIER_RATIO {
        return (false, "low-inlier-ratio");
    }
    if !(FIT_SLOPE_MIN..=FIT_SLOPE_MAX).contains(&fit.a) {
        return (false, "implausible-slope");
    }
    if fit.median_abs_residual_ms > FIT_MAX_TRUST_RESIDUAL_MS {
        return (false, "high-residual");
    }
    (true, "trusted")
}

/// Apply a trusted global transform to every LRCLIB line's ORIGINAL timestamp,
/// preserving LRCLIB's correct relative spacing. Lines without an original timestamp
/// carry from the previous line; a final monotonicity clamp guards the invariant.
pub(crate) fn apply_global_transform(original_timestamps: &[Option<u64>], fit: &GlobalFit) -> Vec<u64> {
    let mut result = vec![0u64; original_timestamps.len()];
    for (i, orig) in original_timestamps.iter().enumerate() {
        result[i] = match orig {
            Some(t) => (fit.a * (*t as f64) + fit.b).round().max(0.0) as u64,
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
    result
}

