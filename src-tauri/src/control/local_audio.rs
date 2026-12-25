//! The sync's audio, and a video's captions, in the control build when `LINEA_SYNC_OFFLINE=1`: the files the control
//! server was given, in place of YouTube, so that tests never reach the network.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use linea_core::youtube::is_video_id;
use linea_sync::fetch::{AudioFetcher, FetchError, OnDemandYtDlp, SearchedAudio, SourceKind, Subtitles};
use sha2::{Digest, Sha256};

/// The audio the control server was given for the sync: a file, and the player's video it is the
/// audio of (`player/audio`), or no video (`fake --audio`, served as `local-<hash>`). The id names
/// the session's copy of the file, so it can only be a YouTube video id: the fields are private and
/// [`GivenAudio::for_video`] refuses anything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenAudio {
    file: PathBuf,
    video_id: Option<String>,
}

impl GivenAudio {
    /// `fake --audio`: no video; the session finds it as `local-<hash>`.
    pub fn local(file: PathBuf) -> Self {
        Self { file, video_id: None }
    }

    /// The audio of the player's video `video_id`; `None` when that is not a YouTube video id.
    pub fn for_video(file: PathBuf, video_id: &str) -> Option<Self> {
        is_video_id(video_id).then(|| Self { file, video_id: Some(video_id.to_string()) })
    }
}

/// The audio the control server was given for the sync; `None` until then.
pub type AudioSlot = Arc<Mutex<Option<GivenAudio>>>;

/// The captions the control server was given: a file in YouTube's `json3`, for one video in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenCaptions {
    file: PathBuf,
    video_id: String,
    lang: String,
}

impl GivenCaptions {
    /// `None` when `video_id` is not a YouTube video id.
    pub fn for_video(file: PathBuf, video_id: &str, lang: &str) -> Option<Self> {
        is_video_id(video_id).then(|| Self { file, video_id: video_id.into(), lang: lang.into() })
    }
}

/// `None` until some were given.
pub type CaptionSlot = Arc<Mutex<Option<GivenCaptions>>>;

/// Serves the file in the slot, to its video in its language, and never runs yt-dlp.
struct LocalCaptions(CaptionSlot);

#[async_trait::async_trait]
impl Subtitles for LocalCaptions {
    async fn subtitles(&self, video_id: &str, lang: &str) -> Result<Vec<String>, FetchError> {
        let given = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match given.filter(|given| given.video_id == video_id && given.lang == lang) {
            Some(given) => Ok(vec![tokio::fs::read_to_string(given.file).await?]),
            None => Ok(vec![]),
        }
    }
}

/// Where the captions come from for `LINEA_SYNC_OFFLINE` = `offline`: the slot and nothing else, or yt-dlp as in a release.
pub fn video_subtitles(offline: Option<&str>, ytdlp: Arc<OnDemandYtDlp>, slot: CaptionSlot) -> Arc<dyn Subtitles> {
    match audio_source(offline) {
        AudioSource::Local => Arc::new(LocalCaptions(slot)),
        AudioSource::YouTube => ytdlp,
    }
}

/// Where the sync's audio comes from, decided once at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSource {
    /// yt-dlp and YouTube, as in release builds.
    YouTube,
    /// Only the file in the [`AudioSlot`].
    Local,
}

/// `LINEA_SYNC_OFFLINE`: exactly `1` is [`AudioSource::Local`]; unset or any other value is YouTube.
pub fn audio_source(offline: Option<&str>) -> AudioSource {
    if offline == Some("1") {
        AudioSource::Local
    } else {
        AudioSource::YouTube
    }
}

/// The sync's audio fetcher for `LINEA_SYNC_OFFLINE` = `offline` (see [`audio_source`]): offline,
/// the given file and nothing else; otherwise what a release build has, YouTube's video search
/// (`searcher`, a `linea_core::youtube::YouTubeVideos`) and yt-dlp's download.
pub fn sync_fetcher(offline: Option<&str>, ytdlp: Arc<OnDemandYtDlp>, slot: AudioSlot, searcher: Arc<dyn linea_core::youtube::Searcher>) -> Arc<dyn AudioFetcher> {
    match audio_source(offline) {
        AudioSource::Local => Arc::new(LocalAudio::new(slot)),
        AudioSource::YouTube => Arc::new(SearchedAudio::new(searcher, ytdlp)),
    }
}

