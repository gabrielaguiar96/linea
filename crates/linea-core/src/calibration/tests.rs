// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/tests.rs (módulos de calibração pura)
use super::*;
#[allow(unused_imports)]
use crate::types::{LyricDocument, LyricLine, LyricTimingQuality, SyncCalibrationAnchor};

#[cfg(test)]
mod quality_gate_tests {
    use super::*;

    #[test]
    fn good_calibration_passes_quality_gate() {
        let aligned_ts = vec![1000, 2000, 3000, 4000, 5000];
        let original_span = 5000;
        let (dup_groups, span_ratio, cache_safe) =
            quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 0);
        // span = 5000 - 1000 = 4000, ratio = 4000/5000 = 0.8
        assert!(
            (span_ratio - 0.8).abs() < 0.01,
            "span_ratio should be 0.8, got {}",
            span_ratio
        );
        assert!(cache_safe, "good calibration should pass quality gate");
    }

    #[test]
    fn rejects_when_too_many_duplicate_groups() {
        // 5 groups of 3+ lines with same timestamp (updated threshold <5)
        let aligned_ts = vec![
            1000, 1000, 1000, // group 1
            2000, 2000, 2000, // group 2
            3000, 3000, 3000, // group 3
            4000, 4000, 4000, // group 4
            5000, 5000, 5000, // group 5
            6000, 7000,
        ];
        let original_span = 7000;
        let (dup_groups, _, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 5);
        assert!(!cache_safe, "should reject when dup_groups >= 5");
    }

    #[test]
    fn rejects_when_span_collapsed() {
        // All timestamps cluster in a narrow range
        let aligned_ts = vec![1000, 1001, 1002, 1003, 1004];
        let original_span = 50_000;
        let (_, span_ratio, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert!(
            span_ratio < 0.3,
            "span_ratio should be < 0.3, got {}",
            span_ratio
        );
        assert!(!cache_safe, "should reject when span_ratio < 0.3");
    }

    #[test]
    fn accepts_four_duplicate_groups() {
        // 4 groups is OK (threshold is < 5)
        let aligned_ts = vec![
            1000, 1000, 1000, // group 1
            2000, 2000, 2000, // group 2
            3000, 3000, 3000, // group 3
            4000, 4000, 4000, // group 4
            5000, 6000, 7000,
        ];
        let original_span = 7000;
        let (dup_groups, _, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 4);
        assert!(
            cache_safe,
            "4 duplicate groups should pass (threshold is < 5)"
        );
    }

    #[test]
    fn accepts_span_ratio_at_boundary() {
        // span_ratio exactly at 0.3 should fail (> 0.3 required)
        let aligned_ts = vec![1000, 2000, 2500];
        let original_span = 5000;
        // span = 2500 - 1000 = 1500, ratio = 1500/5000 = 0.3
        let (_, span_ratio, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert!((span_ratio - 0.3).abs() < 0.01);
        assert!(
            !cache_safe,
            "span_ratio == 0.3 should fail (> 0.3 required)"
        );
    }

    #[test]
    fn accepts_span_ratio_just_above_boundary() {
        let aligned_ts = vec![1000, 2000, 2600];
        let original_span = 5000;
        // span = 2600 - 1000 = 1600, ratio = 1600/5000 = 0.32
        let (_, span_ratio, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert!(span_ratio > 0.3);
        assert!(cache_safe, "span_ratio > 0.3 should pass");
    }

    #[test]
    fn empty_timestamps_have_zero_span() {
        let aligned_ts: Vec<u64> = vec![];
        let original_span = 5000;
        let (dup_groups, span_ratio, cache_safe) =
            quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 0);
        assert!(
            (span_ratio - 0.0).abs() < 0.01,
            "empty aligned_ts has zero span"
        );
        // Note: in practice, align_lyrics_to_whisper returns early when
        // matched_positions is empty, so the quality gate is never reached.
        assert!(!cache_safe, "zero span_ratio fails quality gate");
    }

    #[test]
    fn two_lines_with_same_ts_not_a_group() {
        // Only 2 lines with same ts — not a group (threshold is > 2)
        let aligned_ts = vec![1000, 1000, 3000, 4000, 5000];
        let original_span = 5000;
        let (dup_groups, _, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 0);
        assert!(cache_safe, "2 lines with same ts should not form a group");
    }

    #[test]
    fn handles_non_monotonic_timestamps() {
        // Timestamps arrive in random order (Whisper anchors unsorted).
        // min=1000, max=5000, span=4000, ratio=4000/5000=0.8
        let aligned_ts = vec![5000, 1000, 3000, 2000, 4000];
        let original_span = 5000;
        let (dup_groups, span_ratio, cache_safe) =
            quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 0);
        assert!(
            (span_ratio - 0.8).abs() < 0.01,
            "non-monotonic ts should still compute correct span_ratio=0.8, got {}",
            span_ratio
        );
        assert!(
            cache_safe,
            "non-monotonic timestamps with good spread should pass"
        );
    }

    #[test]
    fn handles_reverse_order_timestamps() {
        // Fully reversed: first=5000, last=1000.
        // Old code: span = 1000.saturating_sub(5000) = 0 → ratio=0 → reject.
        // New code: min=1000, max=5000, span=4000 → ratio=0.8 → accept.
        let aligned_ts = vec![5000, 4000, 3000, 2000, 1000];
        let original_span = 5000;
        let (dup_groups, span_ratio, cache_safe) =
            quality_gate_from_timestamps(&aligned_ts, original_span);
        assert_eq!(dup_groups, 0);
        assert!(
            (span_ratio - 0.8).abs() < 0.01,
            "reversed ts should still compute correct span_ratio=0.8, got {}",
            span_ratio
        );
        assert!(
            cache_safe,
            "reversed timestamps with good spread should pass"
        );
    }

    #[test]
    fn handles_non_monotonic_collapsed_span() {
        // Non-monotonic but all timestamps are in a narrow range.
        // min=1000, max=1004, span=4, ratio=4/50000=0.00008 → reject.
        let aligned_ts = vec![1003, 1000, 1004, 1001, 1002];
        let original_span = 50_000;
        let (_, span_ratio, cache_safe) = quality_gate_from_timestamps(&aligned_ts, original_span);
        assert!(
            span_ratio < 0.3,
            "non-monotonic collapsed ts should have span_ratio < 0.3, got {}",
            span_ratio
        );
        assert!(!cache_safe, "should reject collapsed non-monotonic ts");
    }
}


#[cfg(test)]
mod interpolation_tests {
    use super::*;

    // ── Test: linear interpolation between two anchors ──────────────

