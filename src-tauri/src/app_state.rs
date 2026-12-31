//! Wires the core (now-playing source, resolver, playback hub, audio sync) into the Tauri app.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use linea_core::artwork::{ArtworkProvider, ItunesArtwork};
#[cfg(feature = "control")]
use linea_core::artwork::ITUNES_SEARCH_URL;
use linea_core::browser::{BrowserCell, EnrichedSource};
use linea_core::lyrics::{LrclibProvider, LyricsCache, LyricsProvider, NetEaseProvider, Resolver, YtmLyrics};
#[cfg(feature = "control")]
use crate::control::local_audio::{audio_source, sync_fetcher, video_subtitles, AudioSlot, AudioSource, CaptionSlot};
#[cfg(feature = "control")]
use linea_core::playback::FakeSource;
use linea_core::playback::{AppState, HubOptions, NowPlayingSource, PlaybackHub, SourceRouter, StateNews, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus, Told};
use linea_core::player::{PlayerCommand, Queue, YouTubePlayer};
use linea_core::youtube::{Searcher, YouTubeMusic, YouTubeVideos, YOUTUBE_BASE_URL, YOUTUBE_MUSIC_BASE_URL};
use linea_sync::align::LyricLine as SyncLine;
use linea_sync::asr::{OnDemandServer, Transcriber};
#[cfg(not(feature = "control"))]
use linea_sync::fetch::SearchedAudio;
use linea_sync::fetch::{AudioFetcher, OnDemandYtDlp, Subtitles};
use linea_sync::page::{NoPage, PageAudio, PagePart};
use linea_sync::session::{self, SyncRequest, SyncUpdate};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::attached::Strip;
use crate::aux_settings::AuxStore;
use crate::bridge::preference::PreferenceStore;
use crate::bridge::server::Served;
use crate::captions::VideoCaptions;
use crate::pictures::Pictures;
use crate::player::store;
use crate::player::window::WindowWatch;
use crate::ytmusic::home::Home;
use crate::ytmusic::{Engine, Site, Storage};

pub const STATE_EVENT: &str = "linea://state";
/// How often the state is looked at, at least: what is new is seen at once (`PlaybackHub::news`). The UI is told what changed, and
/// nothing when nothing did (`Told`). Mirrored by `STATE_TICK_MS` in `src/lib/autoCompact.ts`, whose mini-player debounce is two
/// ticks plus a margin.
const TICK: Duration = Duration::from_millis(250);

/// Shared app objects: the hub follows the router, which picks the clock owner by its one rule
/// (spec 4.2, `SourceRouter`): the fake source (control builds only), Linea's YouTube player and
/// the platform source.
pub struct AppContext {
    pub hub: PlaybackHub,
    /// What the window was last told of the hub's state.
    told: Mutex<Told>,
    /// The UI's transport and the control CLI act through it.
    pub router: Arc<SourceRouter>,
    /// Linea's own YouTube player, over the saved queue.
    pub player: Arc<YouTubePlayer>,
    /// Where that queue is written, after the player gave it.
    pub queue_file: Arc<store::QueueFile>,
    /// The player's engine: the YouTube Music page. `None` only in the unit tests, which have no app to open it in.
    pub engine: Option<Engine>,
    /// Linea's Home, which the page fills.
    pub home: Home,
    /// YouTube Music's search, in the system's language: the 🔍's (the sync has its own, `linea_sync::fetch::SearchedAudio`).
    pub youtube_music: YouTubeMusic,
    /// The covers and thumbnails the page asks for, and the next song's.
    pub pictures: Arc<Pictures>,
    /// The sync's, which the ticker lets rest (`OnDemandServer::rest`).
    speech: Arc<OnDemandServer>,
    /// What the person wants under the lyrics; changed by `aux_settings::set_aux` alone.
    pub aux: AuxStore,
    /// What the browser's extension says, and what it may ask (`crate::bridge`).
    pub bridge: Arc<Served>,
    /// The ticker's last reading of the window, shared with the paths that hide and show it.
    pub window_watch: WindowWatch,
    /// The lyrics on the browser's video.
    pub strip: Strip,
    /// Driven only by the control CLI.
    #[cfg(feature = "control")]
    pub fake: Arc<FakeSource>,
    /// The audio the sync uses with `LINEA_SYNC_OFFLINE=1`; set by the control CLI (`fake --audio`).
    #[cfg(feature = "control")]
    pub sync_audio: AudioSlot,
    /// The captions a video has with `LINEA_SYNC_OFFLINE=1`; set by the control CLI (`captions`).
    #[cfg(feature = "control")]
    pub captions: CaptionSlot,
}

/// Where the player and the searches go: YouTube's own, and in the control build the fakes its tests name.
pub struct PlayerEnds {
    /// Where the YouTube Music page is (`crate::ytmusic`).
    pub page: Site,
    /// The 🔍's base: YouTube Music's (an InnerTube endpoint, hence the variable's name).
    pub search: String,
    /// The audio sync's video search base: YouTube's (an InnerTube endpoint too).
    pub sync_search: String,
}

