//! Wires the core (now-playing source, resolver, playback hub, audio sync) into the Tauri app.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use linea_core::artwork::ItunesArtwork;
use linea_core::lyrics::{LrclibProvider, LyricsCache, NetEaseProvider, Resolver};
#[cfg(feature = "control")]
use crate::control::local_audio::{sync_fetcher, AudioSlot};
#[cfg(feature = "control")]
use linea_core::playback::FakeSource;
use linea_core::playback::{AppState, PlaybackHub, SourceRouter, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus};
use linea_sync::align::LyricLine as SyncLine;
use linea_sync::asr::{OnDemandServer, Transcriber};
use linea_sync::fetch::AudioFetcher;
#[cfg(not(feature = "control"))]
use linea_sync::fetch::OnDemandYtDlp;
use linea_sync::session::{self, SyncRequest, SyncUpdate};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

pub const STATE_EVENT: &str = "linea://state";
const TICK: Duration = Duration::from_millis(250);

/// Shared app objects: the hub follows the router, which picks the clock owner by its one rule
/// (spec 4.2, `SourceRouter`): the fake source (control builds only), Linea's YouTube player (wired
/// in plan 5, Task 5; none yet) and the platform source.
pub struct AppContext {
    pub hub: PlaybackHub,
    /// The UI's transport and the control CLI act through it.
    pub router: Arc<SourceRouter>,
    /// Driven only by the control CLI.
    #[cfg(feature = "control")]
    pub fake: Arc<FakeSource>,
    /// The audio the sync uses with `LINEA_SYNC_OFFLINE=1`; set by the control CLI (`fake --audio`).
    #[cfg(feature = "control")]
    pub sync_audio: AudioSlot,
}

impl AppContext {
    pub fn new() -> Self {
        #[cfg(feature = "control")]
        let (lrclib, netease) = {
            use linea_core::lyrics::{lrclib::LRCLIB_BASE_URL, netease::NETEASE_BASE_URL};
            let env = |name: &str| std::env::var(name).ok();
            (
                LrclibProvider::with_base_url(provider_base_url(env("LINEA_LRCLIB_URL").as_deref(), LRCLIB_BASE_URL)),
                NetEaseProvider::with_base_url(provider_base_url(env("LINEA_NETEASE_URL").as_deref(), NETEASE_BASE_URL)),
            )
        };
        #[cfg(not(feature = "control"))]
        let (lrclib, netease) = (LrclibProvider::default(), NetEaseProvider::default());
        let resolver = Resolver::new(
            Arc::new(lrclib),
            Arc::new(netease),
            LyricsCache::open(LyricsCache::default_dir()),
        );
        #[cfg(feature = "control")]
        let fake = Arc::new(FakeSource::default());
        #[cfg(feature = "control")]
        let router = Arc::new(SourceRouter::new(Some(fake.clone()), None, linea_media::system_source()));
        #[cfg(not(feature = "control"))]
        let router = Arc::new(SourceRouter::new(None, None, linea_media::system_source()));
        let cache = linea_core::cache_root();
        #[cfg(feature = "control")]
        let sync_audio = AudioSlot::default();
        #[cfg(feature = "control")]
        let fetcher = sync_fetcher(std::env::var("LINEA_SYNC_OFFLINE").ok().as_deref(), cache.clone(), sync_audio.clone());
        #[cfg(not(feature = "control"))]
        let fetcher: Arc<dyn AudioFetcher> = Arc::new(OnDemandYtDlp::new(cache.clone()));
        let sync = Arc::new(AudioSync::new(fetcher, cache));
        Self {
            hub: PlaybackHub::with_sync(router.clone(), Arc::new(resolver), Some(Arc::new(ItunesArtwork::default())), sync),
            router,
            #[cfg(feature = "control")]
            fake,
            #[cfg(feature = "control")]
            sync_audio,
        }
    }
}

/// `LINEA_LRCLIB_URL` and `LINEA_NETEASE_URL` (control builds only; release builds always use the
/// real services): a non-empty value is that provider's base URL, without a trailing `/`; unset or
/// empty is `default`. Tests point them at a local fake (`tests/media/lrclib-fake.ts`).
#[cfg(feature = "control")]
fn provider_base_url(env: Option<&str>, default: &str) -> String {
    match env.map(|url| url.trim_end_matches('/')) {
        Some(url) if !url.is_empty() => url.to_string(),
        _ => default.to_string(),
    }
}

/// The hub's audio sync: one `linea_sync::session` per track, with one speech server and one
/// audio fetcher for the app's whole life.
struct AudioSync {
    fetcher: Arc<dyn AudioFetcher>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
}

impl AudioSync {
    /// Starts nothing: the first session that needs the speech server starts it (the model is a
    /// first-use download, and the server holds GB of RAM), and the same holds for yt-dlp.
    fn new(fetcher: Arc<dyn AudioFetcher>, cache: PathBuf) -> Self {
        Self { fetcher, asr: Arc::new(OnDemandServer::new(cache.clone())), cache }
    }
}

