//! `linea-ctl hold`: the app's next `resize_window` waits, before it touches the window or before it answers, as on a
//! slow machine. The e2e of the YouTube mode's window put the person's next gesture in that gap. It is in the app,
//! not in the page: the page reaches the app by `fetch` or by `postMessage` (all of Windows, and anywhere once a
//! `fetch` failed), and patching one of them holds nothing on the other.
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::Deserialize;

/// Where in `resize_window` it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum At {
    /// Nothing asked of the window yet.
    Before,
    /// The window has its size, and the page does not know it yet.
    After,
}

/// Where the next `resize_window` waits, and whether it got there.
static HOLD: Mutex<Option<(At, bool)>> = Mutex::new(None);

fn hold() -> MutexGuard<'static, Option<(At, bool)>> {
    HOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Holds the next `resize_window`; `None` lets go.
pub fn set(at: Option<At>) {
    *hold() = at.map(|at| (at, false));
}

/// `resize_window` is waiting.
pub fn held() -> bool {
    hold().is_some_and(|(_, held)| held)
}

/// `resize_window` is `at` this point: does it wait?
fn waits(at: At) -> bool {
    match hold().as_mut() {
        Some((mine, held)) if *mine == at => {
            *held = true;
            true
        }
        _ => false,
    }
}

pub async fn pause(at: At) {
    while waits(at) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_waits_at_its_own_point_until_it_is_let_go() {
        assert!(!waits(At::Before));
        set(Some(At::After));
        assert!(!waits(At::Before));
        assert!(!held());
        assert!(waits(At::After));
        assert!(held());
        set(None);
        assert!(!waits(At::After));
        assert!(!held());
    }
}