impl PlayerEnds {
    /// Release builds: YouTube's.
    #[cfg(not(feature = "control"))]
    fn of_process() -> std::io::Result<Self> {
        Ok(Self::youtube(Storage::of(own_config().as_deref())))
    }

    /// Control builds: `LINEA_YTMUSIC_URL`, `LINEA_INNERTUBE_URL` and, on macOS,
    /// `LINEA_YTMUSIC_STORED`, read once.
    #[cfg(feature = "control")]
    fn of_process() -> std::io::Result<Self> {
        let env = |name: &str| std::env::var(name).ok();
        let storage = Storage::of(own_config().as_deref());
        #[cfg(target_os = "macos")]
        let storage = if env("LINEA_YTMUSIC_STORED").as_deref() == Some("1") { storage.stored() } else { storage };
        Self::from_env(env("LINEA_YTMUSIC_URL").as_deref(), env("LINEA_INNERTUBE_URL").as_deref(), storage).map_err(std::io::Error::other)
    }

    #[cfg(any(test, not(feature = "control")))]
    fn youtube(storage: Storage) -> Self {
        Self { page: Site { origin: YOUTUBE_MUSIC_BASE_URL.to_string(), storage }, search: YOUTUBE_MUSIC_BASE_URL.to_string(), sync_search: YOUTUBE_BASE_URL.to_string() }
    }

    /// A non-empty `page` is where the page comes from, never with what the person's keeps. A non-empty `search` replaces
    /// both searches' base (the tests' fakes answer the 🔍; the sync searches only with `LINEA_SYNC_OFFLINE=0`, which no
    /// fake-based run sets).
    #[cfg(feature = "control")]
    pub fn from_env(page: Option<&str>, search: Option<&str>, storage: Storage) -> Result<Self, &'static str> {
        let origin = provider_base_url(page, YOUTUBE_MUSIC_BASE_URL);
        if origin != YOUTUBE_MUSIC_BASE_URL && storage == Storage::Person {
            return Err("LINEA_YTMUSIC_URL needs a LINEA_CONFIG_DIR of its own: the page would keep its things with the person's");
        }
        Ok(Self {
            page: Site { origin, storage },
            search: provider_base_url(search, YOUTUBE_MUSIC_BASE_URL),
            sync_search: provider_base_url(search, YOUTUBE_BASE_URL),
        })
    }
}

/// `$LINEA_CONFIG_DIR`, when this app was given a config of its own.
pub fn own_config() -> Option<PathBuf> {
    linea_core::given_dir("LINEA_CONFIG_DIR")
}

/// The player's commands: `Show` shows the window; the rest go to the `engine`.
fn player_sink(app: AppHandle, engine: Engine) -> Arc<dyn Fn(PlayerCommand) + Send + Sync> {
    Arc::new(move |command| match command {
        PlayerCommand::Show => crate::player::window::show_main(&app),
        command => engine.command(command),
    })
}

impl AppContext {
    /// The app's context, at the start of `setup`: the player's commands go through `app`, the
    /// queue lives in the config dir.
    pub fn new(app: &AppHandle) -> std::io::Result<Self> {
        let ends = PlayerEnds::of_process()?;
        let engine = Engine::start(app, ends.page.clone());
        let waits = engine.clone();
        let waits = Arc::new(move || waits.awaited());
        // The builds that tests drive ask the person nothing.
        let system = linea_media::system_source(crate::helpers::adapter_paths(), cfg!(not(feature = "control")));
        Ok(Self::assemble(player_sink(app.clone(), engine.clone()), waits, &crate::settings::config_dir(), system, Some(engine), ends))
    }

