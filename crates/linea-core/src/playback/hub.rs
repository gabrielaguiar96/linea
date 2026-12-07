use serde::Serialize;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use super::active_line::active_line_index;
use super::now_playing::{NowPlaying, NowPlayingSource};
use crate::artwork::ArtworkProvider;
use crate::lyrics::{ResolutionOrigin, Resolver};
use crate::types::LyricDocument;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsStatus {
    Idle,
    Loading,
    Found,
    NotFound,
    /// A lyric source failed (network, timeout); trying again in the background.
    Retrying,
}

/// Wait before retry `attempt` (0-based): 2, 4, 8, 16 s, then every 30 s while the track plays.
pub(crate) fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((2u64 << attempt.min(4)).min(30))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsState {
    pub status: LyricsStatus,
    pub origin: Option<ResolutionOrigin>,
    pub document: Option<LyricDocument>,
}

impl LyricsState {
    pub fn idle() -> Self {
        Self { status: LyricsStatus::Idle, origin: None, document: None }
    }
    fn loading() -> Self {
        Self { status: LyricsStatus::Loading, origin: None, document: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtworkStatus {
    /// No track, or no cover provider.
    Idle,
    Loading,
    Found,
    /// The catalog has no cover (or the lookup failed and is being retried): the no-cover design.
    None,
}

/// The current track's album cover: an https URL the UI turns into `data:` (command `artwork_data_url`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkState {
    pub status: ArtworkStatus,
    pub url: Option<String>,
}

impl ArtworkState {
    pub fn idle() -> Self {
        Self { status: ArtworkStatus::Idle, url: None }
    }
    fn loading() -> Self {
        Self { status: ArtworkStatus::Loading, url: None }
    }
}

/// Everything the UI and the control CLI need, read at one instant.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub now_playing: Option<NowPlaying>,
    pub position_ms: Option<u64>,
    pub lyrics: LyricsState,
    pub active_line: Option<usize>,
    pub artwork: ArtworkState,
}

/// The track being followed and its lyrics. `epoch` is bumped on every track change, under
/// the same lock as `key`, and a resolution only lands if its epoch is still current.
struct Current {
    key: Option<String>,
    epoch: u64,
    lyrics: LyricsState,
    artwork: ArtworkState,
}

struct Shared {
    source: Arc<dyn NowPlayingSource>,
    resolver: Arc<Resolver>,
    artwork: Option<Arc<dyn ArtworkProvider>>,
    current: Mutex<Current>,
}

impl Shared {
    fn current(&self) -> std::sync::MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Follows the one clock-owning source, resolves lyrics on track change, and answers
/// "what is the state now". Cheap to clone.
#[derive(Clone)]
pub struct PlaybackHub {
    shared: Arc<Shared>,
}

impl PlaybackHub {
    /// A hub without covers (`artwork` stays idle).
    pub fn new(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>) -> Self {
        Self::build(source, resolver, None)
    }

    /// A hub that also finds the album cover of each track.
    pub fn with_artwork(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, artwork: Arc<dyn ArtworkProvider>) -> Self {
        Self::build(source, resolver, Some(artwork))
    }

    fn build(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, artwork: Option<Arc<dyn ArtworkProvider>>) -> Self {
        let current = Current { key: None, epoch: 0, lyrics: LyricsState::idle(), artwork: ArtworkState::idle() };
        Self { shared: Arc::new(Shared { source, resolver, artwork, current: Mutex::new(current) }) }
    }

    /// The artwork state for a track that has no resolution yet.
    fn pending_artwork(&self, has_track: bool) -> ArtworkState {
        if has_track && self.shared.artwork.is_some() {
            ArtworkState::loading()
        } else {
            ArtworkState::idle()
        }
    }

