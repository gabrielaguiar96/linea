//! Wires the core (now-playing source, resolver, playback hub) into the Tauri app.
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::lyrics::{LrclibProvider, LyricsCache, NetEaseProvider, Resolver};
use linea_core::playback::{AppState, FakeSource, PlaybackHub, SourceRouter};
use tauri::{AppHandle, Emitter, Manager};

pub const STATE_EVENT: &str = "linea://state";
const TICK: Duration = Duration::from_millis(250);

/// Shared app objects. In this plan the only now-playing source is the fake one; the real
/// platform sources arrive with the now-playing sources plan.
pub struct AppContext {
    pub hub: PlaybackHub,
    /// The clock owner (spec 4.2); the control CLI acts through it.
    #[cfg_attr(not(feature = "control"), allow(dead_code))]
    pub router: Arc<SourceRouter>,
    /// Driven only by the control CLI (`control` feature).
    #[cfg_attr(not(feature = "control"), allow(dead_code))]
    pub fake: Arc<FakeSource>,
}

impl AppContext {
    pub fn new() -> Self {
        let fake = Arc::new(FakeSource::default());
        let resolver = Resolver::new(
            Arc::new(LrclibProvider::default()),
            Arc::new(NetEaseProvider::default()),
            LyricsCache::open(LyricsCache::default_dir()),
        );
        let router = Arc::new(SourceRouter::new(Some(fake.clone()), None));
        Self { hub: PlaybackHub::new(router.clone(), Arc::new(resolver)), router, fake }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[tauri::command]
pub fn get_state(context: tauri::State<'_, AppContext>) -> AppState {
    context.hub.state(now_ms())
}

/// 4 Hz: detect track changes, resolve lyrics, and push the state to the UI.
pub fn start_ticker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let hub = app.state::<AppContext>().hub.clone();
        loop {
            let state = hub.tick(now_ms()).await;
            let _ = app.emit(STATE_EVENT, &state);
            tokio::time::sleep(TICK).await;
        }
    });
}