/// Serves the file in the slot, and never runs yt-dlp. Audio given without a video (`fake --audio`)
/// is what `find` finds, under its `local-<hash>` id; audio given for a player's video is only that
/// video's, through `known`, and never the equivalent upload of a searched song. With nothing to
/// serve, the session ends in `no-equivalent`. `download` writes a copy, because the session deletes
/// what it downloads, and only of the audio `find` or `known` named.
pub struct LocalAudio {
    file: AudioSlot,
}

impl LocalAudio {
    pub fn new(file: AudioSlot) -> Self {
        Self { file }
    }
}

#[async_trait::async_trait]
impl AudioFetcher for LocalAudio {
    async fn find(&self, _kind: SourceKind, _title: &str, _artist: &str, _duration_ms: u64) -> Result<Option<String>, FetchError> {
        match self.given() {
            Some(GivenAudio { file, video_id: None }) => Ok(Some(local_id(&tokio::fs::read(&file).await?))),
            Some(GivenAudio { video_id: Some(_), .. }) | None => Ok(None),
        }
    }

    fn known(&self, video_id: &str) -> Result<Option<String>, FetchError> {
        let given = self.given().and_then(|given| given.video_id);
        Ok(given.filter(|id| id == video_id))
    }

    /// It asks YouTube for nothing.
    async fn paused(&self) -> bool {
        false
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let given = self.given().ok_or_else(|| FetchError::LocalAudio("none was given".into()))?;
        // The slot may have changed since `find` or `known`: the audio checked is the audio written.
        let audio = tokio::fs::read(&given.file).await?;
        let id = given.video_id.unwrap_or_else(|| local_id(&audio));
        if id != video_id {
            return Err(FetchError::LocalAudio(format!("it is no longer {video_id}")));
        }
        let file = given.file;
        let copy = match file.extension() {
            Some(ext) => dir.join(format!("{video_id}.{}", ext.to_string_lossy())),
            None => dir.join(video_id),
        };
        tokio::fs::write(&copy, &audio).await?;
        Ok(copy)
    }
}

impl LocalAudio {
    fn given(&self) -> Option<GivenAudio> {
        self.file.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The words heard are kept under this id, so it names the audio, not the file: `local-` and the
/// first 26 hex digits of the audio's sha256 (32 characters). The same audio always gets the same
/// id, whatever the file is called.
fn local_id(audio: &[u8]) -> String {
    let digest: String = Sha256::digest(audio).iter().take(13).map(|b| format!("{b:02x}")).collect();
    format!("local-{digest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `file` given for the sync, for the player's video `video_id` or (`None`) by `fake --audio`.
    fn given(file: &Path, video_id: Option<&str>) -> Option<GivenAudio> {
        match video_id {
            Some(id) => Some(GivenAudio::for_video(file.to_path_buf(), id).expect("a YouTube video id")),
            None => Some(GivenAudio::local(file.to_path_buf())),
        }
    }

    /// The id names the session's copy of the file: only a YouTube video id can be given, so none
    /// can lead the copy out of the session's directory.
    #[test]
    fn only_a_youtube_video_id_can_be_given() {
        let file = PathBuf::from("/fixtures/sync-fixture.m4a");
        for bad in ["../x", "../../../etc", "a/b", "abc", "lineasyncfx0", ""] {
            assert_eq!(GivenAudio::for_video(file.clone(), bad), None, "{bad}");
        }
        let given = GivenAudio::for_video(file.clone(), "lineasyncfx").expect("an 11-character id");
        assert_eq!(given.video_id.as_deref(), Some("lineasyncfx"));
        assert_eq!(GivenAudio::local(file).video_id, None);
    }

    #[test]
    fn only_exactly_1_selects_the_local_audio() {
        assert_eq!(audio_source(Some("1")), AudioSource::Local);
        for other in [None, Some(""), Some("0"), Some("true"), Some(" 1")] {
            assert_eq!(audio_source(other), AudioSource::YouTube, "{other:?}");
        }
    }

    #[tokio::test]
    async fn the_local_audio_serves_a_copy_of_the_given_file() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("sync fixture.m4a");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let slot = AudioSlot::default();
        let local = LocalAudio::new(slot.clone());
        assert_eq!(local.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap(), None, "nothing given: no equivalent");
        *slot.lock().unwrap() = given(&fixture, None);
        let id = local.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap().expect("the given file");
        assert!(id.starts_with("local-") && id.len() <= 32, "{id}");
        let session_dir = tempfile::tempdir().unwrap();
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join(format!("{id}.m4a")));
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
        assert!(fixture.exists(), "the given file stays");
    }

    /// The id keys the words heard: the same audio always gets the same id, whatever the file is
    /// called, and different audio never shares one, however alike the names are.
    #[tokio::test]
    async fn the_id_is_the_audio_not_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let name = "an e2e fixture with a long name that runs past the id";
        let (a, b, copy) = (dir.path().join(format!("{name} one.m4a")), dir.path().join(format!("{name} two.m4a")), dir.path().join("other name.webm"));
        std::fs::write(&a, b"first audio").unwrap();
        std::fs::write(&b, b"second audio").unwrap();
        std::fs::write(&copy, b"first audio").unwrap();
        let id = |file: &Path| {
            let local = LocalAudio::new(Arc::new(Mutex::new(given(file, None))));
            async move { local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap() }
        };
        let (id_a, id_b, id_copy) = (id(&a).await, id(&b).await, id(&copy).await);
        assert_ne!(id_a, id_b, "different audio");
        assert_eq!(id_a, id_copy, "the same audio under another name");
        assert!(id_a.len() <= 32, "{id_a}");
    }

