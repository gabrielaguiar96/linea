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

/// Serves the file in the slot: `find` names it while it is set and finds nothing otherwise (the
/// session then ends in `no-equivalent`); `download` copies it, because the session deletes what it
/// downloads. It never runs yt-dlp.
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
        let audio = tokio::fs::read(&file).await?;
        Ok(Some(local_id(&file, &audio)))
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let file = self.given().ok_or_else(|| FetchError::Failed("no local audio was given".into()))?;
        let copy = match file.extension() {
            Some(ext) => dir.join(format!("{video_id}.{}", ext.to_string_lossy())),
            None => dir.join(video_id),
        };
        tokio::fs::copy(&file, &copy).await?;
        Ok(copy)
    }
}

impl LocalAudio {
    fn given(&self) -> Option<PathBuf> {
        self.file.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// The words heard are kept under this id, so it names the audio, not the file:
/// `local-<first 9 characters of the stem>-<first 16 hex digits of the audio's sha256>`, at most
/// 32 characters, with what is not a letter, a digit, `-` or `_` in the stem turned into `_`.
fn local_id(file: &Path, audio: &[u8]) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let readable: String = stem.chars().take(9).map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let digest: String = Sha256::digest(audio).iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("local-{readable}-{digest}")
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
        assert!(id.starts_with("local-sync_fix") && id.len() <= 32, "{id}");
        let session_dir = tempfile::tempdir().unwrap();
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join(format!("{id}.m4a")));
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
        assert!(fixture.exists(), "the given file stays");
    }

    /// The id keys the words heard: two files never share one, however alike their names are, and
    /// the same audio always gets the same one.
    #[tokio::test]
    async fn the_id_is_the_audio_not_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let name = "an e2e fixture with a long name that runs past the id";
        let (a, b, copy) = (dir.path().join(format!("{name} one.m4a")), dir.path().join(format!("{name} two.m4a")), dir.path().join("copy.m4a"));
        std::fs::write(&a, b"first audio").unwrap();
        std::fs::write(&b, b"second audio").unwrap();
        std::fs::write(&copy, b"first audio").unwrap();
        let id = |file: &Path| {
            let local = LocalAudio::new(Arc::new(Mutex::new(Some(file.to_path_buf()))));
            async move { local.find(SourceKind::App, "t", "a", 1).await.unwrap().unwrap() }
        };
        let (id_a, id_b, id_copy) = (id(&a).await, id(&b).await, id(&copy).await);
        assert_ne!(id_a, id_b);
        assert_eq!(id_a.len(), 32, "{id_a}");
        assert!(id_copy.ends_with(&id_a[id_a.len() - 16..]), "same audio, same words: {id_a} {id_copy}");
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
