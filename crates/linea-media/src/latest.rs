use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::playback::NowPlaying;

use crate::choose::choose;
use crate::own::{is_own_session, OwnIdentity};
use crate::presence::QUIET_LIMIT_MS;

/// How long a track survives its player going blank: a track change often blanks the title for
/// a few hundred ms, and that must not reset the lyrics.
pub const EMPTY_GRACE_MS: u64 = 1_000;

#[derive(Default)]
struct State {
    current: Option<NowPlaying>,
    /// When the current track's player went blank (or the source stopped answering); the track is
    /// held for `hold_ms` from then.
    blank_since: Option<u64>,
    hold_ms: u64,
    /// The hold is of a track the system said is not there any more, and not of a source that does not answer.
    named_none: bool,
    /// What replaces the held track once the grace runs out (a paused player, or nothing).
    after_grace: Option<NowPlaying>,
    failing: bool,
    /// A read came, with or without a track; one that failed is no answer.
    answered: bool,
}

impl State {
    /// Hold the current track from `now_ms` (or from the start of a hold already running) for
    /// `hold_ms`, then give it up for `replacement`. A hold already running takes the shorter of
    /// the two lengths: a long hold of a source that went quiet ends as soon as the source names
    /// a paused player instead (the 1 s of `owner_blanked`), counted from the start of the hold.
    fn hold(&mut self, replacement: Option<NowPlaying>, now_ms: u64, hold_ms: u64) {
        if self.blank_since.is_none() {
            tracing::info!(source = ?self.current.as_ref().map(|np| &np.source), hold_ms, "media track blank: held for the grace");
            self.hold_ms = hold_ms;
        }
        self.hold_ms = self.hold_ms.min(hold_ms);
        let since = *self.blank_since.get_or_insert(now_ms);
        self.after_grace = replacement;
        if now_ms.saturating_sub(since) > self.hold_ms {
            tracing::info!(blank_ms = now_ms.saturating_sub(since), "media track blank past the grace: given up");
            self.settle(self.after_grace.clone());
        }
    }

    fn settle(&mut self, current: Option<NowPlaying>) {
        self.current = current;
        self.blank_since = None;
        self.after_grace = None;
        self.named_none = false;
    }
}

/// The owner went blank while playing, and the only other candidate is a paused player: hold the
/// owner for the grace instead of jumping to that player for a few hundred ms.
fn owner_blanked(current: Option<&NowPlaying>, chosen: &NowPlaying) -> bool {
    current.is_some_and(|owner| owner.playing && owner.source != chosen.source && !chosen.playing)
}

/// The latest track one platform reader saw. Cheap to clone; `current()` only reads memory.
/// Linea's own webview session is never kept (`own`).
#[derive(Clone)]
pub struct Latest {
    state: Arc<Mutex<State>>,
    own: OwnIdentity,
    /// The source lists nothing and reports only changes (the Mac's MediaRemote): a blank is held
    /// paused for `QUIET_LIMIT_MS` instead of `EMPTY_GRACE_MS` (`event_driven`).
    event_driven: bool,
}

impl Latest {
    /// A cache that filters the own session by `own` (tests use any OS's rule).
    pub fn with_own(own: OwnIdentity) -> Self {
        Self { state: Arc::default(), own, event_driven: false }
    }