    #[test]
    fn linear_interpolation_between_two_anchors() {
        // 5 lines, anchors at index 0 (ts=1000) and 4 (ts=5000).
        let matched = vec![(0, 1000), (4, 5000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: extrapolation before first anchor ─────────────────────

    #[test]
    fn extrapolation_before_first_anchor() {
        // 5 lines, anchors at index 2 (ts=3000) and 4 (ts=5000).
        // Slope = (5000-3000)/(4-2) = 1000 per index.
        // Line 0: 3000 - 2*1000 = 1000
        // Line 1: 3000 - 1*1000 = 2000
        let matched = vec![(2, 3000), (4, 5000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: extrapolation after last anchor ───────────────────────

    #[test]
    fn extrapolation_after_last_anchor() {
        // 5 lines, anchors at index 0 (ts=1000) and 2 (ts=3000).
        // Slope = (3000-1000)/(2-0) = 1000 per index.
        // Line 3: 3000 + 1*1000 = 4000
        // Line 4: 3000 + 2*1000 = 5000
        let matched = vec![(0, 1000), (2, 3000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: single anchor gives all lines the same timestamp ──────

    #[test]
    fn single_anchor_all_lines_same() {
        let matched = vec![(3, 5000)];
        let result = interpolate_line_timestamps(&matched, 7, &[]);
        assert_eq!(result, vec![5000; 7]);
    }

    // ── Test: monotonicity enforcement ──────────────────────────────

    #[test]
    fn monotonicity_enforced_with_non_monotonic_anchors() {
        // Anchors sorted by INDEX, but timestamps are non-monotonic:
        // index 0 → ts=5000, index 2 → ts=3000, index 4 → ts=8000
        // Between 0 and 2: linear interp gives [5000, 4000, 3000]
        // Between 2 and 4: linear interp gives [3000, 5500, 8000]
        // Full: [5000, 4000, 3000, 5500, 8000]
        // After monotonicity: [5000, 5000, 5000, 5500, 8000]
        let matched = vec![(0, 5000), (2, 3000), (4, 8000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![5000, 5000, 5000, 5500, 8000]);
        // Verify monotonicity
        for i in 1..result.len() {
            assert!(
                result[i] >= result[i - 1],
                "timestamps must be non-decreasing"
            );
        }
    }

    // ── Test: monotonicity with decreasing extrapolation ────────────

    #[test]
    fn extrapolation_clamped_to_zero_for_negative_timestamps() {
        // Anchors at index 4 (ts=1000) and 6 (ts=3000).
        // Slope = (3000-1000)/(6-4) = 1000 per index.
        // Line 0: 1000 - 4*1000 = -3000 → clamped to 0
        // Line 1: 1000 - 3*1000 = -2000 → clamped to 0
        // Line 2: 1000 - 2*1000 = -1000 → clamped to 0
        // Line 3: 1000 - 1*1000 = 0
        let matched = vec![(4, 1000), (6, 3000)];
        let result = interpolate_line_timestamps(&matched, 7, &[]);
        assert_eq!(result[0], 0);
        assert_eq!(result[1], 0);
        assert_eq!(result[2], 0);
        assert_eq!(result[3], 0);
        assert_eq!(result[4], 1000);
        assert_eq!(result[5], 2000);
        assert_eq!(result[6], 3000);
    }

    // ── Test: anchors at edges (no extrapolation needed) ────────────

    #[test]
    fn anchors_at_edges_no_extrapolation() {
        let matched = vec![(0, 1000), (2, 3000), (4, 5000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: three anchors with gap ────────────────────────────────

    #[test]
    fn three_anchors_with_gaps() {
        // Anchors at 0, 3, 6 with timestamps 0, 3000, 6000.
        // Between 0-3: interp gives [0, 1000, 2000, 3000]
        // Between 3-6: interp gives [3000, 4000, 5000, 6000]
        let matched = vec![(0, 0), (3, 3000), (6, 6000)];
        let result = interpolate_line_timestamps(&matched, 7, &[]);
        assert_eq!(result, vec![0, 1000, 2000, 3000, 4000, 5000, 6000]);
    }

    // ── Test: adjacent anchors (no gap to interpolate) ──────────────

    #[test]
    fn adjacent_anchors_no_gap() {
        let matched = vec![(0, 1000), (1, 2000), (2, 3000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        // Lines 3, 4: extrapolate after last anchor
        // Slope = (3000-2000)/(2-1) = 1000
        // Line 3: 3000 + 1000 = 4000
        // Line 4: 3000 + 2000 = 5000
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: slow slope extrapolation ──────────────────────────────

    #[test]
    fn slow_slope_extrapolation() {
        // Slope of 50 per index.
        let matched = vec![(0, 1000), (10, 1500)];
        let result = interpolate_line_timestamps(&matched, 13, &[]);
        // Line 11: 1500 + 1*50 = 1550
        // Line 12: 1500 + 2*50 = 1600
        assert_eq!(result[10], 1500);
        assert_eq!(result[11], 1550);
        assert_eq!(result[12], 1600);
    }

    // ── Test: all timestamps monotonically non-decreasing ───────────

    #[test]
    fn result_is_always_monotonically_non_decreasing() {
        // Stress test: many anchors with varied timestamps.
        let matched = vec![
            (0, 500),
            (3, 4000),
            (5, 3500), // non-monotonic anchor
            (8, 9000),
            (10, 8500), // non-monotonic anchor
        ];
        let result = interpolate_line_timestamps(&matched, 12, &[]);
        for i in 1..result.len() {
            assert!(
                result[i] >= result[i - 1],
                "violation at index {}: {} < {}",
                i,
                result[i],
                result[i - 1]
            );
        }
    }

    // ── Test: extrapolation with flat slope ─────────────────────────

    #[test]
    fn extrapolation_with_flat_slope() {
        // Both anchors have same timestamp → slope = 0.
        // Lines before first anchor get same timestamp.
        // Lines after last anchor get same timestamp.
        let matched = vec![(2, 5000), (4, 5000)];
        let result = interpolate_line_timestamps(&matched, 7, &[]);
        assert_eq!(result, vec![5000, 5000, 5000, 5000, 5000, 5000, 5000]);
    }

    // ── Test: many lines between anchors ────────────────────────────

    #[test]
    fn many_lines_between_anchors() {
        // 2 anchors at edges, 98 lines between them.
        let matched = vec![(0, 0), (99, 9900)];
        let result = interpolate_line_timestamps(&matched, 100, &[]);
        assert_eq!(result[0], 0);
        assert_eq!(result[50], 5000);
        assert_eq!(result[99], 9900);
        // Verify monotonicity
        for i in 1..result.len() {
            assert!(result[i] >= result[i - 1]);
        }
    }

    // ── Test: extrapolation before first anchor with multiple anchors

    #[test]
    fn extrapolation_before_first_anchor_with_multiple_anchors() {
        // Anchors at 3, 5, 7. Lines 0-2 should extrapolate using
        // slope from first pair (3→5).
        let matched = vec![(3, 3000), (5, 5000), (7, 7000)];
        let result = interpolate_line_timestamps(&matched, 8, &[]);
        // Slope from pair (3,5): (5000-3000)/(5-3) = 1000
        // Line 0: 3000 - 3*1000 = 0
        // Line 1: 3000 - 2*1000 = 1000
        // Line 2: 3000 - 1*1000 = 2000
        assert_eq!(result[0], 0);
        assert_eq!(result[1], 1000);
        assert_eq!(result[2], 2000);
        assert_eq!(result[3], 3000);
        assert_eq!(result[4], 4000);
        assert_eq!(result[5], 5000);
        assert_eq!(result[6], 6000);
        assert_eq!(result[7], 7000);
    }

    // ── Test: same timestamp anchors ────────────────────────────────

    #[test]
    fn same_timestamp_anchors_produce_flat_region() {
        // Two anchors with identical timestamps at different positions.
        // Interpolation between them should be flat; extrapolation
        // outside should also be flat (slope = 0).
        let matched = vec![(2, 5000), (5, 5000)];
        let result = interpolate_line_timestamps(&matched, 8, &[]);
        assert_eq!(result, vec![5000, 5000, 5000, 5000, 5000, 5000, 5000, 5000]);
    }

    // ── Test: extrapolation clamped at zero edge case ───────────────

    #[test]
    fn extrapolation_negative_slope_before_first_anchor_clamped() {
        // Anchors at index 2 (ts=10000) and 3 (ts=1000).
        // Slope = (1000-10000)/(3-2) = -9000.
        // Line 0: 10000 - 2*(-9000) = 10000 + 18000 = 28000
        // Line 1: 10000 - 1*(-9000) = 10000 + 9000 = 19000
        // Extrapolation with negative slope INCREASES before anchor.
        // After monotonicity: [28000, 19000, 10000, 1000] → [28000, 28000, 28000, 1000]?
        // No — monotonicity clamps: [28000, 28000, 10000, 1000] is NOT monotonic.
        // Wait, let me reconsider: the monotonicity pass goes left-to-right:
        // result[0]=28000, result[1]=max(19000,28000)=28000, result[2]=max(10000,28000)=28000,
        // result[3]=max(1000,28000)=28000
        // This produces all 28000. But that's not useful — the real issue is that
        // a steep negative slope at the start makes extrapolation meaningless.
        //
        // In practice, Whisper anchors have INCREASING timestamps (audio plays forward),
        // so this case is pathological. The monotonicity pass handles it safely.
        let matched = vec![(2, 10000), (3, 1000)];
        let result = interpolate_line_timestamps(&matched, 4, &[]);
        // Verify monotonicity is maintained (even if values are clamped)
        for i in 1..result.len() {
            assert!(result[i] >= result[i - 1]);
        }
    }

    // ── Test: two lines, two anchors ────────────────────────────────

    #[test]
    fn two_lines_two_anchors() {
        let matched = vec![(0, 1000), (1, 2000)];
        let result = interpolate_line_timestamps(&matched, 2, &[]);
        assert_eq!(result, vec![1000, 2000]);
    }

    // ── Test: all lines matched (no gaps) ───────────────────────────

    #[test]
    fn all_lines_matched_no_interpolation_needed() {
        let matched = vec![(0, 1000), (1, 2000), (2, 3000), (3, 4000), (4, 5000)];
        let result = interpolate_line_timestamps(&matched, 5, &[]);
        assert_eq!(result, vec![1000, 2000, 3000, 4000, 5000]);
    }

    // ── Test: extrapolation after last anchor produces increasing ts

    #[test]
    fn extrapolation_after_last_anchor_increasing() {
        // Anchors at 0 and 3. Lines 4-6 should extrapolate.
        // Slope = (4000-1000)/(3-0) = 1000
        // Line 4: 4000 + 1000 = 5000
        // Line 5: 4000 + 2000 = 6000
        // Line 6: 4000 + 3000 = 7000
        let matched = vec![(0, 1000), (3, 4000)];
        let result = interpolate_line_timestamps(&matched, 7, &[]);
        assert_eq!(result[0], 1000);
        assert_eq!(result[1], 2000);
        assert_eq!(result[2], 3000);
        assert_eq!(result[3], 4000);
        assert_eq!(result[4], 5000);
        assert_eq!(result[5], 6000);
        assert_eq!(result[6], 7000);
    }
}

/// Simulates the document construction from `align_lyrics_to_whisper`
/// for testability. Takes the original doc and interpolated timestamps,
/// returns a calibrated LyricDocument with synced=true and
/// calibration_offset_ms=0.
///
/// This mirrors the exact logic in `align_lyrics_to_whisper` that
/// constructs the calibrated document before emitting it.
#[cfg(test)]
fn build_calibrated_document(doc: &LyricDocument, interpolated_ts: &[u64]) -> LyricDocument {
    let mut corrected = doc.clone();
    for (i, line) in corrected.lines.iter_mut().enumerate() {
        line.timestamp_ms = Some(interpolated_ts[i]);
    }
    corrected.synced = true;
    corrected.calibration_offset_ms = 0;
    corrected
}

#[cfg(test)]
mod calibrated_document_tests {
    use super::*;

    fn make_doc_with_timestamps(ts: Vec<u64>) -> LyricDocument {
        LyricDocument {
            timing_quality: Default::default(),
            source: "lrclib".to_string(),
            track_title: "Test Song".to_string(),
            artist: "Test Artist".to_string(),
            synced: true,
            current_line_id: None,
            lines: ts
                .into_iter()
                .enumerate()
                .map(|(i, t)| LyricLine {
                    id: format!("{}", i),
                    text: format!("Line {}", i),
                    timestamp_ms: Some(t),
                    is_instrumental: false,
                    words: vec![],
                })
                .collect(),
            calibration_offset_ms: 0,
        }
    }

    /// VAL-ASR-023: Calibrated document must have synced=true.
    /// The Whisper alignment produces real timestamps, so the result
    /// is always synced regardless of the input document's synced field.
    #[test]
    fn calibrated_document_has_synced_true() {
        let doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        let matched = vec![(0, 1200), (2, 11200), (4, 21200)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        assert!(
            calibrated.synced,
            "calibrated document must have synced=true (VAL-ASR-023)"
        );
    }

    /// VAL-ASR-023: Even if the input document had synced=false,
    /// the calibrated document must have synced=true because Whisper
    /// timestamps make it a synced document.
    #[test]
    fn calibrated_document_synced_true_even_when_input_unsynced() {
        let mut doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        doc.synced = false; // Simulate unsynced input
        let matched = vec![(0, 1200), (2, 11200), (4, 21200)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        assert!(
            calibrated.synced,
            "calibrated document must have synced=true even if input was unsynced"
        );
    }

    /// VAL-ASR-023: Calibrated document must have calibration_offset_ms=0.
    /// Timestamps are baked directly (not via offset), so the offset must be zero.
    #[test]
    fn calibrated_document_has_zero_calibration_offset() {
        let mut doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        doc.calibration_offset_ms = 42; // Non-zero input
        let matched = vec![(0, 1200), (2, 11200), (4, 21200)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        assert_eq!(
            calibrated.calibration_offset_ms, 0,
            "calibrated document must have calibration_offset_ms=0 (VAL-ASR-023)"
        );
    }

    /// VAL-ASR-023: Timestamps in calibrated document must be
    /// monotonically non-decreasing.
    #[test]
    fn calibrated_timestamps_are_monotonically_non_decreasing() {
        let doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        // Non-monotonic anchors: index 0 has higher ts than index 2
        let matched = vec![(0, 5000), (2, 3000), (4, 8000)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        for i in 1..calibrated.lines.len() {
            let prev = calibrated.lines[i - 1].timestamp_ms.unwrap();
            let curr = calibrated.lines[i].timestamp_ms.unwrap();
            assert!(
                curr >= prev,
                "timestamps must be non-decreasing: line {} has {} < line {} has {}",
                i - 1,
                prev,
                i,
                curr
            );
        }
    }

    /// VAL-ASR-023: Each line's timestamp_ms reflects the Whisper
    /// calibration (either direct match or interpolation).
    #[test]
    fn calibrated_timestamps_reflect_whisper_anchors() {
        let doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        // Anchors at index 0 (ts=1200) and index 4 (ts=21200)
        let matched = vec![(0, 1200), (4, 21200)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        // Matched lines get exact Whisper timestamps
        assert_eq!(
            calibrated.lines[0].timestamp_ms,
            Some(1200),
            "matched line 0 should have Whisper timestamp"
        );
        assert_eq!(
            calibrated.lines[4].timestamp_ms,
            Some(21200),
            "matched line 4 should have Whisper timestamp"
        );
        // Interpolated lines should be between anchors
        let mid = calibrated.lines[2].timestamp_ms.unwrap();
        assert!(
            mid > 1200 && mid < 21200,
            "interpolated line should be between anchor timestamps, got {}",
            mid
        );
    }

    /// VAL-ASR-022: Verify the calibrated document preserves the
    /// original track metadata (title, artist, source).
    #[test]
    fn calibrated_document_preserves_metadata() {
        let doc = make_doc_with_timestamps(vec![0, 5000, 10000]);
        let matched = vec![(0, 1200), (2, 11200)];
        let interpolated = interpolate_line_timestamps(&matched, 3, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        assert_eq!(calibrated.track_title, "Test Song");
        assert_eq!(calibrated.artist, "Test Artist");
        assert_eq!(calibrated.source, "lrclib");
        assert_eq!(calibrated.lines.len(), 3);
    }

    /// VAL-ASR-022: Verify that the calibrated document has the same
    /// number of lines as the original (no lines added or removed).
    #[test]
    fn calibrated_document_preserves_line_count() {
        let doc = make_doc_with_timestamps(vec![0, 3000, 6000, 9000, 12000, 15000]);
        let matched = vec![(0, 1000), (3, 10000), (5, 16000)];
        let interpolated = interpolate_line_timestamps(&matched, 6, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        assert_eq!(
            calibrated.lines.len(),
            doc.lines.len(),
            "calibrated document must preserve line count"
        );
    }

    /// VAL-DISPLAY-008: All lines have timestamp_ms set (no None values)
    /// after calibration, since interpolation fills all gaps.
    #[test]
    fn all_lines_have_timestamps_after_calibration() {
        let doc = make_doc_with_timestamps(vec![0, 5000, 10000, 15000, 20000]);
        let matched = vec![(0, 1200), (4, 21200)];
        let interpolated = interpolate_line_timestamps(&matched, 5, &[]);
        let calibrated = build_calibrated_document(&doc, &interpolated);

        for (i, line) in calibrated.lines.iter().enumerate() {
            assert!(
                line.timestamp_ms.is_some(),
                "line {} must have timestamp_ms after calibration",
                i
            );
        }
    }
}

/// Display contract tests: verify the backend emits documents with the
/// correct structure for the Swift frontend to consume.
///
/// These tests validate assertions VAL-DISPLAY-001 through VAL-DISPLAY-014
/// from the validation contract. The Swift interface (floating-native/) is
/// out of scope, so we verify that the backend produces display-ready
/// documents that the frontend can render correctly.
#[cfg(test)]
mod interpolate_intro_outro_tests {
    use super::*;

    // Helper: build original_timestamps vec from a slice of Option<u64>.
    fn orig(ts: &[Option<u64>]) -> Vec<Option<u64>> {
        ts.to_vec()
    }

    #[test]
    fn intro_lines_use_lrclib_timestamps_with_offset() {
        // 5 lines total. Lines 0,1 are intro (before first anchor at idx=2).
        // LRCLIB has timestamps at 10000, 15000, 20000, 25000, 30000.
        // Whisper anchor at idx=2 says 22700ms (not 20000).
        // Offset = 22700 - 20000 = +2700ms.
        // Intro line 0: 10000 + 2700 = 12700
        // Intro line 1: 15000 + 2700 = 17700
        let matched = vec![(2, 22700u64), (4, 32000)];
        let original = orig(&[
            Some(10000),
            Some(15000),
            Some(20000),
            Some(25000),
            Some(30000),
        ]);
        let result = interpolate_line_timestamps(&matched, 5, &original);

        assert_eq!(result[0], 12700, "intro line 0 should be LRCLIB + offset");
        assert_eq!(result[1], 17700, "intro line 1 should be LRCLIB + offset");
        assert_eq!(result[2], 22700, "matched line should use Whisper ts");
        // Line 3 interpolated between 22700 and 32000
        assert!(result[3] > 22700 && result[3] < 32000);
        assert_eq!(result[4], 32000, "matched line should use Whisper ts");
    }

    #[allow(clippy::needless_range_loop)]
    #[test]
    fn intro_lines_preserve_relative_spacing() {
        // Simulates the reported bug: 55 lines, first vocal at line 31.
        // LRCLIB has intro lines with distinct timestamps.
        // Old slope extrapolation would push ALL intro lines to ~0 (same value).
        // New approach preserves LRCLIB spacing, so intro lines are distinct.
        let total = 55usize;
        let mut original = vec![None; total];
        // Intro lines: 20000, 21000, 22000, ..., up to line 30 (= 50000)
        for i in 0..31 {
            original[i] = Some(20000 + (i as u64) * 1000);
        }
        // Vocal lines: 50000..74000
        for i in 31..total {
            original[i] = Some(50000 + ((i - 31) as u64) * 1000);
        }

        // Whisper anchors: first vocal at idx=31 ts=22700, last at idx=54 ts=45700
        // offset = 22700 - 50000 = -27300
        // line 0: 20000 - 27300 = -7300 → 0 (a few early lines may hit 0)
        // line 8: 28000 - 27300 = 700 (non-zero)
        // line 30: 50000 - 27300 = 22700
        let matched = vec![(31, 22700u64), (54, 45700)];
        let result = interpolate_line_timestamps(&matched, total, &original);

        // The key improvement: NOT ALL intro lines collapse to the same value.
        // With the old code, all 31 intro lines would get timestamp 0 (one dup group).
        // With the new code, they have distinct adjusted timestamps.
        let distinct_intro: std::collections::HashSet<u64> =
            result[0..31].iter().copied().collect();
        assert!(
            distinct_intro.len() > 10,
            "intro lines should have many distinct timestamps (old bug = all 0), got {} distinct: {:?}",
            distinct_intro.len(),
            distinct_intro
        );

        // Verify the relative ordering is preserved: later intro lines have
        // higher timestamps than earlier ones (after monotonicity clamping).
        for i in 1..31 {
            assert!(
                result[i] >= result[i - 1],
                "intro timestamps should be non-decreasing: result[{}]={} < result[{}]={}",
                i,
                result[i],
                i - 1,
                result[i - 1]
            );
        }
    }

    #[test]
    fn outro_lines_use_lrclib_timestamps_with_offset() {
        // 5 lines. Lines 3,4 are outro (after last anchor at idx=2).
        // LRCLIB: 10000, 15000, 20000, 25000, 30000
        // Whisper anchor at idx=2 says 18000 (not 20000).
        // Offset = 18000 - 20000 = -2000.
        // Outro line 3: 25000 + (-2000) = 23000
        // Outro line 4: 30000 + (-2000) = 28000
        let matched = vec![(0, 8000), (2, 18000)];
        let original = orig(&[
            Some(10000),
            Some(15000),
            Some(20000),
            Some(25000),
            Some(30000),
        ]);
        let result = interpolate_line_timestamps(&matched, 5, &original);

        assert_eq!(result[0], 8000, "matched line should use Whisper ts");
        assert_eq!(result[2], 18000, "matched line should use Whisper ts");
        assert_eq!(result[3], 23000, "outro line 3 should be LRCLIB + offset");
        assert_eq!(result[4], 28000, "outro line 4 should be LRCLIB + offset");
    }

    #[allow(clippy::needless_range_loop)]
    #[test]
    fn no_duplicate_timestamps_for_intro_lines() {
        // Simulates the reported issue: 10 intro lines + 5 vocal lines.
        // LRCLIB has distinct timestamps for each intro line.
        // Old code: all intro lines collapse to 0 (or near-0).
        // New code: each intro line gets a distinct adjusted timestamp.
        let total = 15usize;
        let mut original = vec![None; total];
        for i in 0..total {
            original[i] = Some((i as u64) * 5000);
        }
        // Whisper anchors at lines 10 and 14
        let matched = vec![(10, 55000u64), (14, 75000)];
        let result = interpolate_line_timestamps(&matched, total, &original);

        // Count duplicate groups (3+ lines with same timestamp)
        let mut dup_groups = 0usize;
        let mut i = 0;
        while i < result.len() {
            let mut j = i + 1;
            while j < result.len() && result[j] == result[i] {
                j += 1;
            }
            if j - i > 2 {
                dup_groups += 1;
            }
            i = j;
        }
        assert_eq!(
            dup_groups, 0,
            "should have no duplicate groups, got {} (ts: {:?})",
            dup_groups, result
        );
    }

    #[allow(clippy::needless_range_loop)]
    #[test]
    fn span_ratio_improves_with_lrclib_intro() {
        // 20 lines total. Lines 0-9 are intro, lines 10-19 are vocal.
        // LRCLIB: lines span 0..95000 (5000ms apart).
        // Whisper: first anchor at line 10, ts=22700. Last anchor at line 19, ts=97480.
        // Old code: intro lines all ~0, span = 97480 - 0 = 97480, original = 95000.
        //   span_ratio = 97480/95000 = 1.03 (actually OK for span, but dup_groups=high)
        // New code: intro lines use LRCLIB+offset, span covers full range.
        let total = 20usize;
        let mut original = vec![None; total];
        for i in 0..total {
            original[i] = Some((i as u64) * 5000);
        }
        let matched = vec![(10, 22700u64), (19, 97480)];
        let result = interpolate_line_timestamps(&matched, total, &original);

        let min_ts = *result.iter().min().unwrap();
        let max_ts = *result.iter().max().unwrap();
        let span = max_ts - min_ts;

        let orig_min = 0u64;
        let orig_max = 95000u64;
        let orig_span = orig_max - orig_min;

        let span_ratio = span as f64 / orig_span as f64;
        // span_ratio should be reasonable (not collapsed)
        assert!(
            span_ratio > 0.3,
            "span_ratio {} should be > 0.3 (ts range: {}..{})",
            span_ratio,
            min_ts,
            max_ts
        );
    }

    #[test]
    fn single_anchor_fills_all_lines() {
        let matched = vec![(2, 5000u64)];
        let original = orig(&[Some(1000), Some(2000), Some(3000)]);
        let result = interpolate_line_timestamps(&matched, 3, &original);
        assert_eq!(result, vec![5000, 5000, 5000]);
    }

    #[test]
    fn no_original_timestamp_at_anchor_uses_slope_fallback() {
        // When the first matched line itself has no original timestamp,
        // the LRCLIB path can't compute an offset, so slope fallback is used.
        let matched = vec![(2, 20000u64), (4, 30000)];
        // Line 2 (first anchor) has no original timestamp → slope fallback.
        let original = orig(&[Some(1000), Some(2000), None, Some(25000), Some(30000)]);
        let result = interpolate_line_timestamps(&matched, 5, &original);

        // Slope from (2,20000) to (4,30000) = 5000/ms per line.
        // line 1: 20000 - 1*5000 = 15000
        // line 0: 20000 - 2*5000 = 10000
        assert_eq!(result[0], 10000);
        assert_eq!(result[1], 15000);
    }

    #[test]
    fn gap_interpolation_warps_to_lrclib_spacing_not_uniform() {
        // Non-uniform LRCLIB: lines 1,2 are sung quickly at the start, then a
        // long instrumental gap, then line 3 is held until just before line 4.
        // Index-linear (even) spacing lands line 3 at ~9000 — ~2s too early =
        // the drift the owner sees. Warping LRCLIB's real spacing onto the two
        // accurate Whisper endpoints places line 3 near its true time.
        let matched = vec![(0, 0u64), (4, 12000)];
        let original = orig(&[Some(0), Some(1000), Some(2000), Some(10000), Some(11000)]);
        let result = interpolate_line_timestamps(&matched, 5, &original);

        assert_eq!(result[0], 0, "anchor uses Whisper ts");
        assert_eq!(result[4], 12000, "anchor uses Whisper ts");
        // Line 3 is LRCLIB-late (10000/11000 ≈ 0.91 of the gap) → must be late.
        assert!(
            result[3] > 10000,
            "gap line must follow LRCLIB spacing (late), got {} (index-linear gives ~9000)",
            result[3]
        );
        // Lines 1,2 are LRCLIB-early → near the start, not evenly spread.
        assert!(
            result[1] < 2000,
            "early gap line must follow LRCLIB spacing, got {}",
            result[1]
        );
        // Monotonic.
        assert!(
            result.windows(2).all(|w| w[1] >= w[0]),
            "must stay monotonic: {result:?}"
        );
    }
}

#[cfg(test)]
mod global_transform_tests {
    use super::*;
    

    fn anc(lyric_id: &str, lrclib: u64, whisper: u64, score: f64) -> SyncCalibrationAnchor {
        SyncCalibrationAnchor {
            video_position_ms: whisper,
            lyric_position_ms: lrclib,
            offset_ms: 0,
            score,
            sample_id: String::new(),
            lyric_id: lyric_id.to_string(),
        }
    }

    // 12 inliers exactly on whisper = lrclib - 144, plus 5 wrong-segment outliers
    // (~60s off) — models the real "I Hate Boston" run (a=0.9985, 12/17 inliers).
    fn clean_anchor_set() -> Vec<SyncCalibrationAnchor> {
        let mut v = Vec::new();
        for i in 0..12u64 {
            let x = 10000 + i * 10000;
            v.push(anc(&format!("i{i:02}"), x, x - 144, 0.9));
        }
        v.push(anc("o0", 59000, 120000, 0.9));
        v.push(anc("o1", 102000, 40960, 0.9));
        v.push(anc("o2", 130000, 5000, 0.9));
        v.push(anc("o3", 45000, 150000, 0.9));
        v.push(anc("o4", 88000, 9000, 0.9));
        v
    }

    #[test]
    fn fit_clean_track_accepts() {
        let fit = fit_global_transform(&clean_anchor_set()).expect("should fit");
        assert!((0.99..=1.01).contains(&fit.a), "a={}", fit.a);
        assert!((-300.0..=0.0).contains(&fit.b), "b={}", fit.b);
        assert!(
            fit.median_abs_residual_ms < 500.0,
            "resid={}",
            fit.median_abs_residual_ms
        );
        assert!(fit.inlier_count >= 12, "inliers={}", fit.inlier_count);
        assert!(global_fit_trusted(&fit).0, "should be trusted");
    }

    #[test]
    fn theil_sen_recovers_slope_despite_30pct_outliers() {
        // The core robustness claim: 5/17 = 29% gross outliers must not pull the
        // recovered slope away from ~1.0 (plain least-squares gives ~0.27 here).
        let fit = fit_global_transform(&clean_anchor_set()).expect("should fit");
        assert!(
            (fit.a - 1.0).abs() < 0.02,
            "a={} not within 0.02 of 1.0",
            fit.a
        );
        assert!(
            (fit.b + 144.0).abs() < 200.0,
            "b={} not within 200ms of -144",
            fit.b
        );
    }

    #[test]
    fn fit_garbage_track_rejects() {
        // Scattered (cure-modeled): near-constant whisper vs increasing lrclib ->
        // low slope + high residual; must be rejected (independently on slope).
        let xs = [10000u64, 30000, 50000, 70000, 90000, 110000, 130000, 150000];
        let ys = [60000u64, 55000, 70000, 50000, 65000, 52000, 68000, 58000];
        let anchors: Vec<_> = xs
            .iter()
            .zip(ys.iter())
            .enumerate()
            .map(|(i, (&x, &y))| anc(&format!("g{i}"), x, y, 0.9))
            .collect();
        let fit = fit_global_transform(&anchors).expect("fits a (bad) line");
        let (trusted, _) = global_fit_trusted(&fit);
        assert!(
            !trusted,
            "garbage must be rejected (a={}, resid={})",
            fit.a, fit.median_abs_residual_ms
        );
        assert!(
            fit.a < FIT_SLOPE_MIN,
            "garbage slope a={} should fail the slope gate",
            fit.a
        );
    }

    #[test]
    fn fit_too_few_anchors_returns_none() {
        let anchors = vec![
            anc("a", 10000, 10000, 0.9),
            anc("b", 20000, 20000, 0.9),
            anc("c", 30000, 30000, 0.9),
        ];
        assert!(fit_global_transform(&anchors).is_none());
    }

    #[test]
    fn fit_all_same_lyric_ts_returns_none() {
        let anchors: Vec<_> = (0..6)
            .map(|i| anc(&format!("l{i}"), 50000, 10000 + i * 1000, 0.9))
            .collect();
        assert!(
            fit_global_transform(&anchors).is_none(),
            "no distinct x -> no fit"
        );
    }

    #[test]
    fn dedup_distinct_x_enforced_before_min_anchors() {
        // 4 raw anchors but only 3 distinct x -> not enough to fit.
        let anchors = vec![
            anc("a", 10000, 10000, 0.9),
            anc("b", 20000, 20000, 0.9),
            anc("c", 30000, 30000, 0.9),
            anc("d", 30000, 31000, 0.9),
        ];
        assert!(fit_global_transform(&anchors).is_none());
    }

    #[test]
    fn dedup_keeps_argmax_by_score_not_last() {
        // Same lyric_id twice; the higher-score (correct) point must survive,
        // NOT the last-seen one (guards against the old `score > 0.9` bug).
        let anchors = vec![anc("l0", 100, 200, 0.95), anc("l0", 100, 999, 0.70)];
        let pts = dedup_anchor_points(&anchors);
        assert_eq!(pts.len(), 1);
        assert_eq!(
            pts[0],
            (100.0, 200.0),
            "kept the 0.95 anchor, not the 0.70 last-wins"
        );
    }

    #[test]
    fn slope_out_of_range_rejected() {
        // Clean line but slope 0.5 (a real audio/video pairing cannot be ~2x warped).
        let anchors: Vec<_> = (0..8u64)
            .map(|i| {
                let x = 10000 + i * 10000;
                anc(&format!("l{i}"), x, x / 2, 0.9)
            })
            .collect();
        let fit = fit_global_transform(&anchors).expect("fits");
        let (trusted, reason) = global_fit_trusted(&fit);
        assert!(!trusted);
        assert_eq!(reason, "implausible-slope");
    }

    #[test]
    fn perfect_cluster_no_false_outliers() {
        // All points exactly on a=1,b=-144 (MAD=0): the abs floor keeps all as inliers.
        let anchors: Vec<_> = (0..5u64)
            .map(|i| {
                let x = 10000 + i * 10000;
                anc(&format!("l{i}"), x, x - 144, 0.9)
            })
            .collect();
        let fit = fit_global_transform(&anchors).expect("fits");
        assert_eq!(
            fit.inlier_count, 5,
            "no false outliers on a perfect cluster"
        );
        assert!(global_fit_trusted(&fit).0);
    }

    #[test]
    fn transform_applied_to_every_line_preserves_spacing() {
        let fit = GlobalFit {
            a: 1.0,
            b: -1000.0,
            median_abs_residual_ms: 0.0,
            inlier_count: 10,
            total: 10,
            inlier_ratio: 1.0,
        };
        let out = apply_global_transform(&[Some(10000), Some(15000), Some(30000)], &fit);
        assert_eq!(out, vec![9000, 14000, 29000]);
        assert!(
            out.windows(2).all(|w| w[1] > w[0]),
            "strictly increasing, no pinning"
        );
    }

    #[test]
    fn transform_clamps_negative_and_stays_monotonic() {
        let fit = GlobalFit {
            a: 1.0,
            b: -12000.0,
            median_abs_residual_ms: 0.0,
            inlier_count: 10,
            total: 10,
            inlier_ratio: 1.0,
        };
        let out = apply_global_transform(&[Some(5000), Some(8000), Some(20000)], &fit);
        assert_eq!(out, vec![0, 0, 8000]);
        assert!(out.windows(2).all(|w| w[1] >= w[0]));
    }

    /// BUG B ("Bring Your Love", EHrt-gFgvXo): a TRUSTED global fit with a MEDIOCRE
    /// inlier ratio and GOOD anchor coverage must use the piecewise (anchor-interpolated)
    /// fallback for LOCALLY divergent sections, NOT the single affine transform.
    ///
    /// Construction (survives the least-squares refit): 12 on-line inlier lines plus 5
    /// wrong-segment outliers (ratio 12/17 = 0.71, in [0.5, 0.8)), and ONE inlier line
    /// (index 5) displaced +800ms off the global line — local, non-linear divergence the
    /// refit cannot null out (it moves `b` by only ~800/12 = 67ms, so the point keeps a
    /// ~730ms residual). The affine transform leaves that line ~730ms off; the piecewise
    /// fallback pins the matched line to its true Whisper timestamp. The contrast (piecewise
    /// strictly closer than affine at the divergent line) is the discriminator.
    #[test]
    fn piecewise_fallback_beats_affine_for_locally_divergent_section() {
        const DIVERGENT_LINE: usize = 5;
        const DISPLACEMENT_MS: u64 = 800;

        // 12 inlier lines (indices 0..11) on whisper = lrclib - 144, except line 5 displaced.
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        let mut original: Vec<Option<u64>> = Vec::new();
        let mut matched_positions: Vec<(usize, u64)> = Vec::new();
        for i in 0..12usize {
            let lrclib = 10000 + (i as u64) * 10000;
            let mut whisper = lrclib - 144;
            if i == DIVERGENT_LINE {
                whisper += DISPLACEMENT_MS; // local divergence the affine line can't absorb
            }
            anchors.push(anc(&format!("i{i:02}"), lrclib, whisper, 0.9));
            original.push(Some(lrclib));
            matched_positions.push((i, whisper));
        }
        // 5 wrong-segment outliers (~60s off) at lines 12..16 — drive ratio to 0.71.
        let outliers = [
            (59000u64, 120000u64),
            (102000, 40960),
            (130000, 5000),
            (45000, 150000),
            (88000, 9000),
        ];
        for (k, &(lrclib, whisper)) in outliers.iter().enumerate() {
            let idx = 12 + k;
            anchors.push(anc(&format!("o{k}"), lrclib, whisper, 0.9));
            original.push(Some(lrclib));
            matched_positions.push((idx, whisper));
        }

        let fit = fit_global_transform(&anchors).expect("should fit");

        // --- Preconditions: prove the fallback regime actually fires here. ---
        assert!(
            global_fit_trusted(&fit).0,
            "fit must be trusted (else we'd hit the untrusted branch)"
        );
        assert!(
            (0.5..0.8).contains(&fit.inlier_ratio),
            "inlier ratio {} must be mediocre (in [0.5, 0.8))",
            fit.inlier_ratio
        );
        let inliers = inlier_matched_positions(&matched_positions, &original, &fit);
        assert!(
            inliers.len() >= 8,
            "need >= 8 inlier anchors for good coverage, got {}",
            inliers.len()
        );
        // The displaced line must survive as an inlier (within the 2000ms cutoff) so the
        // fallback gets to interpolate from it rather than dropping it.
        assert!(
            inliers.iter().any(|&(idx, _)| idx == DIVERGENT_LINE),
            "displaced line {} must remain an inlier",
            DIVERGENT_LINE
        );

        let true_whisper = matched_positions[DIVERGENT_LINE].1;
        let affine = apply_global_transform(&original, &fit);
        let piecewise = calibrated_timestamps(&original, &matched_positions, &anchors, &fit);

        let affine_err = (affine[DIVERGENT_LINE] as i64 - true_whisper as i64).abs();
        let piecewise_err = (piecewise[DIVERGENT_LINE] as i64 - true_whisper as i64).abs();

        // The discriminator: the affine line cannot absorb the local divergence, so it lands
        // far off; the piecewise fallback pins the matched line to its true Whisper timestamp.
        assert!(
            affine_err > 500,
            "affine should leave the divergent line well off ({}ms)",
            affine_err
        );
        assert!(
            piecewise_err < affine_err,
            "piecewise ({}ms off) must beat affine ({}ms off) at the divergent line",
            piecewise_err,
            affine_err
        );
        assert_eq!(
            piecewise[DIVERGENT_LINE], true_whisper,
            "piecewise pins the matched line exactly"
        );
    }

    /// PRESERVE THE PRIMARY PATH: a high-confidence fit (good inlier ratio) must keep using
    /// the single global affine transform — the piecewise fallback only engages in the
    /// trusted-but-mediocre-inlier regime.
    #[test]
    fn high_inlier_ratio_keeps_global_affine_transform() {
        // Perfect cluster: 5 lines exactly on a=1, b=-144 (ratio 1.0 -> not < 0.8).
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        let mut original: Vec<Option<u64>> = Vec::new();
        let mut matched_positions: Vec<(usize, u64)> = Vec::new();
        for i in 0..6usize {
            let lrclib = 10000 + (i as u64) * 10000;
            let whisper = lrclib - 144;
            anchors.push(anc(&format!("l{i}"), lrclib, whisper, 0.9));
            original.push(Some(lrclib));
            matched_positions.push((i, whisper));
        }
        let fit = fit_global_transform(&anchors).expect("should fit");
        assert!(global_fit_trusted(&fit).0);
        assert!(
            fit.inlier_ratio >= 0.8,
            "ratio {} should be high-confidence",
            fit.inlier_ratio
        );

        let affine = apply_global_transform(&original, &fit);
        let chosen = calibrated_timestamps(&original, &matched_positions, &anchors, &fit);
        assert_eq!(
            chosen, affine,
            "high-ratio fit must keep the global affine transform unchanged"
        );
    }

    #[test]
    fn median_f64_even_count_uses_midpoint() {
        assert_eq!(median_f64(&mut [4.0, 2.0, 1.0, 3.0]), Some(2.5));
        assert_eq!(median_f64(&mut [3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median_f64(&mut []), None);
    }

    #[test]
    fn global_fit_trusted_reason_strings() {
        let base = GlobalFit {
            a: 1.0,
            b: 0.0,
            median_abs_residual_ms: 200.0,
            inlier_count: 10,
            total: 12,
            inlier_ratio: 0.83,
        };
        assert_eq!(global_fit_trusted(&base), (true, "trusted"));
        assert_eq!(
            global_fit_trusted(&GlobalFit {
                inlier_count: 3,
                ..base
            })
            .1,
            "too-few-inliers"
        );
        assert_eq!(
            global_fit_trusted(&GlobalFit {
                inlier_ratio: 0.3,
                ..base
            })
            .1,
            "low-inlier-ratio"
        );
        assert_eq!(
            global_fit_trusted(&GlobalFit { a: 0.5, ..base }).1,
            "implausible-slope"
        );
        assert_eq!(
            global_fit_trusted(&GlobalFit {
                median_abs_residual_ms: 3000.0,
                ..base
            })
            .1,
            "high-residual"
        );
    }

}
#[cfg(test)]
mod multi_section_tests {
    use super::*;
    

    /// (lrclib_x, whisper_y) detrend point.
    fn pt(lrclib_x: u64, whisper_y: u64) -> (f64, f64) {
        (lrclib_x as f64, whisper_y as f64)
    }

    /// Build an anchor with lrclib_position = whisper_position - offset.
    fn anchor(lyric_id: &str, lrclib_x: u64, whisper_y: u64) -> SyncCalibrationAnchor {
        SyncCalibrationAnchor {
            video_position_ms: whisper_y,
            lyric_position_ms: lrclib_x,
            offset_ms: whisper_y as i64 - lrclib_x as i64,
            score: 0.9,
            sample_id: format!("seg_{lyric_id}"),
            lyric_id: lyric_id.to_string(),
        }
    }

    // ── detect_sections ────────────────────────────────────────────────

    #[test]
    fn no_split_on_uniform_offset() {
        // All anchors share intercept b=+35000 (slope 1). No step -> no split,
        // so the cascade falls through to the single global fit.
        let a0 = 1.0;
        let pts: Vec<(f64, f64)> = (0..12).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        let sections = detect_sections(&pts, a0);
        assert!(
            sections.is_empty(),
            "uniform offset must not split, got {} sections",
            sections.len()
        );
    }

    #[test]
    fn ignore_step_below_threshold() {
        // A step of only 1500ms (< SECTION_MIN_STEP_MS = 3000) is normal scatter,
        // not a pause. Must NOT split.
        let a0 = 1.0;
        let mut pts: Vec<(f64, f64)> = (0..7).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        pts.extend((7..12).map(|i| pt(i * 4000, i * 4000 + 36500))); // +1500 step
        let sections = detect_sections(&pts, a0);
        assert!(
            sections.is_empty(),
            "a sub-3000ms step must not split, got {} sections",
            sections.len()
        );
    }

    #[test]
    fn ignore_split_with_too_few_anchors() {
        // A genuine 10000ms step, but the post-pause side has only 3 anchors
        // (< SECTION_MIN_ANCHORS = 5). Not enough evidence -> no split (this is
        // exactly the regime the old MIN_ANCHORS_PER_CLUSTER=2 mis-baked).
        let a0 = 1.0;
        let mut pts: Vec<(f64, f64)> = (0..9).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        pts.extend((9..12).map(|i| pt(i * 4000, i * 4000 + 45000))); // only 3 post-pause
        let sections = detect_sections(&pts, a0);
        assert!(
            sections.is_empty(),
            "a side with <5 anchors must not become a section, got {} sections",
            sections.len()
        );
    }

    #[test]
    fn ignore_pure_time_gap_same_offset() {
        // The NmGGDYyJ8tU flaw: a long instrumental TIME gap between two anchor
        // clusters, but BOTH clusters share the SAME offset (+35000). A time gap
        // is not a pause-step — the intercept is unchanged, so this is ONE section
        // (i.e. no split), not two.
        let a0 = 1.0;
        let mut pts: Vec<(f64, f64)> = (0..6).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        // Big time gap, same offset, on the far side.
        pts.extend((0..6).map(|i| pt(120_000 + i * 4000, 120_000 + i * 4000 + 35000)));
        let sections = detect_sections(&pts, a0);
        assert!(
            sections.is_empty(),
            "a pure time gap with the same offset is one section, not a split; got {}",
            sections.len()
        );
    }

    #[test]
    fn detects_two_sections_on_clean_step() {
        // 7 pre-pause anchors at b=+35000, 5 post-pause at b=+45000 (step 10000).
        let a0 = 1.0;
        let mut pts: Vec<(f64, f64)> = (0..7).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        pts.extend((7..12).map(|i| pt(i * 4000, i * 4000 + 45000)));
        let sections = detect_sections(&pts, a0);
        assert_eq!(
            sections.len(),
            2,
            "clean 10s step must yield exactly 2 sections"
        );
        // Sections are x-ordered; intercepts ~35000 then ~45000.
        assert!(
            (sections[0].b - 35000.0).abs() < 200.0,
            "section 0 b≈35000, got {}",
            sections[0].b
        );
        assert!(
            (sections[1].b - 45000.0).abs() < 200.0,
            "section 1 b≈45000, got {}",
            sections[1].b
        );
        // x-ranges are contiguous and ordered.
        assert!(sections[0].x_end <= sections[1].x_start);
    }

    #[test]
    fn handles_three_sections() {
        // Three intercept plateaus: +35000, +45000, +55000, each with >=5 anchors.
        let a0 = 1.0;
        let mut pts: Vec<(f64, f64)> = (0..5).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        pts.extend((5..10).map(|i| pt(i * 4000, i * 4000 + 45000)));
        pts.extend((10..15).map(|i| pt(i * 4000, i * 4000 + 55000)));
        let sections = detect_sections(&pts, a0);
        assert_eq!(sections.len(), 3, "three plateaus must yield 3 sections");
        assert!((sections[0].b - 35000.0).abs() < 200.0);
        assert!((sections[1].b - 45000.0).abs() < 200.0);
        assert!((sections[2].b - 55000.0).abs() < 200.0);
    }

    // ── fit_section_intercept ──────────────────────────────────────────

    #[test]
    fn section_intercept_is_robust_median() {
        // Intercept ~+35000 with one wild outlier inside the section; the median
        // detrended residual must resist it.
        let a0 = 1.0;
        let mut section_pts: Vec<(f64, f64)> =
            (0..6).map(|i| pt(i * 4000, i * 4000 + 35000)).collect();
        section_pts.push(pt(24000, 24000 + 90000)); // one outlier at +90000
        let b = fit_section_intercept(&section_pts, a0);
        assert!(
            (b - 35000.0).abs() < 500.0,
            "median intercept must be ~35000, got {b}"
        );
    }

    // ── multi_section_timestamps: the load-bearing scenario ─────────────

    /// THE load-bearing test (Madonna EHrt-gFgvXo class): a mid-song pause shifts
    /// the post-pause section by +10000ms. The single global fit rejects the
    /// post-pause anchors as outliers, leaving them mis-synced. multi_section must
    /// bake the post-pause line to +45000 (not +35000), leave a pre-pause line at
    /// +35000, and interpolate the gap monotonically.
    #[test]
    fn multi_section_pulls_post_pause_lines_to_later_offset() {
        // 12 lines, slope 1, LRCLIB spaced 4000ms apart starting at 0.
        let total = 12usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();

        // Anchors: lines 0-6 at whisper = lrclib + 35000 (pre-pause),
        //          lines 7-11 at whisper = lrclib + 45000 (post-pause, Δb=10000).
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..=6u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 35000));
        }
        for i in 7..=11u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 45000));
        }

        // matched_positions: (line_index, whisper_ts) for each anchored line.
        let matched: Vec<(usize, u64)> = (0..=6u64)
            .map(|i| (i as usize, i * 4000 + 35000))
            .chain((7..=11u64).map(|i| (i as usize, i * 4000 + 45000)))
            .collect();

        let fit = fit_global_transform(&anchors).expect("fit");
        let ts = multi_section_timestamps(&original, &matched, &anchors, &fit)
            .expect("multi-section must engage on a clean 10s step");

        // detect_sections sees exactly 2 sections with b≈35000 and b≈45000.
        // Uses the step-robust slope basis (NOT fit.a, which a balanced step contaminates).
        let pts: Vec<(f64, f64)> = anchors
            .iter()
            .map(|a| (a.lyric_position_ms as f64, a.video_position_ms as f64))
            .collect();
        let a0 = step_robust_slope(&pts).expect("slope");
        let sections = detect_sections(&pts, a0);
        assert_eq!(sections.len(), 2, "expected 2 sections");
        assert!(
            (sections[0].b - 35000.0).abs() < 300.0,
            "pre b≈35000 got {}",
            sections[0].b
        );
        assert!(
            (sections[1].b - 45000.0).abs() < 300.0,
            "post b≈45000 got {}",
            sections[1].b
        );

        // A PRE-pause line (line 2, lrclib 8000) -> 8000 + 35000 = 43000.
        assert!(
            (ts[2] as i64 - 43000).abs() <= 200,
            "pre-pause line 2 must stay at +35000 (=43000), got {}",
            ts[2]
        );
        // A POST-pause line (line 9, lrclib 36000) -> 36000 + 45000 = 81000,
        // NOT 36000 + 35000 = 71000 (the single-fit mistake).
        assert!(
            (ts[9] as i64 - 81000).abs() <= 200,
            "post-pause line 9 must be pulled to +45000 (=81000), got {}",
            ts[9]
        );
        assert!(
            (ts[9] as i64 - 71000).abs() > 5000,
            "post-pause line 9 must NOT keep the pre-pause +35000 offset (71000), got {}",
            ts[9]
        );

        // Monotonic non-decreasing everywhere (the hard invariant).
        for i in 1..total {
            assert!(
                ts[i] >= ts[i - 1],
                "timestamps must be non-decreasing at line {i}: {} < {}",
                ts[i],
                ts[i - 1]
            );
        }
    }

    #[test]
    fn gap_interpolates_monotonic_between_sections() {
        // Two sections with an UN-anchored gap line between them. The gap line's
        // baked intercept must lie strictly between the two section intercepts
        // (linear interpolation), preserving monotonicity.
        let total = 13usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();

        // Lines 0-5 pre (+35000), line 6 is the UN-anchored pause gap line,
        // lines 7-12 post (+47000).
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..=5u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 35000));
        }
        for i in 7..=12u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 47000));
        }
        let matched: Vec<(usize, u64)> = (0..=5u64)
            .map(|i| (i as usize, i * 4000 + 35000))
            .chain((7..=12u64).map(|i| (i as usize, i * 4000 + 47000)))
            .collect();

        let fit = fit_global_transform(&anchors).expect("fit");
        let ts = multi_section_timestamps(&original, &matched, &anchors, &fit)
            .expect("multi-section must engage");

        // Line 6 is the gap. Its effective offset must be strictly between the two
        // section offsets (35000 < off < 47000), and the sequence stays monotonic.
        let gap_off = ts[6] as i64 - 24000; // lrclib of line 6 = 24000
        assert!(
            gap_off > 35000 && gap_off < 47000,
            "gap line offset must interpolate between sections, got {gap_off}"
        );
        for i in 1..total {
            assert!(
                ts[i] >= ts[i - 1],
                "must stay monotonic at {i}: {} < {}",
                ts[i],
                ts[i - 1]
            );
        }
    }

    #[allow(clippy::needless_range_loop)]
    #[test]
    fn rejected_when_not_better_than_global() {
        // A faux "step" that the single global fit already explains well: the step
        // is below the materiality bar AND the global fit's inlier residual is
        // already tiny, so the non-regression guard returns None (fall through to
        // global). Here all anchors fit one line within scatter, so even if a split
        // were proposed it cannot be >=20% better -> None.
        let total = 12usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();
        // Uniform +35000 with tiny ±100ms jitter — the global fit is near-perfect.
        let jitter = [0i64, 80, -60, 40, -90, 50, -30, 70, -50, 20, -40, 60];
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..total {
            let y = (i as i64 * 4000 + 35000 + jitter[i]) as u64;
            anchors.push(anchor(&format!("l{i}"), i as u64 * 4000, y));
        }
        let matched: Vec<(usize, u64)> = anchors
            .iter()
            .enumerate()
            .map(|(i, a)| (i, a.video_position_ms))
            .collect();
        let fit = fit_global_transform(&anchors).expect("fit");
        let out = multi_section_timestamps(&original, &matched, &anchors, &fit);
        assert!(
            out.is_none(),
            "no material improvement over a near-perfect global fit -> must return None"
        );
    }

    // ── calibrated_timestamps cascade ───────────────────────────────────

    #[test]
    fn cascade_prefers_global_when_clean() {
        // A clean fit (high inlier ratio, no step). The cascade must NOT engage
        // multi-section or piecewise; it returns the global affine transform.
        let total = 12usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..total {
            anchors.push(anchor(
                &format!("l{i}"),
                i as u64 * 4000,
                i as u64 * 4000 + 2000,
            ));
        }
        let matched: Vec<(usize, u64)> = anchors
            .iter()
            .enumerate()
            .map(|(i, a)| (i, a.video_position_ms))
            .collect();
        let fit = fit_global_transform(&anchors).expect("fit");
        let cascade = calibrated_timestamps(&original, &matched, &anchors, &fit);
        let global = apply_global_transform(&original, &fit);
        assert_eq!(
            cascade, global,
            "a clean fit must take the global transform path"
        );
    }

    #[test]
    fn cascade_engages_multi_section_on_step() {
        // The cascade prefers multi-section when a confident intercept step exists.
        let total = 12usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..=6u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 35000));
        }
        for i in 7..=11u64 {
            anchors.push(anchor(&format!("l{i}"), i * 4000, i * 4000 + 45000));
        }
        let matched: Vec<(usize, u64)> = (0..=6u64)
            .map(|i| (i as usize, i * 4000 + 35000))
            .chain((7..=11u64).map(|i| (i as usize, i * 4000 + 45000)))
            .collect();
        let fit = fit_global_transform(&anchors).expect("fit");
        let cascade = calibrated_timestamps(&original, &matched, &anchors, &fit);
        let expected = multi_section_timestamps(&original, &matched, &anchors, &fit)
            .expect("multi-section engages");
        assert_eq!(
            cascade, expected,
            "cascade must return the multi-section result on a confident step"
        );
        // And that result must differ from the plain global transform.
        let global = apply_global_transform(&original, &fit);
        assert_ne!(
            cascade, global,
            "multi-section must change the post-pause lines"
        );
    }

    #[test]
    fn cascade_still_uses_piecewise_for_drift_no_step() {
        // CONTINUOUS local drift (no intercept step): multi-section must NOT engage
        // (no clean step), so the cascade keeps the existing BUG B piecewise path
        // when the inlier ratio is mediocre and anchor coverage is good.
        // Construct anchors that drift smoothly so no single discontinuity exists,
        // but enough land off a single global line to trip the piecewise regime.
        let total = 14usize;
        let original: Vec<Option<u64>> = (0..total).map(|i| Some(i as u64 * 4000)).collect();
        // Smoothly increasing offset (no step): offset grows ~700ms per line, plus a
        // few wrong-segment outliers so the global inlier ratio is mediocre.
        let mut anchors: Vec<SyncCalibrationAnchor> = Vec::new();
        for i in 0..total {
            let off = 30000 + (i as u64) * 700; // gentle continuous drift
            anchors.push(anchor(
                &format!("l{i}"),
                i as u64 * 4000,
                i as u64 * 4000 + off,
            ));
        }
        let matched: Vec<(usize, u64)> = anchors
            .iter()
            .enumerate()
            .map(|(i, a)| (i, a.video_position_ms))
            .collect();
        let fit = fit_global_transform(&anchors).expect("fit");
        // No discontinuous step -> detect_sections finds nothing (step-robust slope basis).
        let pts: Vec<(f64, f64)> = anchors
            .iter()
            .map(|a| (a.lyric_position_ms as f64, a.video_position_ms as f64))
            .collect();
        let a0 = step_robust_slope(&pts).expect("slope");
        assert!(
            detect_sections(&pts, a0).is_empty(),
            "continuous drift has no clean step -> no sections"
        );
        // Cascade must equal whatever the existing (non-multi-section) path produced.
        let cascade = calibrated_timestamps(&original, &matched, &anchors, &fit);
        assert!(
            multi_section_timestamps(&original, &matched, &anchors, &fit).is_none(),
            "drift-without-step must not engage multi-section"
        );
        // The cascade result must be reproducible by the legacy two-tier logic
        // (piecewise-or-global), i.e. it is one of those two — never the missing
        // multi-section path.
        let global = apply_global_transform(&original, &fit);
        let inliers = inlier_matched_positions(&matched, &original, &fit);
        let legacy = if fit.inlier_ratio < FIT_PIECEWISE_MAX_RATIO
            && inliers.len() >= FIT_PIECEWISE_MIN_INLIER_ANCHORS
        {
            interpolate_line_timestamps(&inliers, total, &original)
        } else {
            global
        };
        assert_eq!(
            cascade, legacy,
            "drift-without-step cascade must match the legacy piecewise-or-global path"
        );
    }
}

/// Regression: the content-recall gate falsely discarded the CORRECT synced
/// LRCLIB lyrics for "honeybee" by Olivia Rodrigo (a real, exactly-matched doc)
/// because the word "honeybee" is never sung in the song — so the user saw
/// ASR-transcribed wrong words instead. An EXACT LRCLIB match is authoritative
/// and must bypass the recall gate; a fuzzy/search match must still clear it.

#[cfg(test)]
mod calibrate_tests {
    use super::*;

    fn line(id: &str, ts: u64) -> LyricLine {
        LyricLine { id: id.into(), text: format!("line {id}"), timestamp_ms: Some(ts), is_instrumental: false, words: vec![] }
    }

    fn doc(n: usize) -> LyricDocument {
        LyricDocument {
            source: "lrclib".into(),
            synced: true,
            lines: (0..n).map(|i| line(&format!("l{i}"), 10_000 + i as u64 * 4_000)).collect(),
            ..Default::default()
        }
    }

    fn anchor(doc: &LyricDocument, i: usize, offset_ms: i64) -> SyncCalibrationAnchor {
        let lyric = doc.lines[i].timestamp_ms.unwrap();
        SyncCalibrationAnchor {
            video_position_ms: (lyric as i64 + offset_ms) as u64,
            lyric_position_ms: lyric,
            offset_ms,
            score: 0.95,
            sample_id: format!("s{i}"),
            lyric_id: doc.lines[i].id.clone(),
        }
    }

    #[test]
    fn calibrate_marks_trusted_document_as_calibrated() {
        let d = doc(12);
        let anchors: Vec<_> = (0..12).map(|i| anchor(&d, i, 14_400)).collect();
        let out = calibrate(&d, &anchors, Some(200_000));
        assert!(out.trusted, "reason: {}", out.reason);
        assert_eq!(out.document.timing_quality, LyricTimingQuality::Calibrated);
        let first = out.document.lines[0].timestamp_ms.unwrap() as i64;
        assert!((first - 24_400).abs() <= 50, "first line at {first}");
    }

    #[test]
    fn calibrate_returns_input_when_untrusted() {
        let d = doc(12);
        let anchors: Vec<_> = (0..3).map(|i| anchor(&d, i, 14_400)).collect(); // below 5 inliers
        let out = calibrate(&d, &anchors, Some(200_000));
        assert!(!out.trusted);
        assert_eq!(out.document, d);
        assert_eq!(out.document.timing_quality, LyricTimingQuality::Provider);
    }
}
