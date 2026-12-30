//! When a reader reads: as the system says something changed, and at a pace of its own only while there is what the system
//! does not say and somebody to see it. Each system's pace is one function of [`Look`], in its own reader.
#![cfg_attr(target_os = "macos", allow(dead_code))]

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use linea_core::playback::NowPlaying;

use crate::latest::{now_ms, Latest};

/// Two readings are never closer than this, however much the system says. The first of many is read at once.
pub(crate) const APART: Duration = Duration::from_millis(250);
/// How often a player, or a system, that did not answer is asked again, and a track held through a blank looked at.
pub(crate) const RETRY: Duration = Duration::from_millis(250);

/// What a reader found, for its pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Look {
    /// The track the clock follows plays.
    pub plays: bool,
    /// Somebody did not answer, or a track is held: this reading is not the last word.
    pub unsure: bool,
    /// The window is on the screen.
    pub seen: bool,
}

struct State {
    rung: bool,
    seen: bool,
    over: bool,
}

/// Has a reader read now. What rings while it reads is not lost: it reads again.
#[derive(Clone)]
pub(crate) struct Wake(Arc<(Mutex<State>, Condvar)>);

impl Default for Wake {
    /// The window opens on the screen.
    fn default() -> Self {
        Self(Arc::new((Mutex::new(State { rung: false, seen: true, over: false }), Condvar::new())))
    }
}

impl Wake {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0 .0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.0 .1.notify_all();
    }

    pub(crate) fn ring(&self) {
        self.change(|state| state.rung = true);
    }

    /// Whether the window is on the screen. As it comes back, what went by is read at once.
    pub(crate) fn watched(&self, seen: bool) {
        if self.lock().seen != seen {
            self.change(|state| (state.seen, state.rung) = (seen, state.rung || seen));
        }
    }

    pub(crate) fn seen(&self) -> bool {
        self.lock().seen
    }

    /// The reader ends.
    pub(crate) fn end(&self) {
        self.change(|state| state.over = true);
    }

    pub(crate) fn over(&self) -> bool {
        self.lock().over
    }

    /// Until it rings, `pace` goes by (`None`: only the ring) or it is over; a ring waits for [`APART`] from `last`, when the
    /// last reading began.
    pub(crate) fn wait(&self, last: Instant, pace: Option<Duration>) {
        let mut state = self.lock();
        loop {
            let until = if state.rung { Some(last + APART) } else { pace.map(|pace| last + pace.max(APART)) };
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            if state.over || left == Some(Duration::ZERO) {
                break;
            }
            state = match left {
                Some(left) => self.0 .1.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0,
                None => self.0 .1.wait(state).unwrap_or_else(|e| e.into_inner()),
            };
        }
        state.rung = false;
    }
}

/// Ends its reader's thread when dropped.
pub(crate) struct ReaderHandle(Wake);

impl Drop for ReaderHandle {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// One reading of every session. `quiet`: somebody did not answer, and stands in it as they were.
pub(crate) struct Found {
    pub sessions: Result<Vec<NowPlaying>, String>,
    pub quiet: bool,
}

/// Runs `read` on a thread named `linea-media-<name>`, feeding `latest`: at once, whenever `wake` rings, and at the `pace` of
/// what it found. `changed` rings when another app has the track, or it plays or stops.
pub(crate) fn spawn_reader(
    name: &'static str,
    wake: Wake,
    latest: Latest,
    changed: Option<Wake>,
    pace: fn(Look) -> Option<Duration>,
    mut read: impl FnMut() -> Found + Send + 'static,
) -> ReaderHandle {
    let handle = ReaderHandle(wake.clone());
    let spawned = std::thread::Builder::new().name(format!("linea-media-{name}")).spawn(move || {
        let mut had = None;
        while !wake.over() {
            let began = Instant::now();
            let Found { sessions, quiet } = read();
            latest.update(sessions, now_ms());
            let has = latest.current().map(|np| (np.source, np.playing));
            let look = Look { plays: has.as_ref().is_some_and(|(_, playing)| *playing), unsure: quiet || latest.unsettled(), seen: wake.seen() };
            if has != had {
                had = has;
                if let Some(changed) = &changed {
                    changed.ring();
                }
            }
            wake.wait(began, pace(look));
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, source = name, "cannot start the media reader");
    }
    handle
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waited(wake: &Wake, last: Instant, pace: Option<Duration>) -> Duration {
        let from = Instant::now();
        wake.wait(last, pace);
        from.elapsed()
    }
    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_ring_is_read_at_once_but_never_twice_in_a_row() {
        let wake = Wake::default();
        let long_ago = Instant::now() - 10 * APART;
        wake.ring(); // before anybody waited
        assert!(waited(&wake, long_ago, None) < 100 * MS);
        let last = Instant::now();
        for _ in 0..50 {
            wake.ring();
        }
        assert!(waited(&wake, last, None) >= APART - 5 * MS, "many together are one more reading");
        let rings = wake.clone();
        std::thread::spawn(move || {
            std::thread::sleep(100 * MS);
            rings.ring();
        });
        let quiet = waited(&wake, long_ago, None);
        assert!(quiet >= 95 * MS && quiet < 1_000 * MS, "with no pace, only a ring ends it: {quiet:?}");
    }

    #[test]
    fn a_window_that_comes_back_rings_and_one_that_goes_does_not() {
        let wake = Wake::default();
        let long_ago = Instant::now() - 10 * APART;
        wake.watched(true);
        wake.watched(false);
        assert!(!wake.seen());
        assert!(waited(&wake, Instant::now(), Some(300 * MS)) >= 295 * MS);
        wake.watched(true);
        assert!(wake.seen() && waited(&wake, long_ago, None) < 100 * MS);
    }

    #[test]
    fn who_ends_waits_for_nothing() {
        let wake = Wake::default();
        wake.end();
        assert!(waited(&wake, Instant::now(), None) < 100 * MS && wake.over());
    }
}
