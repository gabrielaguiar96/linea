//! The sync's audio in the control build when `LINEA_SYNC_OFFLINE=1`: the file the control server
//! was given, in place of YouTube, so that tests never reach the network.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use linea_sync::fetch::{AudioFetcher, FetchError, OnDemandYtDlp, SourceKind};
use sha2::{Digest, Sha256};

/// The audio file the control server was given for the sync; `None` until then.
pub type AudioSlot = Arc<Mutex<Option<PathBuf>>>;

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

/// The sync's audio fetcher for `LINEA_SYNC_OFFLINE` = `offline` (see [`audio_source`]).
pub fn sync_fetcher(offline: Option<&str>, cache: PathBuf, slot: AudioSlot) -> Arc<dyn AudioFetcher> {
    match audio_source(offline) {
        AudioSource::Local => Arc::new(LocalAudio::new(slot)),
        AudioSource::YouTube => Arc::new(OnDemandYtDlp::new(cache)),
    }
}

/// Serves the file in the slot: `find` names its audio while it is set and finds nothing otherwise
/// (the session then ends in `no-equivalent`); `download` writes a copy, because the session deletes
/// what it downloads, and only of the audio `find` named. It never runs yt-dlp.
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
        let Some(file) = self.given() else { return Ok(None) };
        Ok(Some(local_id(&tokio::fs::read(&file).await?)))
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let file = self.given().ok_or_else(|| FetchError::Failed("no local audio was given".into()))?;
        // The bytes checked are the bytes written: the slot may have changed since `find`.
        let audio = tokio::fs::read(&file).await?;
        if local_id(&audio) != video_id {
            return Err(FetchError::Failed(format!("the local audio is no longer {video_id}")));
        }
        let copy = match file.extension() {
            Some(ext) => dir.join(format!("{video_id}.{}", ext.to_string_lossy())),
            None => dir.join(video_id),
        };
        tokio::fs::write(&copy, &audio).await?;
        Ok(copy)
    }
}

impl LocalAudio {
    fn given(&self) -> Option<PathBuf> {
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
        *slot.lock().unwrap() = Some(fixture.clone());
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
            let local = LocalAudio::new(Arc::new(Mutex::new(Some(file.to_path_buf()))));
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
        *slot.lock().unwrap() = Some(first.clone());
        let id = local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap();
        *slot.lock().unwrap() = Some(second);
        let session_dir = tempfile::tempdir().unwrap();
        assert!(matches!(local.download(&id, session_dir.path()).await, Err(FetchError::Failed(_))));
        assert_eq!(std::fs::read_dir(session_dir.path()).unwrap().count(), 0, "nothing was copied");
        // Back to the audio that was found: served.
        *slot.lock().unwrap() = Some(first);
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(std::fs::read(file).unwrap(), b"first audio");
    }

    #[tokio::test]
    async fn a_file_without_extension_is_copied_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = dir.path().join("fixture");
        std::fs::write(&fixture, b"audio bytes").unwrap();
        let local = LocalAudio::new(Arc::new(Mutex::new(Some(fixture))));
        let id = local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap();
        let session_dir = tempfile::tempdir().unwrap();
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join(&id), "no trailing dot");
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
    }

    /// `AppContext::new` takes its fetcher from here: offline, the given file and never yt-dlp;
    /// otherwise the on-demand yt-dlp of `<cache>/bin`.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_switch_decides_the_fetcher() {
        use std::os::unix::fs::PermissionsExt;
        let cache = tempfile::tempdir().unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let mark = cache.path().join("ran");
        std::fs::write(bin.join("yt-dlp"), format!("#!/bin/sh\ntouch '{}'\n", mark.display())).unwrap();
        std::fs::set_permissions(bin.join("yt-dlp"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let find = |offline: Option<&str>| {
            let fetcher = sync_fetcher(offline, cache.path().to_path_buf(), AudioSlot::default());
            async move { fetcher.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await }
        };
        assert_eq!(find(Some("1")).await.unwrap(), None);
        assert!(!mark.exists(), "offline: yt-dlp never runs");
        let _ = find(None).await;
        assert!(mark.exists(), "online: the search runs yt-dlp");
    }
}