    /// The context over `sink` and `waits` (`YouTubePlayer::whose_wait_is_told_to`), the files in `config` and the platform's `system` source. The saved queue
    /// is read once (an older build's Data API items without their metadata, written back) before
    /// the player gets it, and the Data API key an older build saved there is deleted.
    fn assemble(
        sink: Arc<dyn Fn(PlayerCommand) + Send + Sync>,
        waits: Arc<dyn Fn() + Send + Sync>,
        config: &Path,
        system: Option<Arc<dyn NowPlayingSource>>,
        engine: Option<Engine>,
        ends: PlayerEnds,
    ) -> Self {
        let queue_path = store::queue_path(config);
        store::drop_legacy_key(&store::legacy_key_path(config));
        let (queue, queue_file) = store::open_queue(queue_path);
        let queue_file = Arc::new(queue_file);
        let file = queue_file.clone();
        let persist = Arc::new(move |queue: &Queue| file.keep(queue.clone()));
        let player = Arc::new(YouTubePlayer::new(queue, sink, persist).whose_wait_is_told_to(waits));
        let locale = sys_locale::get_locale();
        #[cfg(feature = "control")]
        let search = ends.search.clone();
        let youtube_music = YouTubeMusic::new(ends.search, locale.clone());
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
        #[cfg(feature = "control")]
        let ytm = ytm_lyrics(std::env::var("LINEA_SYNC_OFFLINE").ok().as_deref(), &search, &youtube_music);
        #[cfg(not(feature = "control"))]
        let ytm: Option<Arc<dyn LyricsProvider>> = Some(Arc::new(YtmLyrics::new(youtube_music.clone())));
        let resolver = Arc::new(Resolver::with_ytm(
            Arc::new(lrclib),
            Arc::new(netease),
            LyricsCache::open(LyricsCache::default_dir()),
            ytm,
        ));
        let ready = resolver.clone();
        tauri::async_runtime::spawn(async move { ready.get_ready().await });
        let own: Arc<dyn NowPlayingSource> = player.clone();
        #[cfg(feature = "control")]
        let fake = Arc::new(FakeSource::default());
        #[cfg(feature = "control")]
        let router = Arc::new(SourceRouter::new(Some(fake.clone()), Some(own), system));
        #[cfg(not(feature = "control"))]
        let router = Arc::new(SourceRouter::new(None, Some(own), system));
        let cache = linea_core::cache_root();
        #[cfg(feature = "control")]
        let sync_audio = AudioSlot::default();
        // The sync finds the playing upload with YouTube's video search, not the 🔍's (`linea_sync::fetch::SearchedAudio`).
        let searcher: Arc<dyn Searcher> = Arc::new(YouTubeVideos::new(ends.sync_search, locale));
        let ytdlp = Arc::new(OnDemandYtDlp::new(cache.clone()));
        #[cfg(feature = "control")]
        let given_captions = CaptionSlot::default();
        #[cfg(feature = "control")]
        let (fetcher, subtitles): (Arc<dyn AudioFetcher>, Arc<dyn Subtitles>) = {
            let offline = std::env::var("LINEA_SYNC_OFFLINE").ok();
            let subtitles = video_subtitles(offline.as_deref(), ytdlp.clone(), given_captions.clone());
            (sync_fetcher(offline.as_deref(), ytdlp, sync_audio.clone(), searcher), subtitles)
        };
        #[cfg(not(feature = "control"))]
        let (fetcher, subtitles): (Arc<dyn AudioFetcher>, Arc<dyn Subtitles>) = (Arc::new(SearchedAudio::new(searcher, ytdlp.clone())), ytdlp);
        let page: Arc<dyn PageAudio> = match &engine {
            Some(engine) => Arc::new(PlayersPage { player: player.clone(), engine: engine.clone() }),
            None => Arc::new(NoPage),
        };
        let speech = Arc::new(OnDemandServer::new(cache.clone(), crate::helpers::mac_crispasr()));
        let sync: Arc<dyn SyncProvider> = Arc::new(AudioSync::new(fetcher, page, speech.clone(), cache));
        #[cfg(feature = "control")]
        let artwork: Arc<dyn ArtworkProvider> = Arc::new(ItunesArtwork::with_base_url(local_itunes().map_or(ITUNES_SEARCH_URL.to_string(), |url| format!("{url}/search"))));
        #[cfg(not(feature = "control"))]
        let artwork: Arc<dyn ArtworkProvider> = Arc::new(ItunesArtwork::default());
        let browser = BrowserCell::default();
        let pictures = Arc::new(Pictures::default());
        let options = HubOptions { artwork: Some(artwork), pictures: Some(pictures.clone()), sync: Some(sync), captions: Some(Arc::new(VideoCaptions::new(subtitles))), player: Some(player.clone()), browser: Some(browser.clone()) };
        // The router owns the clock and the buttons; what the browser says of its track is only for who follows it.
        let followed = Arc::new(EnrichedSource::new(router.clone(), browser.clone()));
        let (hub, aux) = (PlaybackHub::with_options(followed, resolver, options), AuxStore::open(config));
        hub.set_aux_prefs(aux.get());
        Self {
            hub,
            told: Mutex::default(),
            pictures,
            speech,
            aux,
            router,
            player,
            queue_file,
            engine,
            home: Home::new(linea_core::cache_root().join("home.json")),
            youtube_music,
            bridge: Arc::new(Served::new(browser, PreferenceStore::open(config))),
            window_watch: WindowWatch::default(),
            strip: Strip::default(),
            #[cfg(feature = "control")]
            fake,
            #[cfg(feature = "control")]
            sync_audio,
            #[cfg(feature = "control")]
            captions: given_captions,
        }
    }

    /// The system's players were read at least once: before that, no track only means it is not known yet.
    pub fn answered(&self) -> bool {
        self.router.answered()
    }

    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// All the window needs to know, with `state` in it.
    pub fn told_with(&self, state: AppState) -> Option<StateNews> {
        let mut told = self.told();
        told.news(state);
        told.whole()
    }
}

/// All that the window was told of the state until now: for a page that began to listen, that comes back, or that lost some.
#[tauri::command]
pub fn state_now(context: tauri::State<AppContext>) -> Option<StateNews> {
    context.told().whole()
}

