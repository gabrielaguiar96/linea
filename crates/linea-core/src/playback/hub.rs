use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::active_line::active_line_index;
use super::now_playing::{NowPlaying, NowPlayingSource};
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

/// Everything the UI and the control CLI need, read at one instant.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub now_playing: Option<NowPlaying>,
    pub position_ms: Option<u64>,
    pub lyrics: LyricsState,
    pub active_line: Option<usize>,
}

struct Shared {
    source: Arc<dyn NowPlayingSource>,
    resolver: Arc<Resolver>,
    /// Bumped on every track change; a resolution only lands if its epoch is still current.
    epoch: AtomicU64,
    current: Mutex<(Option<String>, LyricsState)>,
}

/// Follows the one clock-owning source, resolves lyrics on track change, and answers
/// "what is the state now". Cheap to clone.
#[derive(Clone)]
pub struct PlaybackHub {
    shared: Arc<Shared>,
}

impl PlaybackHub {
    pub fn new(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>) -> Self {
        Self {
            shared: Arc::new(Shared {
                source,
                resolver,
                epoch: AtomicU64::new(0),
                current: Mutex::new((None, LyricsState::idle())),
            }),
        }
    }

    /// Detect a track change and start resolving its lyrics, then report the state.
    pub async fn tick(&self, now_ms: u64) -> AppState {
        let np = self.shared.source.current();
        let key = np.as_ref().map(NowPlaying::track_key);
        let changed = {
            let mut current = self.shared.current.lock().unwrap_or_else(|e| e.into_inner());
            if current.0 == key {
                false
            } else {
                current.0 = key.clone();
                current.1 = if key.is_some() { LyricsState::loading() } else { LyricsState::idle() };
                true
            }
        };
        if changed {
            let epoch = self.shared.epoch.fetch_add(1, Ordering::SeqCst) + 1;
            if let Some(np) = np {
                let shared = self.shared.clone();
                tokio::spawn(async move {
                    let request = np.to_request();
                    let mut attempt = 0;
                    loop {
                        let resolution = shared.resolver.resolve(&request).await;
                        if shared.epoch.load(Ordering::SeqCst) != epoch {
                            return; // the track changed while we were resolving
                        }
                        let retry = resolution.document.is_none() && resolution.provider_failed;
                        let status = match (&resolution.document, retry) {
                            (Some(_), _) => LyricsStatus::Found,
                            (None, true) => LyricsStatus::Retrying,
                            (None, false) => LyricsStatus::NotFound,
                        };
                        {
                            let mut current = shared.current.lock().unwrap_or_else(|e| e.into_inner());
                            current.1 = LyricsState { status, origin: Some(resolution.origin), document: resolution.document };
                        }
                        if !retry {
                            return;
                        }
                        tokio::time::sleep(retry_delay(attempt)).await;
                        attempt = attempt.saturating_add(1);
                        if shared.epoch.load(Ordering::SeqCst) != epoch {
                            return; // no retry for a track that is gone
                        }
                    }
                });
            }
        }
        self.state(now_ms)
    }

    pub fn state(&self, now_ms: u64) -> AppState {
        let now_playing = self.shared.source.current();
        let position_ms = now_playing.as_ref().map(|np| np.position_now(now_ms));
        let lyrics = self.shared.current.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
        let active_line = match (&lyrics.document, position_ms) {
            (Some(doc), Some(position)) => active_line_index(doc, position),
            _ => None,
        };
        AppState { now_playing, position_ms, lyrics, active_line }
    }
}
