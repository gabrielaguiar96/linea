// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 3233-3275)
#![allow(clippy::needless_range_loop)]
#[allow(unused_imports)]
use super::*;

/// Compute quality gate parameters from aligned timestamps and original span.
/// Returns (duplicate_groups, span_ratio, cache_safe).
/// Extracted from `align_lyrics_to_whisper` for testability.
pub(crate) fn quality_gate_from_timestamps(aligned_ts: &[u64], original_span: u64) -> (usize, f64, bool) {
    let duplicate_groups = {
        let mut groups = 0usize;
        let mut i = 0;
        while i < aligned_ts.len() {
            let mut j = i + 1;
            while j < aligned_ts.len() && aligned_ts[j] == aligned_ts[i] {
                j += 1;
            }
            if j - i > 2 {
                groups += 1;
            }
            i = j;
        }
        groups
    };
    // Use min/max instead of first/last to handle non-monotonic timestamps.
    // Whisper anchors may arrive in any order, so first/last can produce
    // incorrect (deflated) span when timestamps are not sorted.
    let min_ts = aligned_ts.iter().copied().min().unwrap_or(0);
    let max_ts = aligned_ts.iter().copied().max().unwrap_or(0);
    let span_ms = max_ts.saturating_sub(min_ts);
    let span_ratio = if original_span > 0 {
        span_ms as f64 / original_span as f64
    } else {
        1.0
    };
    // Relaxed dup threshold to <5 to tolerate small flat regions from interp/monotonicity
    // on real ASR (was <3, causing many "calibrated-unsafe" even with decent coverage).
    // This is part of span/gate calc fixes for practical sync reliability.
    let cache_safe = duplicate_groups < 5 && span_ratio > 0.3;
    crate::diag::log_event(
        "lyrics.quality_gate",
        &format!(
            "dups={} ratio={:.3} safe={} span_ms={} orig_span={}",
            duplicate_groups, span_ratio, cache_safe, span_ms, original_span
        ),
    );
    (duplicate_groups, span_ratio, cache_safe)
}
