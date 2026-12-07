use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::playback::NowPlaying;

use crate::choose::choose;

/// How long a track survives the player reporting no metadata: a track change often blanks
/// the title for a few hundred ms, and that must not reset the lyrics.
pub const EMPTY_GRACE_MS: u64 = 1_000;

#[derive(Default)]
struct State {
    current: Option<NowPlaying>,
    empty_since: Option<u64>,
    failing: bool,
}

/// The latest track one platform reader saw. Cheap to clone; `current()` only reads memory.
#[derive(Clone, Default)]
pub struct Latest {
    state: Arc<Mutex<State>>,
}

impl Latest {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Record one read of every session the system reports, at `now_ms`.
    pub fn update(&self, read: Result<Vec<NowPlaying>, String>, now_ms: u64) {
        let mut state = self.lock();
        let sessions = match read {
            Ok(sessions) => {
                state.failing = false;
                sessions
            }
            Err(error) => {
                if !state.failing {
                    tracing::warn!(%error, "media source read failed");
                }
                state.failing = true;
                state.current = None;
                state.empty_since = None;
                return;
            }
        };
        let owner = state.current.as_ref().map(|np| np.source.clone());
        match choose(sessions, owner.as_deref()) {
            Some(chosen) => {
                state.current = Some(chosen);
                state.empty_since = None;
            }
            None if state.current.is_some() => {
                let since = *state.empty_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) > EMPTY_GRACE_MS {
                    state.current = None;
                    state.empty_since = None;
                }
            }
            None => {}
        }
    }

    pub fn current(&self) -> Option<NowPlaying> {
        self.lock().current.clone()
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Stops its poller thread when dropped.
pub struct PollerHandle {
    stop: Arc<AtomicBool>,
}

impl Drop for PollerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Run `read` every `interval` on a thread named `linea-media-<name>`, feeding `latest`.
pub fn spawn_poller(
    name: &'static str,
    interval: Duration,
    latest: Latest,
    mut read: impl FnMut() -> Result<Vec<NowPlaying>, String> + Send + 'static,
) -> PollerHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let spawned = std::thread::Builder::new().name(format!("linea-media-{name}")).spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            let sessions = read();
            latest.update(sessions, now_ms());
            std::thread::sleep(interval);
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, source = name, "cannot start the media reader");
    }
    PollerHandle { stop }
}
