//! Wires the core (now-playing source, resolver, playback hub) into the Tauri app.
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::artwork::ItunesArtwork;
use linea_core::lyrics::{LrclibProvider, LyricsCache, NetEaseProvider, Resolver};
#[cfg(feature = "control")]
use linea_core::playback::FakeSource;
use linea_core::playback::{AppState, PlaybackHub, SourceRouter};
use tauri::{AppHandle, Emitter, Manager};

pub const STATE_EVENT: &str = "linea://state";
const TICK: Duration = Duration::from_millis(250);

/// Shared app objects: the hub follows the router, which picks the clock owner (spec 4.2):
/// the fake source while it has a track (control builds only), otherwise the platform source.
pub struct AppContext {
    pub hub: PlaybackHub,
    /// The UI's transport and the control CLI act through it.
    pub router: Arc<SourceRouter>,
    /// Driven only by the control CLI.
    #[cfg(feature = "control")]
    pub fake: Arc<FakeSource>,
}

impl AppContext {
    pub fn new() -> Self {
        let resolver = Resolver::new(
            Arc::new(LrclibProvider::default()),
            Arc::new(NetEaseProvider::default()),
            LyricsCache::open(LyricsCache::default_dir()),
        );
        #[cfg(feature = "control")]
        let fake = Arc::new(FakeSource::default());
        #[cfg(feature = "control")]
        let router = Arc::new(SourceRouter::new(Some(fake.clone()), linea_media::system_source()));
        #[cfg(not(feature = "control"))]
        let router = Arc::new(SourceRouter::new(None, linea_media::system_source()));
        Self {
            hub: PlaybackHub::with_artwork(router.clone(), Arc::new(resolver), Arc::new(ItunesArtwork::default())),
            router,
            #[cfg(feature = "control")]
            fake,
        }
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
