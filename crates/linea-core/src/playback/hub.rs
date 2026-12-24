use serde::Serialize;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use super::active_line::active_line_index;
use super::now_playing::{now_ms, NowPlaying, NowPlayingSource};
use super::sync::{with_times, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus};
use crate::artwork::{song_art, ArtworkProvider};
use crate::lyrics::{Resolution, ResolutionOrigin, Resolver};
use crate::player::{PlayerState, YouTubePlayer};
use crate::types::{LyricDocument, LyricLine, LyricsTrackRequest};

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
    /// `Loading`, but the track has lyrics: a source has them, and not all answered yet (`Resolver::resolve_foreseen`).
    #[serde(skip)]
    foreseen: bool,
}

impl LyricsState {
    pub fn idle() -> Self {
        Self { status: LyricsStatus::Idle, origin: None, document: None, sync: None, foreseen: false }
    }
    fn loading() -> Self {
        Self { status: LyricsStatus::Loading, ..Self::idle() }
    }

    /// Whether the track has lyrics is known, though they may still be on their way (`Loading`); so it is with nothing
    /// playing. The opening window waits for this (the app's `opening.rs`).
    pub fn foreseen(&self) -> bool {
        self.foreseen || self.status != LyricsStatus::Loading
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtworkStatus {
    /// No track, or no cover provider.
    Idle,
    Loading,
    Found,
    /// There is no cover (or the catalog's lookup failed and is being retried): the no-cover design.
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
    fn found(url: String) -> Self {
        Self { status: ArtworkStatus::Found, url: Some(url) }
    }
}

/// Who gives a track its cover: one owner by its kind.
enum CoverOwner {
    /// A song of Linea's own player: YouTube Music gives its album's art with it, and nobody is asked.
    Song(String),
    /// Any other track: the catalog. `or`: what a video of Linea's player shows when the catalog has none, its own picture.
    Catalog { or: Option<String> },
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

/// How long found lyrics wait for the source to report the track's duration before the hub says
/// their sync is unavailable (`Unavailable { reason: "no-duration" }`): without a duration no
/// upload can be the track's equivalent (±2 s), and without a status, lyrics without timing would
/// stay grey with nothing saying why. A player reports the length with the title or within a tick
/// or two after it; 5 s is several times that, measured on the tick's clock. A duration that comes
/// later still starts the session, whose statuses replace this one.
pub const DURATION_WAIT_MS: u64 = 5_000;

/// How long a track with no artist is still loading its lyrics, before there are none to be found. Of a song of
/// YouTube Music's Home whose card names none, the page says it ~0.7 s after the song is asked for (measured).
pub const ARTIST_WAIT: Duration = Duration::from_millis(DURATION_WAIT_MS);

/// The track being followed and its lyrics. `epoch` is bumped on every track change, under
/// the same lock as `key`, and a resolution only lands if its epoch is still current.
struct Current {
    key: Option<String>,
    epoch: u64,
    /// When this track was detected: every step of its pipeline is logged in ms since then.
    detected_at: Instant,
    lyrics: LyricsState,
    /// What the lyrics of this track are resolved with (`None` when nothing plays): the retry loop's
    /// request, kept for "Try again" (`PlaybackHub::retry_lyrics`).
    request: Option<LyricsTrackRequest>,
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
        let current = Current { key: None, epoch: 0, detected_at: Instant::now(), lyrics: LyricsState::idle(), request: None, artwork: ArtworkState::idle(), original: None, sync: TrackSync::None };
        Self { shared: Arc::new(Shared { source, resolver, artwork, sync, player, current: Mutex::new(current) }) }
    }

    /// Asks the player, so never under the hub's lock.
    fn cover_owner(&self, np: &NowPlaying) -> CoverOwner {
        let player = self.shared.player.as_ref().filter(|_| np.source == crate::player::SOURCE);
        let picture = player.zip(np.video_id.as_deref()).and_then(|(player, id)| player.picture(id));
        match picture.as_deref().and_then(song_art) {
            Some(art) => CoverOwner::Song(art),
            None => CoverOwner::Catalog { or: picture },
        }
    }

    /// The artwork state for a track that has no resolution yet.
    fn pending_artwork(&self, owner: Option<&CoverOwner>) -> ArtworkState {
        match owner {
            Some(CoverOwner::Song(art)) => ArtworkState::found(art.clone()),
            Some(CoverOwner::Catalog { .. }) if self.shared.artwork.is_some() => ArtworkState::loading(),
            _ => ArtworkState::idle(),
        }
    }

    /// Detect a track change and start resolving its lyrics, then report the state. `now_ms` is
    /// the clock [`DURATION_WAIT_MS`] is measured on. The track is the source's: a player that goes
    /// briefly blank is the reader's to hold (`linea-media`: `Latest`'s grace, and a listed MPRIS
    /// player that misses an answer kept at its last one), so nothing read is a change at once.
    pub async fn tick(&self, now_ms: u64) -> AppState {
        let np = self.shared.source.current();
        let key = np.as_ref().map(NowPlaying::track_key);
        let owner = np.as_ref().map(|np| self.cover_owner(np));
        let changed_epoch = {
            let mut current = self.shared.current();
            if current.key == key {
                start_pending_sync(&self.shared, &mut current, np.as_ref(), Some(now_ms));
                None
            } else {
                current.key = key.clone();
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
                current.request = np.as_ref().map(NowPlaying::to_request);
                current.artwork = self.pending_artwork(owner.as_ref());
                current.original = None;
                current.sync = TrackSync::None; // stops the previous track's session, or drops its pending one
                Some(current.epoch)
            }
        };
        if let (Some(epoch), Some(np)) = (changed_epoch, np) {
            tokio::spawn(resolve_with_retry(Arc::downgrade(&self.shared), epoch, np.to_request()));
            if let (Some(provider), Some(CoverOwner::Catalog { or })) = (self.shared.artwork.clone(), owner) {
                tokio::spawn(resolve_artwork(Arc::downgrade(&self.shared), provider, epoch, np.title.clone(), np.artist.clone(), or));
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
        let owner = now_playing.as_ref().map(|np| self.cover_owner(np));
        let (lyrics, artwork) = {
            let current = self.shared.current();
            match &key {
                _ if current.key == key => (current.lyrics.clone(), current.artwork.clone()),
                Some(_) => (LyricsState::loading(), self.pending_artwork(owner.as_ref())),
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

    /// "Try again": while the current track's lyrics wait for a retry (`Retrying`), resolve them once,
    /// now, with the track's own request, and land the result through the retry loop's path
    /// (`apply_resolution_to`). No second loop: the loop of that track goes on with its backoff, and ends
    /// when it wakes to lyrics no longer `Retrying`. `true` when the lyrics are found; in any other state
    /// nothing is asked and the answer is `false`.
    pub async fn retry_lyrics(&self) -> bool {
        let (epoch, request) = {
            let current = self.shared.current();
            match (&current.request, current.lyrics.status) {
                (Some(request), LyricsStatus::Retrying) => (current.epoch, request.clone()),
                _ => return false,
            }
        };
        tracing::info!(epoch, "lyrics retried now");
        let resolution = self.shared.resolver.resolve(&request).await;
        let live = self.shared.source.current();
        apply_resolution_to(&self.shared, epoch, resolution, live.as_ref());
        let current = self.shared.current();
        current.epoch == epoch && current.lyrics.status == LyricsStatus::Found
    }
}

/// Milliseconds since `instant`: the pipeline's one clock, read from the track's detection.
pub(crate) fn since(instant: Instant) -> u64 {
    instant.elapsed().as_millis() as u64
}

/// Resolve the lyrics of the track at `epoch`; on a source failure, try again with backoff
/// while that track is still the current one and its lyrics still wait for a retry (`Retrying`: lyrics
/// found by "Try again", `PlaybackHub::retry_lyrics`, end the loop). Holds only a `Weak`, so a dropped
/// hub stops it. Each result lands through `apply_resolution_to`.
async fn resolve_with_retry(shared: Weak<Shared>, epoch: u64, request: LyricsTrackRequest) {
    if request.artist.trim().is_empty() {
        // Nothing is found without one. A player may say it just after the title, and then it is another track.
        tokio::time::sleep(ARTIST_WAIT).await;
    }
    let mut attempt = 0;
    loop {
        let Some(strong) = shared.upgrade() else { return };
        let foreseen = || {
            let mut current = strong.current();
            if current.epoch == epoch {
                current.lyrics.foreseen = true;
            }
        };
        let resolution = strong.resolver.resolve_foreseen(&request, foreseen).await;
        // The duration the sync needs is read now: players often report it after the title.
        let live = strong.source.current();
        let retry = apply_resolution_to(&strong, epoch, resolution, live.as_ref());
        drop(strong);
        if !retry {
            return;
        }
        tokio::time::sleep(retry_delay(attempt)).await;
        attempt = attempt.saturating_add(1);
        match shared.upgrade() {
            Some(strong) if still_retrying(&strong.current(), epoch) => {}
            _ => return, // the hub is gone, or so is the track, or its lyrics were found meanwhile
        }
    }
}

/// Whether the lyrics of the track at `epoch` still wait for a retry.
fn still_retrying(current: &Current, epoch: u64) -> bool {
    current.epoch == epoch && current.lyrics.status == LyricsStatus::Retrying
}

/// Lands one resolution of the lyrics of the track at `epoch`, the loop's and "Try again"'s alike: the
/// lyrics are shown at once and their audio sync is started (or left pending) under the same lock.
/// `live` is the source's track as read when the resolution came back. It lands only while the lyrics of
/// that track are still unsettled (`Loading` or `Retrying`), so a late result, the loop's or the button's,
/// never turns found lyrics back into a retry. `true` while the lyrics are to be tried again (a source
/// failed and found nothing).
fn apply_resolution_to(shared: &Arc<Shared>, epoch: u64, resolution: Resolution, live: Option<&NowPlaying>) -> bool {
    let mut current = shared.current();
    if current.epoch != epoch {
        return false; // the track changed while we were resolving
    }
    if !matches!(current.lyrics.status, LyricsStatus::Loading | LyricsStatus::Retrying) {
        return false; // already settled by the other path
    }
    let retry = resolution.document.is_none() && resolution.provider_failed;
    let status = match (&resolution.document, retry) {
        (Some(_), _) => LyricsStatus::Found,
        (None, true) => LyricsStatus::Retrying,
        (None, false) => LyricsStatus::NotFound,
    };
    if let Some(document) = &resolution.document {
        current.original = Some(document.clone());
        if shared.sync.is_some() {
            current.sync = TrackSync::Pending { lines: document.lines.clone(), waiting_since: None };
        }
        start_pending_sync(shared, &mut current, live, None);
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
    current.lyrics = LyricsState { status, origin: Some(resolution.origin), document: resolution.document, ..LyricsState::idle() };
    retry
}

/// Find the cover of the track at `epoch`, or `or` when the catalog has none; on a failed lookup, show the no-cover design
/// and try again with the lyrics' backoff while the track is still current.
async fn resolve_artwork(shared: Weak<Shared>, provider: Arc<dyn ArtworkProvider>, epoch: u64, title: String, artist: String, or: Option<String>) {
    let mut attempt = 0;
    loop {
        let found = provider.cover(&title, &artist).await;
        let Some(strong) = shared.upgrade() else { return };
        let retry = {
            let mut current = strong.current();
            if current.epoch != epoch {
                return;
            }
            let cover = found.as_ref().ok().and_then(|cover| cover.as_ref().or(or.as_ref()));
            current.artwork = cover.map_or(ArtworkState { status: ArtworkStatus::None, url: None }, |url| ArtworkState::found(url.clone()));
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

    /// Lands `resolution` as a resolution of the track at `epoch` would (the loop's and "Try again"'s path).
    pub(super) fn apply_resolution(&self, epoch: u64, resolution: Resolution, live: Option<&NowPlaying>) -> bool {
        apply_resolution_to(&self.shared, epoch, resolution, live)
    }
}