/// YouTube Music's lyrics in the control build: none when the run is offline (`LINEA_SYNC_OFFLINE=1`) and `search` is still
/// the real one, so that no run of the tests reaches it.
#[cfg(feature = "control")]
fn ytm_lyrics(offline: Option<&str>, search: &str, music: &YouTubeMusic) -> Option<Arc<dyn LyricsProvider>> {
    let reaches_out = audio_source(offline) == AudioSource::Local && search == YOUTUBE_MUSIC_BASE_URL;
    (!reaches_out).then(|| Arc::new(YtmLyrics::new(music.clone())) as Arc<dyn LyricsProvider>)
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

/// `LINEA_ITUNES_URL` (control builds only; release builds always ask Apple): the base of a local
/// iTunes, read once, without a trailing `/`. Its `/search` answers the cover searches, and covers on
/// its origin pass the host check (`artwork_data_url_also`). The e2e runners point it at the lyrics
/// fake, which answers both (`tests/media/lrclib-fake.ts`). Unset or empty: the real iTunes.
#[cfg(feature = "control")]
pub fn local_itunes() -> Option<&'static str> {
    static URL: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    URL.get_or_init(|| {
        let url = provider_base_url(std::env::var("LINEA_ITUNES_URL").ok().as_deref(), "");
        (!url.is_empty()).then_some(url)
    })
    .as_deref()
}

/// `LINEA_INNERTUBE_URL` (control builds only), read once, without a trailing `/`: the local YouTube
/// Music of the e2e. Besides the searches' base (`PlayerEnds`), thumbnails on its origin pass the host
/// check as thumbnails (`artwork_data_url_also`): the fake gives its songs and videos their pictures
/// in YouTube Music's shapes, served from itself. Unset or empty: none.
#[cfg(feature = "control")]
pub fn local_innertube() -> Option<&'static str> {
    static URL: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    URL.get_or_init(|| {
        let url = provider_base_url(std::env::var("LINEA_INNERTUBE_URL").ok().as_deref(), "");
        (!url.is_empty()).then_some(url)
    })
    .as_deref()
}

/// The page that plays the songs of Linea's own player. A song is asked for before the page has it: the first one opens it.
struct PlayersPage {
    player: Arc<YouTubePlayer>,
    engine: Engine,
}

impl PageAudio for PlayersPage {
    fn listen(&self, video_id: &str) -> Option<mpsc::Receiver<PagePart>> {
        self.player.is_on(video_id).then(|| self.engine.listen(video_id))
    }
}

/// The hub's audio sync: one `linea_sync::session` per track, with one speech server and one
/// audio fetcher for the app's whole life.
struct AudioSync {
    fetcher: Arc<dyn AudioFetcher>,
    /// Linea's own player, for the songs it plays.
    page: Arc<dyn PageAudio>,
    asr: Arc<dyn Transcriber>,
    cache: PathBuf,
}

impl AudioSync {
    /// Starts nothing: the first session that needs the speech server starts it (the model is a
    /// first-use download, and the server holds GB of RAM), and the same holds for yt-dlp.
    fn new(fetcher: Arc<dyn AudioFetcher>, page: Arc<dyn PageAudio>, asr: Arc<dyn Transcriber>, cache: PathBuf) -> Self {
        Self { fetcher, page, asr, cache }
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
            detected_at: request.detected_at,
        };
        let mut updates = session::run(request, playhead, self.fetcher.clone(), self.page.clone(), self.asr.clone(), self.cache.clone());
        let (tx, rx) = mpsc::channel(16);
        let in_use = self.asr.in_use();
        tokio::spawn(async move {
            let _in_use = in_use; // for as long as the session goes on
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
            session::SyncStatus::DownloadingAudio => SyncStatus::DownloadingAudio,
            session::SyncStatus::Preparing { percent } => SyncStatus::Preparing { percent },
            session::SyncStatus::Transcribing => SyncStatus::Transcribing,
            session::SyncStatus::Corrected => SyncStatus::Corrected,
            session::SyncStatus::Unavailable { reason } => SyncStatus::Unavailable { reason },
        }),
    }
}

/// The wall clock the hub's positions are read with (`linea_core::playback::now_ms`).
pub use linea_core::playback::now_ms;

/// 4 Hz, and at once when there is something new to show: tell the player what the OS did to the window, detect track
/// changes, resolve lyrics, and tell the UI what changed.
pub fn start_ticker(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let hub = app.state::<AppContext>().hub.clone();
        loop {
            crate::player::window::watch_main(&app);
            let context = app.state::<AppContext>();
            context.router.watched(context.window_watch.on_screen());
            let state = hub.tick(now_ms()).await;
            crate::attached::refresh_with(&app, &state);
            context.speech.rest(Instant::now(), left_of(&state));
            // Told with nothing held: the window's thread may be asking for the whole (`state_now`) meanwhile.
            let news = context.told().news(state);
            if let Some(news) = news {
                let _ = app.emit_to("main", STATE_EVENT, news);
            }
            let _ = tokio::time::timeout(TICK, hub.news()).await;
        }
    });
}

