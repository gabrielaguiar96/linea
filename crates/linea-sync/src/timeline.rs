//! A sync session's one clock: the ms since its track was detected, the `at_ms` of every line of
//! the pipeline's log. A session runs its work, and its speech side's, inside [`scope`]; whatever
//! they call (the search, yt-dlp, the speech server) logs `at_ms = timeline::at_ms()`, which is
//! empty outside a session (the examples, a start no session asked for).
use std::future::Future;
use std::time::Instant;

tokio::task_local! {
    static DETECTED_AT: Instant;
}

/// The ms since the current session's track was detected; `None` outside a session.
pub fn at_ms() -> Option<u64> {
    DETECTED_AT.try_with(|detected_at| detected_at.elapsed().as_millis() as u64).ok()
}

/// Runs `work` on the clock of a track detected at `detected_at`.
pub async fn scope<F: Future>(detected_at: Instant, work: F) -> F::Output {
    DETECTED_AT.scope(detected_at, work).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_clock_counts_inside_a_scope_only() {
        assert_eq!(at_ms(), None);
        let detected_at = Instant::now() - std::time::Duration::from_millis(1_500);
        let inside = scope(detected_at, async { at_ms() }).await;
        assert!(inside.is_some_and(|ms| (1_500..60_000).contains(&ms)), "{inside:?}");
        assert_eq!(at_ms(), None, "only inside");
    }
}