impl SyncProvider for AudioSync {
    fn start(&self, request: SyncRequestCore, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> mpsc::Receiver<SyncEvent> {
        let lines = request.lines.into_iter().map(|line| SyncLine { id: line.id, text: line.text, timestamp_ms: line.timestamp_ms }).collect();
        let request = SyncRequest {
            source: request.source,
            title: request.title,
            artist: request.artist,
            duration_ms: request.duration_ms,
            lines,
            video_id: request.video_id,
        };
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

/// The wall clock the hub's positions are read with (`linea_core::playback::now_ms`).
pub use linea_core::playback::now_ms;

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

    /// A search that never ends, and no audio for any known video; `dropped` fires when the session
    /// drops the search.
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
        fn known(&self, _: &str) -> Result<Option<String>, FetchError> {
            Ok(None)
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

    /// English lyrics (a language of the model), for "the cure".
    fn request() -> SyncRequestCore {
        SyncRequestCore {
            source: "mpris:chromium".into(),
            title: "the cure".into(),
            artist: "Olivia Rodrigo".into(),
            duration_ms: 214_000,
            lines: vec![
                line(0, "I keep on running through the middle of the night"),
                line(1, "and every time I call your name you never answer me"),
                line(2, "so tell me what to do when the morning comes again"),
            ],
            video_id: None,
        }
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
        let mut rx = sync.start(request(), Arc::new(|| Some(0)));
        let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.expect("a status in 5 s");
        assert_eq!(first, Some(SyncEvent::Status(SyncStatus::FindingAudio)));
        drop(rx);
        tokio::time::timeout(Duration::from_secs(5), dropped).await.expect("the session stopped in 5 s").unwrap();
    }

    /// Every event of a session that must end within 10 s.
    async fn all_events(mut rx: mpsc::Receiver<SyncEvent>) -> Vec<SyncEvent> {
        let mut events = Vec::new();
        let ended = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(event) = rx.recv().await {
                events.push(event);
            }
        })
        .await;
        assert!(ended.is_ok(), "the session ended in 10 s: {events:?}");
        events
    }

    fn no_equivalent() -> Vec<SyncEvent> {
        vec![SyncEvent::Status(SyncStatus::FindingAudio), SyncEvent::Status(SyncStatus::Unavailable { reason: "no-equivalent".into() })]
    }

    /// The track's video id reaches the session, which then asks for that video's audio and never
    /// searches: with the search hanging forever, only the id ends the session at once.
    #[tokio::test]
    async fn the_adapter_passes_the_video_id_to_the_session() {
        let cache = tempfile::tempdir().unwrap();
        let (dropped_tx, _dropped) = oneshot::channel();
        let sync = AudioSync {
            fetcher: Arc::new(EndlessSearch { dropped: std::sync::Mutex::new(Some(dropped_tx)) }),
            asr: Arc::new(NoSpeech),
            cache: cache.path().to_path_buf(),
        };
        let rx = sync.start(SyncRequestCore { video_id: Some("OA2YUsJyQI0".into()), ..request() }, Arc::new(|| Some(0)));
        assert_eq!(all_events(rx).await, no_equivalent());
    }

    /// Offline, a track with a video id is synced only from audio given for that video: with none,
    /// or with another video's, the session ends in `no-equivalent`.
    #[cfg(feature = "control")]
    #[tokio::test]
    async fn a_known_video_without_local_audio_is_no_equivalent() {
        use crate::control::local_audio::{AudioSlot, GivenAudio, LocalAudio};
        let other_video = GivenAudio::for_video(PathBuf::from("/fixtures/sync-fixture.m4a"), "lineasyncfx");
        for given in [None, other_video] {
            let cache = tempfile::tempdir().unwrap();
            let slot = AudioSlot::default();
            *slot.lock().unwrap() = given.clone();
            let sync = AudioSync { fetcher: Arc::new(LocalAudio::new(slot)), asr: Arc::new(NoSpeech), cache: cache.path().to_path_buf() };
            let rx = sync.start(SyncRequestCore { video_id: Some("OA2YUsJyQI0".into()), ..request() }, Arc::new(|| Some(0)));
            assert_eq!(all_events(rx).await, no_equivalent(), "{given:?}");
        }
    }

    /// With `LINEA_SYNC_OFFLINE=1` and no audio given, a session ends in `no-equivalent` without
    /// running yt-dlp: a fake one in `<cache>/bin` would leave a mark.
    #[cfg(all(unix, feature = "control"))]
    #[tokio::test]
    async fn the_offline_sync_never_runs_ytdlp() {
        use crate::control::local_audio::{AudioSlot, LocalAudio};
        use std::os::unix::fs::PermissionsExt;
        let cache = tempfile::tempdir().unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let mark = cache.path().join("ran");
        std::fs::write(bin.join("yt-dlp"), format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(bin.join("yt-dlp"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let sync = AudioSync { fetcher: Arc::new(LocalAudio::new(AudioSlot::default())), asr: Arc::new(NoSpeech), cache: cache.path().to_path_buf() };
        let mut rx = sync.start(request(), Arc::new(|| Some(0)));
        let mut events = Vec::new();
        let ended = tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(event) = rx.recv().await {
                events.push(event);
            }
        })
        .await;
        assert!(ended.is_ok(), "the session ended in 10 s: {events:?}");
        assert_eq!(
            events,
            vec![
                SyncEvent::Status(SyncStatus::FindingAudio),
                SyncEvent::Status(SyncStatus::Unavailable { reason: "no-equivalent".into() })
            ]
        );
        assert!(!mark.exists(), "yt-dlp never ran");
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_provider_url_comes_from_its_variable_only_when_set() {
        use linea_core::lyrics::{lrclib::LRCLIB_BASE_URL, netease::NETEASE_BASE_URL};
        for default in [LRCLIB_BASE_URL, NETEASE_BASE_URL] {
            assert_eq!(provider_base_url(None, default), default);
            assert_eq!(provider_base_url(Some(""), default), default);
            assert_eq!(provider_base_url(Some("http://127.0.0.1:47910"), default), "http://127.0.0.1:47910");
            assert_eq!(provider_base_url(Some("http://127.0.0.1:47910/"), default), "http://127.0.0.1:47910");
        }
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
