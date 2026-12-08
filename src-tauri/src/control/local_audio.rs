//! The sync's audio in the control build when `LINEA_SYNC_OFFLINE=1`: the file the control server
//! was given, in place of YouTube, so that tests never reach the network.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use linea_sync::fetch::{AudioFetcher, FetchError, SourceKind};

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
        Ok(self.given().as_deref().map(local_id))
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let file = self.given().ok_or_else(|| FetchError::Failed("no local audio was given".into()))?;
        let ext = file.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let copy = dir.join(format!("{video_id}.{ext}"));
        tokio::fs::copy(&file, &copy).await?;
        Ok(copy)
    }
}

impl LocalAudio {
    fn given(&self) -> Option<PathBuf> {
        self.file.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// `local-<file stem>`, with what is not a letter, a digit, `-` or `_` turned into `_` (the words
/// heard are kept under this id) and at most 32 characters.
fn local_id(file: &Path) -> String {
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let safe: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    format!("local-{safe}").chars().take(32).collect()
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
        assert_eq!(id, "local-sync_fixture");
        let session_dir = tempfile::tempdir().unwrap();
        let file = local.download(&id, session_dir.path()).await.unwrap();
        assert_eq!(file, session_dir.path().join("local-sync_fixture.m4a"), "the extension tells the decoder the format");
        assert_eq!(std::fs::read(&file).unwrap(), b"audio bytes");
        assert!(fixture.exists(), "the given file stays");
    }
}