    /// The cache of a source that lists no players and reports only changes (the Mac's
    /// MediaRemote). The polled readers own a player's presence by the system's listing
    /// (`presence.rs`); this one has no listing, so the cache owns it, with one rule:
    /// - a blink (an empty report while the app that owned the track still runs) holds the track,
    ///   paused where its clock was, for `QUIET_LIMIT_MS`;
    ///   the same track coming back keeps its epoch, another track replaces it at once, and past
    ///   the limit it is given up. A player that quit is [`Latest::gone`]: no hold (the rule that
    ///   tells the two apart is `mediaremote::blank`);
    /// - the source not answering ([`Latest::unanswered`]: the adapter stopped and is being
    ///   restarted) holds the track as it was, its clock running, for `QUIET_LIMIT_MS`, then gives
    ///   it up; the restarted adapter's first report settles it.
    ///
    /// A seek's re-read (`refresh_if_newer`) is refused while a track is held.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn event_driven(own: OwnIdentity) -> Self {
        Self { state: Arc::default(), own, event_driven: true }
    }

    /// The rule that tells Linea's own session apart.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn own(&self) -> &OwnIdentity {
        &self.own
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Record one read of every session the system reports, at `now_ms`.
    pub fn update(&self, read: Result<Vec<NowPlaying>, String>, now_ms: u64) {
        let mut state = self.lock();
        let (sessions, only_own) = match read {
            Ok(mut sessions) => {
                state.failing = false;
                state.answered = true;
                // Linea's own webview is never a candidate: gone before the choice, it is just absent.
                let reported = sessions.len();
                sessions.retain(|np| !is_own_session(np, &self.own));
                let only_own = reported > 0 && sessions.is_empty();
                (sessions, only_own)
            }
            Err(error) => {
                if !state.failing {
                    tracing::warn!(%error, "media source read failed");
                }
                state.failing = true;
                state.settle(None);
                return;
            }
        };
        let owner = state.current.as_ref().map(|np| np.source.clone());
        match choose(sessions, owner.as_deref()) {
            Some(chosen) if owner_blanked(state.current.as_ref(), &chosen) => {
                state.hold(Some(chosen), now_ms, EMPTY_GRACE_MS);
                state.named_none = state.blank_since.is_some();
            }
            Some(chosen) => state.settle(Some(chosen)),
            None if state.current.is_some() && self.event_driven => {
                if state.current.as_ref().is_some_and(|np| np.playing) {
                    state.current = state.current.take().map(|np| NowPlaying { position_ms: np.position_now(now_ms), position_at_ms: now_ms, playing: false, ..np });
                }
                // A report of Linea's own session alone is no news of the other apps: a hold already
                // running keeps what replaces the track after it. A report with no track is news.
                let replacement = state.after_grace.take().filter(|_| only_own);
                state.hold(replacement, now_ms, QUIET_LIMIT_MS);
                state.named_none = state.blank_since.is_some() && (state.named_none || !only_own);
            }
            None if state.current.is_some() => {
                state.hold(None, now_ms, EMPTY_GRACE_MS);
                state.named_none = state.blank_since.is_some();
            }
            None => {}
        }
    }

    /// The player that owned the track is gone (the Mac: a report with no track after the owner's
    /// process quit): the track goes at once, held for nothing.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn gone(&self) {
        let mut state = self.lock();
        state.answered = true;
        if state.current.is_some() {
            tracing::info!(source = ?state.current.as_ref().map(|np| &np.source), "media player gone: its track goes at once");
        }
        state.settle(None);
    }

    /// The browser's page that had the track says it is gone: the hold of a track the system no longer names ends now, for what
    /// replaces it. A track the system still names stays, and so does one held for a source that does not answer. Whether one
    /// went.
    pub(crate) fn release(&self) -> bool {
        let mut state = self.lock();
        let goes = state.named_none && state.blank_since.is_some();
        if goes {
            tracing::info!(source = ?state.current.as_ref().map(|np| &np.source), "the page of a held track is gone: given up");
            let replacement = state.after_grace.take();
            state.settle(replacement);
        }
        goes
    }

    /// The source did not answer at `now_ms` (the Mac's adapter stopped): its track is held as it
    /// was, its clock running, for `QUIET_LIMIT_MS` (see [`Latest::event_driven`]). No answer is no
    /// news: a hold already running keeps what replaces the track after it (the paused player of
    /// `owner_blanked`) and its shorter length.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn unanswered(&self, now_ms: u64) {
        let mut state = self.lock();
        if state.current.is_some() {
            let replacement = state.after_grace.take();
            state.hold(replacement, now_ms, QUIET_LIMIT_MS);
        }
    }

    /// Replace the cached track with a fresher report of the same track (a re-read after a seek).
    /// Never brings back a cleared or blanked track, never rewinds. `true` when it took it.
    pub fn refresh_if_newer(&self, fresh: NowPlaying) -> bool {
        if is_own_session(&fresh, &self.own) {
            return false;
        }
        let mut state = self.lock();
        let takes = state.blank_since.is_none()
            && state.current.as_ref().is_some_and(|cached| {
                cached.source == fresh.source
                    && cached.title == fresh.title
                    && cached.artist == fresh.artist
                    && fresh.position_at_ms > cached.position_at_ms
            });
        if takes {
            state.current = Some(fresh);
        }
        takes
    }

    /// The system said what plays, or that nothing does, at least once.
    pub fn answered(&self) -> bool {
        self.lock().answered
    }

    /// The track at `now_ms`: a held track gives way once its grace runs out, even if no new
    /// report arrives (event-driven readers send one blank report and then nothing).
    pub fn current_at(&self, now_ms: u64) -> Option<NowPlaying> {
        let mut state = self.lock();
        let hold_ms = state.hold_ms;
        if let Some(since) = state.blank_since.filter(|since| now_ms.saturating_sub(*since) > hold_ms) {
            tracing::info!(blank_ms = now_ms.saturating_sub(since), "media track blank past the grace: given up");
            let replacement = state.after_grace.clone();
            state.settle(replacement);
        }
        state.current.clone()
    }

    pub fn current(&self) -> Option<NowPlaying> {
        self.current_at(now_ms())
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
