//! How the app opens: `main` is born hidden (`tauri.conf.json`) and is shown once, with its first screen decided and
//! at that screen's size. This is the one place that says when the first screen can be decided ([`decided`]); the page
//! asks for it ([`first_state`]), gives the window its size and says it is ready ([`window_ready`]), and
//! `player::window::open_main` shows it. Nothing here waits for a timer or a frame of the page: a hidden one may have
//! neither.
use std::time::Duration;

use linea_core::playback::AppState;
use tauri::{AppHandle, Manager};

use crate::app_state::{now_ms, AppContext};

/// How long the system's player reader has for its first answer; with none by then, nothing is playing. It answers in
/// tens of ms (measured, MediaRemote: 16 to 39 ms).
const SOURCE_WITHIN: Duration = Duration::from_millis(1_000);
/// How long the whole decision may take. A lookup of lyrics ends within `PROVIDER_BUDGET` (2.8 s) of the track, and
/// what it finds decides the size: this only ends a wait that went wrong.
const DECIDED_WITHIN: Duration = Duration::from_millis(4_000);
/// A page that never says it is ready (it did not load, or failed) leaves the window hidden no longer than this.
const SHOW_WITHIN: Duration = Duration::from_secs(10);
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// What is known of the first screen.
#[derive(Debug, Clone, Copy)]
struct Known {
    /// The YouTube mode was asked for: it is the screen, whatever plays.
    youtube: bool,
    /// The system's players were read once.
    source: bool,
    /// The window opens as the locked bar, which has one size with or without lyrics.
    bar: bool,
    /// Whether there are lyrics (nothing playing has none to wait for).
    lyrics: bool,
}

fn decided(known: Known, elapsed: Duration) -> bool {
    known.youtube || elapsed >= DECIDED_WITHIN || ((known.source || elapsed >= SOURCE_WITHIN) && (known.bar || known.lyrics))
}

/// The state the first screen is decided from, once it can be. No track before it in the app's life: none of the wait
/// between two tracks (`COMPACT_DEBOUNCE_MS`, `src/lib/autoCompact.ts`) applies.
#[tauri::command]
pub async fn first_state(app: AppHandle) -> AppState {
    let context = app.state::<AppContext>();
    let bar = crate::settings::get_settings().dock_locked;
    loop {
        // Read before the state: an answer that comes between the two is only seen at the next look.
        let source = context.answered();
        let state = context.hub.tick(now_ms()).await;
        let known = Known { youtube: state.player.as_ref().is_some_and(|player| player.shown), source, bar, lyrics: context.hub.lyrics_foreseen() };
        let elapsed = context.started.elapsed();
        if decided(known, elapsed) {
            tracing::info!(at_ms = elapsed.as_millis() as u64, ?known, "first screen decided");
            return state;
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// The page has its first screen, and the window that screen's size.
#[tauri::command]
pub fn window_ready(app: AppHandle) {
    crate::player::window::open_main(&app);
}

/// Shows the window after [`SHOW_WITHIN`] when the page never said it was ready.
pub fn show_anyway(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SHOW_WITHIN).await;
        if crate::player::window::open_main(&app) {
            tracing::warn!("the page did not say it was ready in {SHOW_WITHIN:?}: the window opens as it is");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: Known = Known { youtube: false, source: false, bar: false, lyrics: true };

    #[test]
    fn nothing_playing_is_the_sources_word_or_its_limits() {
        assert!(!decided(NOTHING, Duration::ZERO), "no track only means the source has not answered");
        assert!(decided(Known { source: true, ..NOTHING }, Duration::ZERO));
        assert!(!decided(NOTHING, SOURCE_WITHIN - Duration::from_millis(1)));
        assert!(decided(NOTHING, SOURCE_WITHIN));
    }

    #[test]
    fn a_track_waits_for_its_lyrics_but_in_the_bar() {
        let playing = Known { source: true, lyrics: false, ..NOTHING };
        assert!(!decided(playing, SOURCE_WITHIN), "their absence is another size");
        assert!(decided(Known { lyrics: true, ..playing }, Duration::ZERO));
        assert!(decided(Known { bar: true, ..playing }, Duration::ZERO));
        assert!(decided(playing, DECIDED_WITHIN));
    }

    #[test]
    fn the_youtube_mode_waits_for_nothing() {
        assert!(decided(Known { youtube: true, source: false, bar: false, lyrics: false }, Duration::ZERO));
    }

    /// Each limit holds the ones inside it: a lookup in time never opens on an unknown, and the page has its turn.
    #[test]
    fn the_limits_nest() {
        assert!(SOURCE_WITHIN + linea_core::lyrics::PROVIDER_BUDGET < DECIDED_WITHIN);
        assert!(DECIDED_WITHIN < SHOW_WITHIN);
    }
}
