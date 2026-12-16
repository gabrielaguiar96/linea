use serde::Serialize;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use super::active_line::active_line_index;
use super::now_playing::{now_ms, NowPlaying, NowPlayingSource};
use super::sync::{with_times, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus};
use crate::artwork::ArtworkProvider;
use crate::lyrics::{ResolutionOrigin, Resolver};
use crate::player::{PlayerState, YouTubePlayer};
use crate::types::{LyricDocument, LyricLine};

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
    /// The audio sync of these lyrics; `None` while no session runs for this track.
    pub sync: Option<SyncStatus>,
}

impl LyricsState {
    pub fn idle() -> Self {
        Self { status: LyricsStatus::Idle, origin: None, document: None, sync: None }
    }
    fn loading() -> Self {
        Self { status: LyricsStatus::Loading, origin: None, document: None, sync: None }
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
    /// Linea's own YouTube player; `None` when the app has none.
    pub player: Option<PlayerState>,
}

/// What a hub does besides lyrics: each part is optional.
#[derive(Default)]
pub struct HubOptions {
    /// Finds the album cover of each track (`artwork` stays idle without it).
    pub artwork: Option<Arc<dyn ArtworkProvider>>,
    /// Syncs the found lyrics to the track's audio: one session per track, started when its lyrics
    /// are found, never awaited by them.
    pub sync: Option<Arc<dyn SyncProvider>>,
    /// Linea's own YouTube player, whose state goes in `AppState.player`.
    pub player: Option<Arc<YouTubePlayer>>,
}

/// How long the followed track may be missing from the source (it reads nothing) and still be the
/// same track when it comes back: its epoch, its lyrics and its audio sync session are kept. Past
/// this, nothing playing is a track change. A different track is a change at once, whenever it
/// comes. The UI follows the source live (`state`), so it shows nothing playing meanwhile.
pub const TRACK_GONE_AFTER_MS: u64 = 60_000;

/// How long found lyrics wait for the source to report the track's duration before the hub says
/// their sync is unavailable (`Unavailable { reason: "no-duration" }`): without a duration no
/// upload can be the track's equivalent (±2 s), and without a status, lyrics without timing would
/// stay grey with nothing saying why. A player reports the length with the title or within a tick
/// or two after it; 5 s is several times that, measured on the tick's clock. A duration that comes
/// later still starts the session, whose statuses replace this one.
pub const DURATION_WAIT_MS: u64 = 5_000;

/// The track being followed and its lyrics. `epoch` is bumped on every track change, under
/// the same lock as `key`, and a resolution only lands if its epoch is still current.
struct Current {
    key: Option<String>,
    /// Since when (the tick's clock) the source has read nothing while `key` is a track; `None`
    /// while it reads one. See [`TRACK_GONE_AFTER_MS`].
    gone_since: Option<u64>,
    epoch: u64,
    /// When this track was detected: every step of its pipeline is logged in ms since then.
    detected_at: Instant,
    lyrics: LyricsState,
    artwork: ArtworkState,
    /// The lyrics as found, before any sync times: every `Times` is applied to these.
    original: Option<LyricDocument>,
    /// The audio sync of this track; replacing it stops a running session.
    sync: TrackSync,
}

enum TrackSync {
    /// No session: no lyrics found yet, or no sync provider.
    None,
    /// The found lyrics' lines wait for the track's duration to start their session; `waiting_since`
    /// is the tick's clock when a tick first saw them wait (see [`DURATION_WAIT_MS`]).
    Pending { lines: Vec<LyricLine>, waiting_since: Option<u64> },
    /// Held for its `Drop`, which stops the session.
    Running { _task: SyncTask },
}

/// The task that applies one session's updates. Dropping it (track change, hub gone) aborts the
/// task, which drops the session's receiver, which stops the session.
struct SyncTask(tokio::task::AbortHandle);

impl Drop for SyncTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Shared {
    source: Arc<dyn NowPlayingSource>,
    resolver: Arc<Resolver>,
    artwork: Option<Arc<dyn ArtworkProvider>>,
    sync: Option<Arc<dyn SyncProvider>>,
    player: Option<Arc<YouTubePlayer>>,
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
        Self::with_options(source, resolver, HubOptions::default())
    }

    /// A hub that also finds the album cover of each track.
    pub fn with_artwork(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, artwork: Arc<dyn ArtworkProvider>) -> Self {
        Self::with_options(source, resolver, HubOptions { artwork: Some(artwork), ..HubOptions::default() })
    }

    /// A hub that also syncs the found lyrics to the track's audio.
    pub fn with_sync(
        source: Arc<dyn NowPlayingSource>,
        resolver: Arc<Resolver>,
        artwork: Option<Arc<dyn ArtworkProvider>>,
        sync: Arc<dyn SyncProvider>,
    ) -> Self {
        Self::with_options(source, resolver, HubOptions { artwork, sync: Some(sync), player: None })
    }

