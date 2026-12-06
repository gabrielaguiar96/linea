// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (calibrated_timestamps, linhas 2531-2565; `calibrate` reproduz a decisão de align_lyrics_to_whisper, 2579-2662)
//! Robust calibration of provider timing against audio anchors: global affine fit with a
//! trust gate, section-aware steps and piecewise interpolation. Pure: no emit, no cache.

mod fit;
mod gate;
mod interpolate;
mod sections;
#[cfg(test)]
mod tests;

pub use fit::GlobalFit;
#[allow(unused_imports)]
pub(crate) use fit::*;
#[allow(unused_imports)]
pub(crate) use gate::*;
#[allow(unused_imports)]
pub(crate) use interpolate::*;
#[allow(unused_imports)]
pub(crate) use sections::*;

pub(crate) use crate::types::{LyricDocument, LyricTimingQuality, SyncCalibrationAnchor};

/// Result of [`calibrate`]: the document to show, and whether the audio fit was trusted.
#[derive(Debug, Clone)]
pub struct CalibrationOutcome {
    pub document: LyricDocument,
    pub trusted: bool,
    pub reason: String,
    pub fit: Option<GlobalFit>,
}

/// Calibrate provider timing against audio anchors. A trusted fit rewrites every line's
/// timestamp and marks the document `Calibrated`; an untrusted one returns the input as is.
pub fn calibrate(
    doc: &LyricDocument,
    anchors: &[SyncCalibrationAnchor],
    duration_ms: Option<u64>,
) -> CalibrationOutcome {
    use std::collections::HashMap;
    // lyric_id -> audio position; with several anchors per line keep a very confident one.
    let mut audio_ts: HashMap<&str, u64> = HashMap::new();
    for anchor in anchors {
        if !audio_ts.contains_key(anchor.lyric_id.as_str()) || anchor.score > 0.9 {
            audio_ts.insert(&anchor.lyric_id, anchor.video_position_ms);
        }
    }
    let mut matched_positions: Vec<(usize, u64)> = doc
        .lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| audio_ts.get(line.id.as_str()).map(|&ts| (i, ts)))
        .collect();
    matched_positions.sort_by_key(|(idx, _)| *idx);
    let untrusted = |reason: &str, fit: Option<GlobalFit>| CalibrationOutcome {
        document: doc.clone(),
        trusted: false,
        reason: reason.to_string(),
        fit,
    };
    if matched_positions.is_empty() {
        return untrusted("no-matched-lines", None);
    }
    let original_timestamps: Vec<Option<u64>> = doc.lines.iter().map(|l| l.timestamp_ms).collect();
    let Some(fit) = fit_global_transform(anchors) else {
        return untrusted("no-fit", None);
    };
    let (trusted, reason) = global_fit_trusted(&fit);
    if !trusted {
        return untrusted(reason, Some(fit));
    }
    let transformed = calibrated_timestamps(&original_timestamps, &matched_positions, anchors, &fit);
    let mut document = doc.clone();
    for (line, ts) in document.lines.iter_mut().zip(transformed) {
        line.timestamp_ms = Some(ts);
    }
    document.synced = true;
    document.calibration_offset_ms = 0;
    document.timing_quality = LyricTimingQuality::Calibrated;
    // Structural gate: diagnostic only (the fit's trust gate decides), as in the old pipeline.
    let aligned: Vec<u64> = document.lines.iter().filter_map(|l| l.timestamp_ms).collect();
    let span = original_timestamps.iter().flatten().max().unwrap_or(&0)
        .saturating_sub(*original_timestamps.iter().flatten().min().unwrap_or(&0));
    let (dup_groups, span_ratio, _) =
        quality_gate_from_timestamps(&aligned, duration_ms.filter(|&d| d > 0).unwrap_or(span));
    tracing::debug!(dup_groups, span_ratio, "calibration applied");
    CalibrationOutcome { document, trusted: true, reason: reason.to_string(), fit: Some(fit) }
}

/// Choose the calibrated per-line timestamps within the TRUSTED-fit branch.
///
/// A 3-tier cascade:
///   1. MULTI-SECTION (`multi_section_timestamps`): a CONFIDENT mid-song intercept STEP
///      (a pause that shifted everything after it) — bakes the right offset per section,
///      guarded so it can never be worse than the global fit. Returns `None` to skip.
///   2. PIECEWISE (BUG B, `interpolate_line_timestamps`): a trusted fit with a MEDIOCRE
///      inlier ratio AND good inlier-anchor coverage — CONTINUOUS local drift, no step.
///   3. GLOBAL (`apply_global_transform`): the PRIMARY path — preserves LRCLIB's relative
///      spacing and is correct when one affine slope/offset explains the anchors.
pub(crate) fn calibrated_timestamps(
    original_timestamps: &[Option<u64>],
    matched_positions: &[(usize, u64)],
    anchors: &[SyncCalibrationAnchor],
    fit: &GlobalFit,
) -> Vec<u64> {
    // (1) Confident intercept step: section-aware bake.
    if let Some(ts) = multi_section_timestamps(original_timestamps, matched_positions, anchors, fit)
    {
        return ts;
    }
    // (2) Continuous drift (no step): piecewise interpolation over inlier anchors.
    if fit.inlier_ratio < FIT_PIECEWISE_MAX_RATIO {
        let inliers = inlier_matched_positions(matched_positions, original_timestamps, fit);
        if inliers.len() >= FIT_PIECEWISE_MIN_INLIER_ANCHORS {
            return interpolate_line_timestamps(
                &inliers,
                original_timestamps.len(),
                original_timestamps,
            );
        }
    }
    // (3) Global affine transform (primary).
    apply_global_transform(original_timestamps, fit)
}