    /// Detect a track change and start resolving its lyrics, then report the state.
    pub async fn tick(&self, now_ms: u64) -> AppState {
        let np = self.shared.source.current();
        let key = np.as_ref().map(NowPlaying::track_key);
        let changed_epoch = {
            let mut current = self.shared.current();
            if current.key == key {
                None
            } else {
                current.key = key.clone();
                current.epoch += 1;
                current.lyrics = if key.is_some() { LyricsState::loading() } else { LyricsState::idle() };
                current.artwork = self.pending_artwork(key.is_some());
                Some(current.epoch)
            }
        };
        if let (Some(epoch), Some(np)) = (changed_epoch, np) {
            tokio::spawn(resolve_with_retry(Arc::downgrade(&self.shared), epoch, np.to_request()));
            if let Some(provider) = self.shared.artwork.clone() {
                tokio::spawn(resolve_artwork(Arc::downgrade(&self.shared), provider, epoch, np.title.clone(), np.artist.clone()));
            }
        }
        self.state(now_ms)
    }

    pub fn state(&self, now_ms: u64) -> AppState {
        let now_playing = self.shared.source.current();
        let position_ms = now_playing.as_ref().map(|np| np.position_now(now_ms));
        // The source is read live, the lyrics follow at the next tick: between the two, never pair
        // a track with the previous track's lyrics.
        let key = now_playing.as_ref().map(NowPlaying::track_key);
        let (lyrics, artwork) = {
            let current = self.shared.current();
            match &key {
                _ if current.key == key => (current.lyrics.clone(), current.artwork.clone()),
                Some(_) => (LyricsState::loading(), self.pending_artwork(true)),
                None => (LyricsState::idle(), ArtworkState::idle()),
            }
        };
        let active_line = match (&lyrics.document, position_ms) {
            (Some(doc), Some(position)) => active_line_index(doc, position),
            _ => None,
        };
        AppState { now_playing, position_ms, lyrics, active_line, artwork }
    }
}

/// Resolve the lyrics of the track at `epoch`; on a source failure, try again with backoff
/// while that track is still the current one. Holds only a `Weak`, so a dropped hub stops it.
async fn resolve_with_retry(shared: Weak<Shared>, epoch: u64, request: crate::types::LyricsTrackRequest) {
    let mut attempt = 0;
    loop {
        let Some(strong) = shared.upgrade() else { return };
        let resolution = strong.resolver.resolve(&request).await;
        let retry = resolution.document.is_none() && resolution.provider_failed;
        {
            let mut current = strong.current();
            if current.epoch != epoch {
                return; // the track changed while we were resolving
            }
            let status = match (&resolution.document, retry) {
                (Some(_), _) => LyricsStatus::Found,
                (None, true) => LyricsStatus::Retrying,
                (None, false) => LyricsStatus::NotFound,
            };
            current.lyrics = LyricsState { status, origin: Some(resolution.origin), document: resolution.document };
        }
        drop(strong);
        if !retry {
            return;
        }
        tokio::time::sleep(retry_delay(attempt)).await;
        attempt = attempt.saturating_add(1);
        match shared.upgrade() {
            Some(strong) if strong.current().epoch == epoch => {}
            _ => return, // the hub is gone, or so is the track
        }
    }
}

/// Find the cover of the track at `epoch`; on a failed lookup, show the no-cover design and try
/// again with the lyrics' backoff while the track is still current.
async fn resolve_artwork(shared: Weak<Shared>, provider: Arc<dyn ArtworkProvider>, epoch: u64, title: String, artist: String) {
    let mut attempt = 0;
    loop {
        let found = provider.cover(&title, &artist).await;
        let Some(strong) = shared.upgrade() else { return };
        let retry = {
            let mut current = strong.current();
            if current.epoch != epoch {
                return;
            }
            current.artwork = match &found {
                Ok(Some(url)) => ArtworkState { status: ArtworkStatus::Found, url: Some(url.clone()) },
                Ok(None) | Err(_) => ArtworkState { status: ArtworkStatus::None, url: None },
            };
            found.is_err()
        };
        drop(strong);
        if !retry {
            return;
        }
        tokio::time::sleep(retry_delay(attempt)).await;
        attempt = attempt.saturating_add(1);
        match shared.upgrade() {
            Some(strong) if strong.current().epoch == epoch => {}
            _ => return,
        }
    }
}