    pub fn with_options(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, options: HubOptions) -> Self {
        let HubOptions { artwork, sync, player } = options;
        let current = Current { key: None, gone_since: None, epoch: 0, detected_at: Instant::now(), lyrics: LyricsState::idle(), artwork: ArtworkState::idle(), original: None, sync: TrackSync::None };
        Self { shared: Arc::new(Shared { source, resolver, artwork, sync, player, current: Mutex::new(current) }) }
    }

    /// The artwork state for a track that has no resolution yet.
    fn pending_artwork(&self, has_track: bool) -> ArtworkState {
        if has_track && self.shared.artwork.is_some() {
            ArtworkState::loading()
        } else {
            ArtworkState::idle()
        }
    }

    /// Detect a track change and start resolving its lyrics, then report the state. `now_ms` is
    /// the clock [`TRACK_GONE_AFTER_MS`] is measured on.
    pub async fn tick(&self, now_ms: u64) -> AppState {
        let np = self.shared.source.current();
        let read = np.as_ref().map(NowPlaying::track_key);
        let changed_epoch = {
            let mut current = self.shared.current();
            let key = followed(&mut current, read, now_ms);
            if current.key == key {
                start_pending_sync(&self.shared, &mut current, np.as_ref(), Some(now_ms));
                None
            } else {
                current.key = key.clone();
                current.gone_since = None;
                current.epoch += 1;
                current.detected_at = Instant::now();
                if let Some(np) = &np {
                    tracing::info!(
                        epoch = current.epoch,
                        source = %np.source,
                        title = %np.title,
                        artist = %np.artist,
                        duration_ms = ?np.duration_ms,
                        video_id = ?np.video_id,
                        "track detected"
                    );
                }
                current.lyrics = if key.is_some() { LyricsState::loading() } else { LyricsState::idle() };
                current.artwork = self.pending_artwork(key.is_some());
                current.original = None;
                current.sync = TrackSync::None; // stops the previous track's session, or drops its pending one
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
        // Read outside the hub's lock: the two locks never nest.
        let player = self.shared.player.as_ref().map(|player| player.state());
        AppState { now_playing, position_ms, lyrics, active_line, artwork, player }
    }
}

/// The track the hub follows after the source read `read` at `now_ms`: the source's own track,
/// except that nothing read while a track is followed keeps that track for [`TRACK_GONE_AFTER_MS`]
/// (`gone_since` counts it). Logs when the track goes, comes back, and is given up.
fn followed(current: &mut Current, read: Option<String>, now_ms: u64) -> Option<String> {
    match (read, &current.key) {
        (None, Some(_)) => {
            if current.gone_since.is_none() {
                tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), "track missing from the source");
                current.gone_since = Some(now_ms);
            }
            let gone_ms = now_ms.saturating_sub(current.gone_since.unwrap_or(now_ms));
            if gone_ms < TRACK_GONE_AFTER_MS {
                return current.key.clone();
            }
            tracing::info!(epoch = current.epoch, gone_ms, "track gone");
            None
        }
        (read, _) => {
            if let Some(since) = current.gone_since.take() {
                let kept = read.is_some() && read == current.key;
                tracing::info!(epoch = current.epoch, gone_ms = now_ms.saturating_sub(since), kept, "track back in the source");
            }
            read
        }
    }
}

/// Milliseconds since `instant`: the pipeline's one clock, read from the track's detection.
pub(crate) fn since(instant: Instant) -> u64 {
    instant.elapsed().as_millis() as u64
}