    /// The control server can change the file between the session's `find` and `download`: the
    /// download is then refused, so the words of one audio are never kept under another's id.
    #[tokio::test]
    async fn the_download_is_the_audio_that_was_found() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("first.m4a"), dir.path().join("second.m4a"));
        std::fs::write(&first, b"first audio").unwrap();
        std::fs::write(&second, b"second audio").unwrap();
        let slot = AudioSlot::default();
        let local = LocalAudio::new(slot.clone());
        *slot.lock().unwrap() = given(&first, None);
        let id = local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap();
        *slot.lock().unwrap() = given(&second, None);
        let session_dir = tempfile::tempdir().unwrap();
        let refused = local.download(&id, session_dir.path()).await.unwrap_err();
        assert_eq!(refused.to_string(), format!("local audio: it is no longer {id}"), "never said to be yt-dlp's");
        assert_eq!(std::fs::read_dir(session_dir.path()).unwrap().count(), 0, "nothing was copied");
        *slot.lock().unwrap() = None;
        assert_eq!(local.download(&id, session_dir.path()).await.unwrap_err().to_string(), "local audio: none was given");
        // Back to the audio that was found: served.
        *slot.lock().unwrap() = given(&first, None);
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(std::fs::read(file).unwrap(), b"first audio");
    }

    #[tokio::test]
    async fn a_file_without_extension_is_copied_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("fixture");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let local = LocalAudio::new(Arc::new(Mutex::new(given(&fixture, None))));
        let id = local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap();
        let session_dir = tempfile::tempdir().unwrap();
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join(&id), "no trailing dot");
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
    }

    /// The player's video (`player/audio`): its audio is served for its id, and only for it.
    #[tokio::test]
    async fn offline_audio_serves_a_player_video_only_for_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("sync-fixture.m4a");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let slot = AudioSlot::default();
        let local = LocalAudio::new(slot.clone());
        assert_eq!(local.known("lineasyncfx").unwrap(), None, "nothing given");
        *slot.lock().unwrap() = given(&fixture, Some("lineasyncfx"));
        assert_eq!(local.known("lineasyncfx").unwrap().as_deref(), Some("lineasyncfx"));
        assert_eq!(local.known("outro_video").unwrap(), None);
        let session_dir = tempfile::tempdir().unwrap();
        assert!(matches!(local.download("outro_video", session_dir.path()).await, Err(FetchError::LocalAudio(_))));
        let file = local.download("lineasyncfx", session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join("lineasyncfx.m4a"));
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
        assert!(fixture.exists(), "the given file stays");
    }

    /// `fake --audio` gives no id: its audio is still found as `local-<hash>`, and served only as that.
    #[tokio::test]
    async fn fake_audio_keeps_its_local_id() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("sync-fixture.m4a");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let local = LocalAudio::new(Arc::new(Mutex::new(given(&fixture, None))));
        let id = local.find(SourceKind::App, "t", "a", 1).await.unwrap().expect("the given file");
        assert_eq!(id, local_id(b"audio bytes"));
        assert_eq!(local.known(&id).unwrap(), None, "no video was given");
        assert_eq!(local.known("lineasyncfx").unwrap(), None);
        let session_dir = tempfile::tempdir().unwrap();
        assert!(matches!(local.download("lineasyncfx", session_dir.path()).await, Err(FetchError::LocalAudio(_))));
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
    }

    /// The audio of a player's video is that video's: never the equivalent upload of another song.
    #[tokio::test]
    async fn a_player_video_audio_is_never_found_for_another_song() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("sync-fixture.m4a");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let local = LocalAudio::new(Arc::new(Mutex::new(given(&fixture, Some("lineasyncfx")))));
        assert_eq!(local.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap(), None);
        assert_eq!(local.find(SourceKind::Browser, "the cure", "Olivia Rodrigo", 214_000).await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_given_captions_are_only_their_videos_and_in_their_language() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("captions.json3");
        std::fs::write(&file, "{}").unwrap();
        for bad in ["../x", "abc", ""] {
            assert_eq!(GivenCaptions::for_video(file.clone(), bad, "en"), None, "{bad}");
        }
        let slot = CaptionSlot::default();
        *slot.lock().unwrap() = GivenCaptions::for_video(file, "lineaextcc1", "en");
        let captions = LocalCaptions(slot);
        assert_eq!(captions.subtitles("lineaextcc1", "en").await.unwrap(), ["{}"]);
        assert_eq!(captions.subtitles("lineaext001", "en").await.unwrap(), [""; 0]);
        assert_eq!(captions.subtitles("lineaextcc1", "ko").await.unwrap(), [""; 0]);
    }

    /// A search that counts its calls and finds nothing (for the Unix-only test below).
    #[cfg(unix)]
    struct Counted(std::sync::atomic::AtomicUsize);
    #[cfg(unix)]
    #[async_trait::async_trait]
    impl linea_core::youtube::Searcher for Counted {
        async fn search(&self, _: &str) -> Result<Vec<linea_core::youtube::SearchResult>, linea_core::youtube::SearchError> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Vec::new())
        }
    }

    /// `AppContext::new` takes its fetcher from here: offline, the given file and never yt-dlp nor
    /// the YouTube search; otherwise YouTube's video search finds, and the on-demand yt-dlp of
    /// `<cache>/bin` downloads.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_switch_decides_the_fetcher() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let cache = tempfile::tempdir().unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let mark = cache.path().join("ran");
        std::fs::write(bin.join("yt-dlp"), format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(bin.join("yt-dlp"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let searches = Arc::new(Counted(AtomicUsize::new(0)));
        let searcher: Arc<dyn linea_core::youtube::Searcher> = searches.clone();
        let ytdlp = Arc::new(OnDemandYtDlp::new(cache.path().to_path_buf()));
        let fetcher = |offline: Option<&str>| sync_fetcher(offline, ytdlp.clone(), AudioSlot::default(), searcher.clone());
        let offline = fetcher(Some("1"));
        assert_eq!(video_subtitles(Some("1"), ytdlp.clone(), CaptionSlot::default()).subtitles("OA2YUsJyQI0", "en").await.unwrap(), [""; 0]);
        assert_eq!(offline.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap(), None);
        assert_eq!(searches.0.load(Ordering::SeqCst), 0, "offline: no YouTube search");
        assert!(!mark.exists(), "offline: yt-dlp never runs");
        let online = fetcher(None);
        assert_eq!(online.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap(), None);
        assert_eq!(searches.0.load(Ordering::SeqCst), 1, "online: YouTube's video search finds");
        assert!(!mark.exists(), "online: yt-dlp does not search");
        let dir = tempfile::tempdir().unwrap();
        let _ = online.download("OA2YUsJyQI0", dir.path()).await;
        assert!(mark.exists(), "online: yt-dlp downloads");
        std::fs::remove_file(&mark).unwrap();
        let _ = video_subtitles(None, ytdlp.clone(), CaptionSlot::default()).subtitles("OA2YUsJyQI0", "en").await;
        assert!(mark.exists(), "online: yt-dlp gets the captions");
    }
}
