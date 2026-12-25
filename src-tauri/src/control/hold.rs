//! `linea-ctl hold`: the app's next `resize_window` or `stretch_window` waits, before it touches the window or before it answers, as on a
//! slow machine; or the next `stretch_window` is refused, as by a window that would not take the size. The e2e of the YouTube mode's window put the person's next gesture in that gap. It is in the app,
//! not in the page: the page reaches the app by `fetch` or by `postMessage` (all of Windows, and anywhere once a
//! `fetch` failed), and patching one of them holds nothing on the other.
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Deserialize;

/// Where in the command it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum At {
    /// Nothing asked of the window yet.
    Before,
    /// The window has its size, and the page does not know it yet.
    After,
    /// Nowhere: `stretch_window` answers with an error, once, with nothing asked of the window.
    Refuse,
}

/// A test that died never lets go: from there on the app goes on by itself.
const AT_MOST: Duration = Duration::from_secs(60);

/// Where the next resize of the window waits, and since when, once it is there.
type Hold = Option<(At, Option<Instant>)>;
static HOLD: Mutex<Hold> = Mutex::new(None);

fn hold() -> MutexGuard<'static, Hold> {
    HOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Holds the next resize of the window; `None` lets go.
pub fn set(at: Option<At>) {
    *hold() = at.map(|at| (at, None));
}

/// One is waiting.
pub fn held() -> bool {
    hold().is_some_and(|(_, since)| since.is_some())
}

/// Is this `stretch_window` refused? Once: the next one is not.
pub fn refused() -> bool {
    let mut hold = hold();
    let refused = matches!(*hold, Some((At::Refuse, _)));
    if refused {
        *hold = None;
    }
    refused
}

/// The refusal asked for was not given yet.
pub fn refuses() -> bool {
    matches!(*hold(), Some((At::Refuse, _)))
}

/// A resize is `at` this point `now`: does it wait?
fn waits(at: At, now: Instant) -> bool {
    let mut hold = hold();
    let Some((_, since)) = hold.as_mut().filter(|(mine, _)| *mine == at) else { return false };
    let waits = now.duration_since(*since.get_or_insert(now)) < AT_MOST;
    if !waits {
        *hold = None;
    }
    waits
}

pub async fn pause(at: At) {
    while waits(at, Instant::now()) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_waits_at_its_own_point_until_it_is_let_go_or_forgotten() {
        let now = Instant::now();
        assert!(!waits(At::Before, now));
        set(Some(At::After));
        assert!(!waits(At::Before, now));
        assert!(!held());
        assert!(waits(At::After, now));
        assert!(held());
        set(None);
        assert!(!waits(At::After, now));
        assert!(!held());
        // Never let go: it ends by itself, for the resizes after it too.
        set(Some(At::After));
        assert!(waits(At::After, now));
        assert!(waits(At::After, now + AT_MOST / 2));
        assert!(!waits(At::After, now + AT_MOST));
        assert!(!held());
        assert!(!waits(At::After, now));
        // A refusal holds nothing, and is given once.
        assert!(!refused());
        set(Some(At::Refuse));
        assert!(refuses());
        assert!(!waits(At::Before, now) && !waits(At::After, now) && !held());
        assert!(refused());
        assert!(!refuses() && !refused());
    }
}
