//! Wires the core (now-playing source, resolver, playback hub, audio sync) into the Tauri app.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use linea_core::artwork::ItunesArtwork;
use linea_core::lyrics::{LrclibProvider, LyricsCache, NetEaseProvider, Resolver};
#[cfg(feature = "control")]
use linea_core::playback::FakeSource;
use linea_core::playback::{AppState, PlaybackHub, SourceRouter, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus};
use linea_sync::align::LyricLine as SyncLine;
use linea_sync::asr::{OnDemandServer, Transcriber};
use linea_sync::fetch::{AudioFetcher, OnDemandYtDlp};
use linea_sync::session::{self, SyncRequest, SyncUpdate};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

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
        let sync = Arc::new(AudioSync::on_demand(linea_core::cache_root()));
        Self {
            hub: PlaybackHub::with_sync(router.clone(), Arc::new(resolver), Some(Arc::new(ItunesArtwork::default())), sync),
            router,
            #[cfg(feature = "control")]
            fake,
        }
    }
}

/// The hub's audio sync: one `linea_sync::session` per track, with one speech server and one
/// yt-dlp for the app's whole life.
struct AudioSync {
    fetcher: Arc<dyn AudioFetcher>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
}

impl AudioSync {
    /// Starts nothing: the first session that needs yt-dlp or the speech server starts it (the
    /// model is a first-use download, and the server holds GB of RAM).
    fn on_demand(cache: PathBuf) -> Self {
        Self { fetcher: Arc::new(OnDemandYtDlp::new(cache.clone())), asr: Arc::new(OnDemandServer::new(cache.clone())), cache }
    }
}

impl SyncProvider for AudioSync {
    fn start(&self, request: SyncRequestCore, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> mpsc::Receiver<SyncEvent> {
        let lines = request.lines.into_iter().map(|line| SyncLine { id: line.id, text: line.text, timestamp_ms: line.timestamp_ms }).collect();
        let request = SyncRequest { source: request.source, title: request.title, artist: request.artist, duration_ms: request.duration_ms, lines };
        let mut updates = session::run(request, playhead, self.fetcher.clone(), self.asr.clone(), self.cache.clone());
        let (tx, rx) = mpsc::channel(16);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    // The hub dropped the receiver: dropping `updates` stops the session.
                    () = tx.closed() => return,
                    update = updates.recv() => {
                        let Some(update) = update else { return };
                        if tx.send(sync_event(update)).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        rx
    }
}

fn sync_event(update: SyncUpdate) -> SyncEvent {
    match update {
        SyncUpdate::Times(times) => SyncEvent::Times(times),
        SyncUpdate::Status(status) => SyncEvent::Status(match status {
            session::SyncStatus::FindingAudio => SyncStatus::FindingAudio,
            session::SyncStatus::Preparing { percent } => SyncStatus::Preparing { percent },
            session::SyncStatus::Transcribing => SyncStatus::Transcribing,
            session::SyncStatus::Corrected => SyncStatus::Corrected,
            session::SyncStatus::Unavailable { reason } => SyncStatus::Unavailable { reason },
        }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::types::LyricLine;
    use linea_sync::align::Word;
    use linea_sync::asr::AsrError;
    use linea_sync::fetch::{FetchError, SourceKind};
    use std::path::Path;
    use tokio::sync::oneshot;

    /// A search that never ends; `dropped` fires when the session drops it.
    struct EndlessSearch {
        dropped: std::sync::Mutex<Option<oneshot::Sender<()>>>,
    }

    struct OnDrop(Option<oneshot::Sender<()>>);
    impl Drop for OnDrop {
        fn drop(&mut self) {
            if let Some(tx) = self.0.take() {
                let _ = tx.send(());
            }
        }
    }

    #[async_trait::async_trait]
    impl AudioFetcher for EndlessSearch {
        async fn find(&self, _: SourceKind, _: &str, _: &str, _: u64) -> Result<Option<String>, FetchError> {
            let _guard = OnDrop(self.dropped.lock().unwrap().take());
            std::future::pending().await
        }
        async fn download(&self, _: &str, _: &Path) -> Result<PathBuf, FetchError> {
            unreachable!("the search never ends")
        }
    }

    struct NoSpeech;
    #[async_trait::async_trait]
    impl Transcriber for NoSpeech {
        async fn transcribe(&self, _: Vec<u8>, _: &str) -> Result<Vec<Word>, AsrError> {
            unreachable!("nothing is downloaded")
        }
    }

    fn line(i: usize, text: &str) -> LyricLine {
        LyricLine { id: format!("l{i}"), text: text.into(), timestamp_ms: Some(10_000 * i as u64), is_instrumental: false, words: vec![] }
    }

    #[tokio::test]
    async fn the_hub_dropping_the_receiver_stops_the_session() {
        let cache = tempfile::tempdir().unwrap();
        let (dropped_tx, dropped) = oneshot::channel();
        let sync = AudioSync {
            fetcher: Arc::new(EndlessSearch { dropped: std::sync::Mutex::new(Some(dropped_tx)) }),
            asr: Arc::new(NoSpeech),
            cache: cache.path().to_path_buf(),
        };
        let request = SyncRequestCore {
            source: "mpris:chromium".into(),
            title: "the cure".into(),
            artist: "Olivia Rodrigo".into(),
            duration_ms: 214_000,
            lines: vec![
                line(0, "I keep on running through the middle of the night"),
                line(1, "and every time I call your name you never answer me"),
                line(2, "so tell me what to do when the morning comes again"),
            ],
        };
        let mut rx = sync.start(request, Arc::new(|| Some(0)));
        let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.expect("a status in 5 s");
        assert_eq!(first, Some(SyncEvent::Status(SyncStatus::FindingAudio)));
        drop(rx);
        tokio::time::timeout(Duration::from_secs(5), dropped).await.expect("the session stopped in 5 s").unwrap();
    }

    #[test]
    fn every_status_keeps_its_json() {
        let statuses = [
            session::SyncStatus::FindingAudio,
            session::SyncStatus::Preparing { percent: 40 },
            session::SyncStatus::Transcribing,
            session::SyncStatus::Corrected,
            session::SyncStatus::Unavailable { reason: "no-equivalent".into() },
        ];
        for status in statuses {
            let wire = serde_json::to_value(&status).unwrap();
            let SyncEvent::Status(mirrored) = sync_event(SyncUpdate::Status(status)) else { panic!("a status stays a status") };
            assert_eq!(serde_json::to_value(&mirrored).unwrap(), wire);
        }
        assert_eq!(sync_event(SyncUpdate::Times(vec![Some(1), None])), SyncEvent::Times(vec![Some(1), None]));
    }
}
