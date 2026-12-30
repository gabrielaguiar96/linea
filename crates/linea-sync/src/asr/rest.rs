//! When the speech server gives its memory back. Once used, it holds about 0.6 GB of the machine's memory on Linux and Windows
//! (where it has 1.4 GB set aside) and 0.8 GB on a Mac for as long as it is there, and comes back in 0.4 to 4 s, beside a
//! session's search and download (measured on GitHub's machines, 2026-12-26; the first start ever on a Mac took 22 s).
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// With no session for this long: longer than most songs, whose sessions end well before they do, so that from song to song
/// it stays.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// The track that plays ends this soon: the next one is about to need the server.
const NEXT_SOON: Duration = Duration::from_secs(60);
/// With no session for this long, the song that plays has all it needed.
const QUIET: Duration = Duration::from_secs(30);
/// How often it is asked whether a session began ([`Uses::begun`]).
const LOOK: Duration = Duration::from_millis(100);

/// The rule: nobody has used it for [`IDLE`], and no other track is about to begin. `left`: until the one that plays ends.
pub(super) fn is_due(idle: Duration, left: Option<Duration>) -> bool {
    idle >= IDLE && left.is_none_or(|left| left > NEXT_SOON)
}

/// Whether nobody needs the machine for now, and no other track is about to: the time for what no song waits for.
pub(super) fn is_quiet(idle: Duration, left: Option<Duration>) -> bool {
    idle >= QUIET && left.is_none_or(|left| left > NEXT_SOON)
}

/// The sessions there are, and since when there is none.
#[derive(Clone)]
pub(super) struct Uses(Arc<Mutex<(usize, Instant)>>);

impl Default for Uses {
    fn default() -> Self {
        Self(Arc::new(Mutex::new((0, Instant::now()))))
    }
}

impl Uses {
    fn lock(&self) -> MutexGuard<'_, (usize, Instant)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn begin(&self) -> InUse {
        self.lock().0 += 1;
        InUse(self.clone())
    }

    /// How long nobody has used it at `now`; `None` while somebody does.
    pub(super) fn idle_at(&self, now: Instant) -> Option<Duration> {
        let (uses, since) = *self.lock();
        (uses == 0).then(|| now.saturating_duration_since(since))
    }

    /// Returns once somebody uses it.
    pub(super) async fn begun(&self) {
        while self.idle_at(Instant::now()).is_some() {
            tokio::time::sleep(LOOK).await;
        }
    }
}

/// One use, until it is dropped.
pub struct InUse(Uses);

impl Drop for InUse {
    fn drop(&mut self) {
        let mut uses = self.0.lock();
        *uses = (uses.0 - 1, Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rests_when_nobody_used_it_for_a_while_and_no_track_is_about_to_begin() {
        let s = Duration::from_secs;
        for (idle, left, due) in [
            (IDLE, None, true),
            (IDLE - s(1), None, false),
            (IDLE, Some(s(600)), true),
            (IDLE, Some(NEXT_SOON), false),
            (10 * IDLE, Some(s(0)), false),
            (s(0), Some(s(600)), false),
        ] {
            assert_eq!(is_due(idle, left), due, "{idle:?} {left:?}");
        }
    }

    #[test]
    fn it_is_quiet_once_the_song_has_what_it_needs_and_while_no_other_is_about_to_begin() {
        let s = Duration::from_secs;
        for (idle, left, quiet) in [
            (QUIET, None, true),
            (QUIET - s(1), None, false),
            (QUIET, Some(s(120)), true),
            (QUIET, Some(NEXT_SOON), false),
        ] {
            assert_eq!(is_quiet(idle, left), quiet, "{idle:?} {left:?}");
        }
    }

    #[test]
    fn its_idle_time_begins_as_the_last_use_ends() {
        let uses = Uses::default();
        let (first, second) = (uses.begin(), uses.begin());
        let later = Instant::now() + 2 * IDLE;
        assert_eq!(uses.idle_at(later), None);
        drop(first);
        assert_eq!(uses.idle_at(later), None);
        let ended = Instant::now();
        drop(second);
        let idle = uses.idle_at(later).unwrap();
        assert!(idle <= later - ended, "{idle:?}");
        assert_eq!(uses.idle_at(ended), Some(Duration::ZERO), "a clock read before the end is no idle time");
    }
}