/// How long until the track that plays ends, when that is known; `None` with none playing.
fn left_of(state: &AppState) -> Option<Duration> {
    let np = state.now_playing.as_ref().filter(|np| np.playing)?;
    Some(Duration::from_millis(np.duration_ms?.saturating_sub(state.position_ms?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::types::LyricLine;
    use linea_sync::align::Word;
    use linea_sync::asr::AsrError;
    use linea_sync::fetch::{FetchError, SourceKind};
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
        async fn paused(&self) -> bool {
            false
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
            detected_at: std::time::Instant::now(),
        }
    }

    /// A server that is in use as long as somebody holds it, and speech for nobody.
    struct Counted(OnDemandServer);
    #[async_trait::async_trait]
    impl Transcriber for Counted {
        async fn transcribe(&self, _: Vec<u8>, _: &str) -> Result<Vec<Word>, AsrError> {
            unreachable!("nothing is downloaded")
        }
        fn in_use(&self) -> Option<linea_sync::asr::InUse> {
            self.0.in_use()
        }
    }

    #[tokio::test]
    async fn the_speech_server_is_in_use_from_the_start_of_a_session_to_its_end() {
        let cache = tempfile::tempdir().unwrap();
        let asr = Arc::new(Counted(OnDemandServer::new(cache.path().to_path_buf(), None)));
        let sync = AudioSync::new(Arc::new(EndlessSearch { dropped: std::sync::Mutex::new(None) }), Arc::new(NoPage), asr.clone(), cache.path().to_path_buf());
        assert!(!asr.0.is_in_use());
        let rx = sync.start(request(), Arc::new(|| Some(0)));
        assert!(asr.0.is_in_use(), "before anything of it runs");
        drop(rx);
        let ends = async {
            while asr.0.is_in_use() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), ends).await.expect("the session let it go in 5 s");
    }

    #[tokio::test]
    async fn the_hub_dropping_the_receiver_stops_the_session() {
        let cache = tempfile::tempdir().unwrap();
        let (dropped_tx, dropped) = oneshot::channel();
        let sync = AudioSync {
            fetcher: Arc::new(EndlessSearch { dropped: std::sync::Mutex::new(Some(dropped_tx)) }),
            page: Arc::new(NoPage),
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
            page: Arc::new(NoPage),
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
            let sync = AudioSync { fetcher: Arc::new(LocalAudio::new(slot)), page: Arc::new(NoPage), asr: Arc::new(NoSpeech), cache: cache.path().to_path_buf() };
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
        let sync = AudioSync { fetcher: Arc::new(LocalAudio::new(AudioSlot::default())), page: Arc::new(NoPage), asr: Arc::new(NoSpeech), cache: cache.path().to_path_buf() };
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
    fn the_offline_ytm_never_leaves_the_machine() {
        let has_ytm = |offline, search: &str| ytm_lyrics(offline, search, &YouTubeMusic::new(search.into(), None)).is_some();
        assert!(!has_ytm(Some("1"), YOUTUBE_MUSIC_BASE_URL));
        assert!(has_ytm(Some("1"), "http://127.0.0.1:17914"), "a local fake");
        assert!(has_ytm(None, YOUTUBE_MUSIC_BASE_URL));
    }

    /// `LINEA_YTMUSIC_URL` and `LINEA_INNERTUBE_URL` (control builds): where the page is, and both searches' base.
    #[cfg(feature = "control")]
    #[test]
    fn the_player_ends_come_from_the_control_variables() {
        let apart = || Storage::of(Some(std::path::Path::new("/tmp/a-run")));
        let page = |origin: &str, storage: Storage| Site { origin: origin.into(), storage };
        for unset in [None, Some("")] {
            let ends = PlayerEnds::from_env(unset, unset, Storage::Person).unwrap();
            assert_eq!((ends.page, ends.search.as_str(), ends.sync_search.as_str()), (page("https://music.youtube.com", Storage::Person), YOUTUBE_MUSIC_BASE_URL, YOUTUBE_BASE_URL));
        }
        let ends = PlayerEnds::from_env(Some("http://127.0.0.1:17915/"), Some("http://127.0.0.1:17914/"), apart()).unwrap();
        assert_eq!((ends.page, ends.search.as_str(), ends.sync_search.as_str()), (page("http://127.0.0.1:17915", apart()), "http://127.0.0.1:17914", "http://127.0.0.1:17914"));
        assert_eq!(PlayerEnds::from_env(None, None, apart()).unwrap().page, page("https://music.youtube.com", apart()), "YouTube's own page, in a script's app");
        assert!(PlayerEnds::from_env(Some("http://127.0.0.1:17915"), None, Storage::Person).is_err(), "a fake page among the person's things");
    }

    #[cfg(feature = "control")]
    #[test]
    fn a_provider_url_comes_from_its_variable_only_when_set() {
        use linea_core::lyrics::{lrclib::LRCLIB_BASE_URL, netease::NETEASE_BASE_URL};
        for default in [LRCLIB_BASE_URL, NETEASE_BASE_URL] {
            assert_eq!(provider_base_url(None, default), default);
            assert_eq!(provider_base_url(Some(""), default), default);
            assert_eq!(provider_base_url(Some("http://127.0.0.1:17910"), default), "http://127.0.0.1:17910");
            assert_eq!(provider_base_url(Some("http://127.0.0.1:17910/"), default), "http://127.0.0.1:17910");
        }
    }

    /// The app's context over the files in `dir`, with no system source and a sink that drops every
    /// command.
    fn context_in(dir: &Path) -> AppContext {
        AppContext::assemble(Arc::new(|_| {}), Arc::new(|| {}), dir, None, None, PlayerEnds::youtube(Storage::Person))
    }

    /// An older build's Data API key, saved in the config dir, is deleted at startup, and nothing
    /// the startup logs carries it (control builds, which have the log).
    #[cfg(feature = "control")]
    #[test]
    fn an_older_builds_key_is_deleted_at_startup_and_never_logged() {
        use std::io::Write;
        const KEY: &str = "AIzaSyPrivateKeyOfThePerson0123456789";
        #[derive(Clone, Default)]
        struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);
        impl Write for Captured {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("youtube-api-key");
        std::fs::write(&key, KEY).unwrap();
        let log = Captured::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt().with_max_level(tracing::Level::TRACE).with_writer(move || writer.clone()).finish();
        let context = tracing::subscriber::with_default(subscriber, || context_in(dir.path()));
        assert!(!key.exists(), "the key file is gone");
        let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("Data API key was deleted"), "the deletion is logged: {log}");
        assert!(!log.contains(KEY), "{log}");
        let state = serde_json::to_string(&context.hub.state(now_ms())).unwrap();
        assert!(!state.contains(KEY), "{state}");
    }

    /// "Tocar" on a search result: the page sends the result as the search gave it, and one call adds
    /// it right after the current item and plays it, saved with it current.
    #[test]
    fn playing_a_search_result_adds_and_plays_it_in_one_call() {
        use crate::player::commands::add_result;
        use linea_core::player::{ItemSource, Queue};
        use linea_core::youtube::SearchResult;
        let dir = tempfile::tempdir().unwrap();
        let context = context_in(dir.path());
        let from_page = serde_json::json!({
            "videoId": "OA2YUsJyQI0", "title": "the cure", "channel": "Olivia Rodrigo",
            "durationMs": 214_000, "thumbnailUrl": null, "kind": "song"
        });
        let result: SearchResult = serde_json::from_value(from_page).expect("the page's result");
        let state = add_result(&context, result.clone(), false, false);
        assert_eq!((state.queue.len(), state.current, state.shown), (1, None, false), "add alone only adds");
        let state = add_result(&context, result, true, true);
        assert_eq!(state.queue.len(), 2);
        assert_eq!(state.current, Some(0), "next with nothing current goes first, and plays");
        assert!(state.shown, "playing opens the mode");
        let item = &state.queue[0];
        assert_eq!((item.video_id.as_str(), item.title.as_deref(), item.from), ("OA2YUsJyQI0", Some("the cure"), ItemSource::Innertube));
        context.queue_file.settle();
        let saved: Queue = serde_json::from_str(&std::fs::read_to_string(dir.path().join("queue.json")).unwrap()).unwrap();
        assert_eq!(saved.current, Some(0));
    }

    /// A system player for the take-over test: playing until it is paused, and the actions it got.
    #[derive(Default)]
    struct SystemPlayer {
        playing: std::sync::Mutex<bool>,
        acted: std::sync::Mutex<Vec<linea_core::playback::PlaybackAction>>,
    }

    impl NowPlayingSource for SystemPlayer {
        fn name(&self) -> &'static str {
            "mpris:test"
        }
        fn current(&self) -> Option<linea_core::playback::NowPlaying> {
            Some(linea_core::playback::NowPlaying {
                source: "mpris:test".into(),
                title: "drivers license".into(),
                artist: "Olivia Rodrigo".into(),
                album: None,
                duration_ms: Some(242_000),
                position_ms: 0,
                position_at_ms: 0,
                playing: *self.playing.lock().unwrap(),
                video_id: None,
                rate_permille: None,
            })
        }
        fn act(&self, action: linea_core::playback::PlaybackAction, _now_ms: u64) -> bool {
            self.acted.lock().unwrap().push(action);
            if action == linea_core::playback::PlaybackAction::Pause {
                *self.playing.lock().unwrap() = false;
            }
            true
        }
    }

    /// Every path that asks Linea's player to play an item pauses a playing system player first, once,
    /// through one rule (`take_over`): a queue item's play (the regular window's ≡ panel, the YouTube
    /// mode's queue, the control CLI), a search result's play and a result chosen in the regular window.
    /// Adding without playing, and moving or removing an item, leave the system player alone.
    #[test]
    fn every_play_of_linea_s_player_pauses_the_system_player_first() {
        use crate::player::commands::{add_result, choose, queue};
        use linea_core::playback::PlaybackAction;
        use linea_core::player::QueueOp;
        use linea_core::youtube::SearchResult;
        let result = |id: &str| -> SearchResult {
            serde_json::from_value(serde_json::json!({
                "videoId": id, "title": "the cure", "channel": "Olivia Rodrigo",
                "durationMs": 214_000, "thumbnailUrl": null, "kind": "song"
            }))
            .expect("a result")
        };
        let dir = tempfile::tempdir().unwrap();
        let system = Arc::new(SystemPlayer::default());
        let source: Arc<dyn NowPlayingSource> = system.clone();
        let context = AppContext::assemble(Arc::new(|_| {}), Arc::new(|| {}), dir.path(), Some(source), None, PlayerEnds::youtube(Storage::Person));
        let play_system = || *system.playing.lock().unwrap() = true;
        let pauses = || system.acted.lock().unwrap().iter().filter(|action| **action == PlaybackAction::Pause).count();

        // Added without playing, then moved: the system player keeps playing.
        play_system();
        add_result(&context, result("OA2YUsJyQI0"), false, false);
        add_result(&context, result("gBRi6aZJGj4"), false, false);
        queue(&context, QueueOp::Move { from: 1, to: 0 });
        assert_eq!(pauses(), 0, "adding and moving play nothing");

        // A queue item's play (the regular window's ≡ panel): paused first.
        let state = queue(&context, QueueOp::Play { index: 1 });
        assert_eq!(pauses(), 1);
        assert!(state.shown, "the queue's play opens the mode");

        // A search result's play, and a result chosen in the regular window: paused first, once each.
        play_system();
        add_result(&context, result("Ab1Cd2Ef3Gh"), true, true);
        assert_eq!(pauses(), 2);
        play_system();
        choose(&context, result("Zy9Xw8Vu7Ts"));
        assert_eq!(pauses(), 3, "chosen: one pause, not two");

        // A system player already paused is not asked again.
        queue(&context, QueueOp::Play { index: 0 });
        assert_eq!(pauses(), 3);

        // A play of an index past the queue's end (a stale row, `linea-ctl player play 9`) plays nothing,
        // so the system player keeps playing.
        play_system();
        let len = context.player.state().queue.len();
        queue(&context, QueueOp::Play { index: len + 5 });
        assert_eq!(pauses(), 3, "a bad index pauses nothing");
    }

    /// The tray's and the close button's paths (`show_main`, `hide_main`, `toggle_main`, and the
    /// tray's "Open Linea" through the player's `Show`) write the ticker's reading and tell the player.
    #[test]
    fn the_show_and_hide_paths_tell_the_watch_and_the_player() {
        use crate::player::window::{note_hidden, note_reopened};
        use linea_core::player::{ItemSource, PlayerStatus, QueueItem};
        const VISIBLE: (bool, bool) = (true, false);
        const HIDDEN: (bool, bool) = (false, false);
        const MINIMIZED: (bool, bool) = (true, true);
        let dir = tempfile::tempdir().unwrap();
        let context = context_in(dir.path());
        let item = QueueItem {
            video_id: "OA2YUsJyQI0".into(),
            title: None,
            channel: None,
            duration_ms: None,
            thumbnail_url: None,
            unplayable: None,
            pair: None,
            from: ItemSource::Player,
        };
        context.player.add(vec![item], false, false);
        context.player.show();
        assert!(context.player.state().visible);

        // The OS minimizes the window: the ticker tells the player.
        let watch = &context.window_watch;
        let minimized = watch.observe(watch.generation(), MINIMIZED).expect("a transition");
        context.player.set_window(minimized.0, minimized.1);
        assert!(!context.player.state().visible);

        // The tray brings it back: the player sees it visible again, and a reading of "minimized"
        // taken before the reopen is dropped.
        let before = watch.generation();
        note_reopened(&context);
        assert!(context.player.state().visible, "a reopen never leaves the player thinking it is hidden");
        assert_eq!(watch.observe(before, MINIMIZED), None);
        assert_eq!(watch.observe(watch.generation(), VISIBLE), None, "the reading is already visible");

        // The close button hides it: the player stops, and the reading is already "hidden".
        note_hidden(&context, || {});
        let player = context.player.state();
        assert_eq!((player.shown, player.visible, player.status), (false, false, PlayerStatus::Idle));
        assert_eq!(watch.observe(watch.generation(), HIDDEN), None);
        assert_eq!(watch.observe(watch.generation(), VISIBLE), Some(VISIBLE));
    }

    /// Hiding writes the ticker's reading only once the window is hidden: a tick that lands between
    /// the player's stop and the OS hiding the window reads it still on screen, and that reading must
    /// never reach the player as a reopen.
    #[test]
    fn hiding_writes_the_reading_after_the_window_hides() {
        use crate::player::window::note_hidden;
        const VISIBLE: (bool, bool) = (true, false);
        let dir = tempfile::tempdir().unwrap();
        let context = context_in(dir.path());
        context.player.show();
        let watch = &context.window_watch;
        let mut ticked = false;
        note_hidden(&context, || {
            // The OS has not hidden the window yet: a tick here reads it still visible.
            assert_eq!(watch.observe(watch.generation(), VISIBLE), None, "no transient reopen before the window hides");
            ticked = true;
        });
        assert!(ticked);
        assert_eq!(watch.observe(watch.generation(), (false, false)), None, "the reading is already hidden");
    }

    /// The hide waits for the window to go (`set_shown`), and the main thread may reopen it meanwhile: the
    /// hide's own end never says "hidden" over that.
    #[test]
    fn a_reopen_while_the_window_hides_has_the_last_word() {
        use crate::player::window::{note_hidden, note_reopened};
        let dir = tempfile::tempdir().unwrap();
        let context = context_in(dir.path());
        context.player.show();
        note_hidden(&context, || note_reopened(&context));
        let watch = &context.window_watch;
        assert_eq!(watch.observe(watch.generation(), (true, false)), None, "the reading is already visible");
    }

    /// Quitting while a video plays (owner's decision 5): the exit path saves where it was, and the
    /// next start cues it there.
    #[test]
    fn quitting_while_playing_restores_the_position() {
        use crate::player::window::save_on_exit;
        use linea_core::player::{ItemSource, PlayerReport, QueueItem, QueueOp, ReportedState};
        let dir = tempfile::tempdir().unwrap();
        let context = context_in(dir.path());
        let item = QueueItem {
            video_id: "OA2YUsJyQI0".into(),
            title: Some("the cure".into()),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: Some(214_000),
            thumbnail_url: None,
            unplayable: None,
            pair: None,
            from: ItemSource::Innertube,
        };
        context.player.add(vec![item], false, false);
        context.player.queue(QueueOp::Play { index: 0 });
        context.player.frame_ready(context.player.state().session);
        let report = |position_ms: u64| PlayerReport {
            video_id: "OA2YUsJyQI0".into(),
            state: ReportedState::Playing,
            position_ms,
            position_at_ms: now_ms(),
            duration_ms: Some(214_000),
            error: None,
            rate_permille: None,
            load_id: 1,
            ends: 0,
            title: None,
            author: None,
            ad: false,
            clip: None,
            picture: None,
        };
        context.player.report(report(59_750));
        context.player.report(report(60_000));
        save_on_exit(&context);
        let saved = store::tests::load_queue(&dir.path().join("queue.json"));
        assert_eq!(saved.current, Some(0));
        assert!((60_000..61_000).contains(&saved.position_ms), "saved at {} ms", saved.position_ms);
        // The next start cues the video there.
        let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorder = sent.clone();
        let next = AppContext::assemble(
            Arc::new(move |command| recorder.lock().unwrap().push(command)),
            Arc::new(|| {}),
            dir.path(),
            None,
            None,
            PlayerEnds::youtube(Storage::Person),
        );
        next.player.show();
        next.player.frame_ready(next.player.state().session);
        let load = sent.lock().unwrap().iter().find_map(|command| match command {
            PlayerCommand::Load { video_id, play, start_ms, .. } => Some((video_id.clone(), *play, *start_ms)),
            _ => None,
        });
        assert_eq!(load, Some(("OA2YUsJyQI0".to_string(), false, saved.position_ms)));
    }

    /// The startup reads an older build's queue: a Data API item keeps its place and its id, and
    /// its title leaves the disk before the player ever sees it.
    #[test]
    fn the_startup_reads_an_older_queue() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{"items":[{"videoId":"dQw4w9WgXcQ","title":"an old title","channel":"a channel","durationMs":213000,"thumbnailUrl":null,"unplayable":null,"from":"data-api","fetchedAtMs":1}],"current":0,"positionMs":42000}"#;
        std::fs::write(dir.path().join("queue.json"), old).unwrap();
        let context = context_in(dir.path());
        let player = context.player.state();
        assert_eq!((player.queue.len(), player.queue[0].title.as_deref(), player.current), (1, None, Some(0)));
        let on_disk = std::fs::read_to_string(dir.path().join("queue.json")).unwrap();
        assert!(!on_disk.contains("an old title") && on_disk.contains("dQw4w9WgXcQ"), "{on_disk}");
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

    /// `setup` makes the context on the thread that opens the window. This test runs itself with certificates that never
    /// come (a pipe nobody writes to): a client made there would wait for them for good.
    #[cfg(unix)]
    #[test]
    fn the_window_waits_for_no_certificate() {
        const CERTIFICATES: &str = "SSL_CERT_FILE";
        const ITSELF: &str = "CERTIFICATES_NEVER_COME";
        /// Not 0, which a run that found no test by that name ends with too.
        const MADE: i32 = 42;
        let dir = tempfile::tempdir().unwrap();
        if std::env::var_os(ITSELF).is_some() {
            drop(AppContext::assemble(Arc::new(|_| {}), Arc::new(|| {}), dir.path(), None, None, PlayerEnds::youtube(Storage::Person)));
            // Not by the test's end: the lyrics' clients, on a thread of their own, still wait.
            std::process::exit(MADE);
        }
        let pipe = dir.path().join("certificates.pem");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let mut itself = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app_state::tests::the_window_waits_for_no_certificate"])
            .env(CERTIFICATES, &pipe)
            .env(ITSELF, "1")
            .spawn()
            .unwrap();
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(20) {
            if let Some(status) = itself.try_wait().unwrap() {
                return assert_eq!(status.code(), Some(MADE), "{status}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        itself.kill().unwrap();
        itself.wait().unwrap();
        panic!("the window waits for the certificates");
    }
}
