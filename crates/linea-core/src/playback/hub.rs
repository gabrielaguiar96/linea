use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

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
                    let resolution = shared.resolver.resolve(&np.to_request()).await;
                    if shared.epoch.load(Ordering::SeqCst) != epoch {
                        return; // the track changed while we were resolving
                    }
                    let status = if resolution.document.is_some() { LyricsStatus::Found } else { LyricsStatus::NotFound };
                    let mut current = shared.current.lock().unwrap_or_else(|e| e.into_inner());
                    current.1 = LyricsState { status, origin: Some(resolution.origin), document: resolution.document };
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