/// Resolve the lyrics of the track at `epoch`; on a source failure, try again with backoff
/// while that track is still the current one. Holds only a `Weak`, so a dropped hub stops it.
/// Found lyrics are shown at once, and their audio sync is started (or left pending) under the same lock.
async fn resolve_with_retry(shared: Weak<Shared>, epoch: u64, request: crate::types::LyricsTrackRequest) {
    let mut attempt = 0;
    loop {
        let Some(strong) = shared.upgrade() else { return };
        let resolution = strong.resolver.resolve(&request).await;
        // The duration the sync needs is read now: players often report it after the title.
        let live = strong.source.current();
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
            if let Some(document) = &resolution.document {
                current.original = Some(document.clone());
                if strong.sync.is_some() {
                    current.sync = TrackSync::Pending { lines: document.lines.clone(), waiting_since: None };
                }
                start_pending_sync(&strong, &mut current, live.as_ref(), None);
            }
            tracing::info!(
                epoch,
                at_ms = since(current.detected_at),
                status = ?status,
                origin = ?resolution.origin,
                synced = ?resolution.document.as_ref().map(|d| d.synced),
                lines = resolution.document.as_ref().map_or(0, |d| d.lines.len()),
                "lyrics resolved"
            );
            current.lyrics = LyricsState { status, origin: Some(resolution.origin), document: resolution.document, sync: None };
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
            match &found {
                Ok(cover) => tracing::info!(epoch, at_ms = since(current.detected_at), found = cover.is_some(), "artwork resolved"),
                Err(error) => tracing::warn!(epoch, at_ms = since(current.detected_at), %error, "artwork lookup failed; trying again"),
            }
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

/// Starts the pending sync of the current track's found lyrics once its duration is known (the
/// equivalent upload is the one within ±2 s of it), under the lock that holds the current epoch.
/// `np` is the source's live track: it counts only while it is still the current track. Called
/// when the lyrics land (`now_ms` `None`: no tick's clock there) and on every tick after that
/// (`now_ms`, the tick's clock), until the session starts or the track goes. A tick that finds the
/// duration still unknown [`DURATION_WAIT_MS`] after the first tick that saw the lyrics wait says
/// the sync is unavailable, once; the lyrics keep waiting for a duration.
fn start_pending_sync(shared: &Arc<Shared>, current: &mut Current, np: Option<&NowPlaying>, now_ms: Option<u64>) {
    let TrackSync::Pending { lines, waiting_since } = &mut current.sync else { return };
    let (Some(provider), Some(np)) = (shared.sync.as_ref(), np) else { return };
    if current.key.as_deref() != Some(np.track_key().as_str()) {
        return;
    }
    // A player that reports 0 has not read the duration yet.
    let Some(duration_ms) = np.duration_ms.filter(|&d| d > 0) else {
        let Some(now_ms) = now_ms else { return };
        let waiting = *waiting_since.get_or_insert(now_ms);
        if now_ms.saturating_sub(waiting) >= DURATION_WAIT_MS && current.lyrics.sync.is_none() {
            tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), waited_ms = now_ms - waiting, "sync unavailable: no duration");
            current.lyrics.sync = Some(SyncStatus::Unavailable { reason: "no-duration".into() });
        }
        return;
    };
    let request = SyncRequestCore {
        source: np.source.clone(),
        title: np.title.clone(),
        artist: np.artist.clone(),
        duration_ms,
        lines: lines.clone(),
        video_id: np.video_id.clone(),
        detected_at: current.detected_at,
    };
    tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), duration_ms, video_id = ?np.video_id, "sync session started");
    // The session's statuses replace a "no-duration" said while it waited.
    current.lyrics.sync = None;
    let updates = provider.start(request, playhead(Arc::downgrade(shared)));
    let task = SyncTask(tokio::spawn(follow_sync(Arc::downgrade(shared), current.epoch, updates)).abort_handle());
    current.sync = TrackSync::Running { _task: task };
}

/// The position of the track playing now, at the wall clock the app ticks with, read through a
/// `Weak` (a session never keeps the hub alive) and without the hub's lock. `None` when nothing
/// plays or the hub is gone.
fn playhead(shared: Weak<Shared>) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
    Arc::new(move || shared.upgrade()?.source.current().map(|np| np.position_now(now_ms())))
}

/// Applies the session's updates while its track is current. The hub aborts this task on a track
/// change, which drops `updates` and so stops the session.
async fn follow_sync(shared: Weak<Shared>, epoch: u64, mut updates: mpsc::Receiver<SyncEvent>) {
    while let Some(event) = updates.recv().await {
        let Some(strong) = shared.upgrade() else { return };
        if !land_sync(&strong, epoch, event) {
            return;
        }
    }
}

/// Applies one update of the session of the track at `epoch`; `false` (nothing changed) when that
/// track is no longer the current one. `Times` rewrites the shown lyrics from the found ones.
fn land_sync(shared: &Shared, epoch: u64, event: SyncEvent) -> bool {
    let mut current = shared.current();
    if current.epoch != epoch {
        return false;
    }
    match event {
        SyncEvent::Status(status) => current.lyrics.sync = Some(status),
        SyncEvent::Times(times) => {
            if let Some(shown) = current.original.as_ref().and_then(|original| with_times(original, &times)) {
                current.lyrics.document = Some(shown);
            }
        }
    }
    true
}

#[cfg(test)]
impl PlaybackHub {
    /// Delivers `event` as the session of the track at `epoch` would.
    pub(super) fn deliver_sync(&self, epoch: u64, event: SyncEvent) -> bool {
        land_sync(&self.shared, epoch, event)
    }

    pub(super) fn epoch(&self) -> u64 {
        self.shared.current().epoch
    }
}
