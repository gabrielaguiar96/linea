use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use super::active_line::active_line_index;
use super::ahead::{Ahead, Givers, Wanted};
use super::auxiliary::{read, AuxPrefs, Reader, Reading};
use super::bell::Bell;
use super::now_playing::{now_ms, NowPlaying, NowPlayingSource};
use super::sync::{filled, timed, with_times, CaptionTimes, SyncEvent, SyncProvider, SyncRequestCore, SyncStatus, Tries};
use super::translation::{Target, Translated, TranslationProvider, TranslationRequest, TranslationState, TranslationStatus};
use crate::artwork::{song_art, ArtworkProvider, PictureAhead};
use crate::browser::{BrowserCell, BrowserState};
use crate::lang::romanize::{romanize_lines, Romanization};
use crate::lyrics::{Resolution, ResolutionOrigin, Resolver};
use crate::player::{HeardLines, PlayerState, YouTubePlayer};
use crate::types::{LyricDocument, LyricLine, LyricsTrackRequest};
use crate::youtube::{Pair, ResultKind};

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
    /// How the lines read in Latin letters, by the line's id; `None` when none needs it or the person has it off. It comes
    /// with the lyrics, in the same state.
    pub romanization: Option<Romanization>,
    /// What the lines say in the person's language; `None` when they do not want it, or nothing is known of it yet. It comes
    /// after the lyrics, which never wait for it.
    pub translation: Option<TranslationState>,
    /// `Loading`, but the track has lyrics: a source has them, and not all answered yet (`Resolver::resolve_foreseen`).
    #[serde(skip)]
    foreseen: bool,
}

impl LyricsState {
    pub fn idle() -> Self {
        Self { status: LyricsStatus::Idle, origin: None, document: None, sync: None, romanization: None, translation: None, foreseen: false }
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
#[derive(Clone, PartialEq)]
pub(super) enum CoverOwner {
    /// A song of Linea's own player: YouTube Music gives its album's art with it, and nobody is asked.
    Song(String),
    /// Any other track: the catalog. `or`: what a video of Linea's player shows when the catalog has none, its own picture.
    Catalog { or: Option<String> },
}

impl CoverOwner {
    /// Of a track whose own picture, given by Linea's player alone, is `picture`.
    pub(super) fn of(picture: Option<String>) -> Self {
        match picture.as_deref().and_then(song_art) {
            Some(art) => Self::Song(art),
            None => Self::Catalog { or: picture },
        }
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
    /// The browser's extension; `None` when the app has no way to it.
    pub browser: Option<BrowserState>,
}

/// What a hub does besides lyrics: each part is optional.
#[derive(Default)]
pub struct HubOptions {
    /// Finds the album cover of each track (`artwork` stays idle without it).
    pub artwork: Option<Arc<dyn ArtworkProvider>>,
    /// Keeps the cover of the player's next song at hand for the screen.
    pub pictures: Option<Arc<dyn PictureAhead>>,
    /// Syncs the found lyrics to the track's audio: one session per track, started when its lyrics
    /// are found, never awaited by them.
    pub sync: Option<Arc<dyn SyncProvider>>,
    /// Times the found lyrics by the captions of the video that plays, until the audio does.
    pub captions: Option<Arc<dyn CaptionTimes>>,
    /// Translates the found lyrics, while the person wants it.
    pub translation: Option<Arc<dyn TranslationProvider>>,
    /// Linea's own YouTube player, whose state goes in `AppState.player`.
    pub player: Option<Arc<YouTubePlayer>>,
    /// What the browser's extension says, whose state goes in `AppState.browser`.
    pub browser: Option<BrowserCell>,
}

/// How long found lyrics wait for the source to report the track's duration before the hub says
/// their sync is unavailable (`Unavailable { reason: "no-duration" }`): without a duration no
/// upload can be the track's equivalent (±2 s), and without a status, lyrics without timing would
/// stay grey with nothing saying why. A player reports the length with the title or within a tick
/// or two after it; 5 s is several times that, measured on the tick's clock. A duration that comes
/// later still starts the session, whose statuses replace this one.
pub const DURATION_WAIT_MS: u64 = 5_000;

/// How long a song of Linea's player with no artist is still loading its lyrics, before there are none to be found: a
/// card of YouTube Music's Home may name none, and the page says it ~0.7 s after the song is asked for (measured).
pub const ARTIST_WAIT: Duration = Duration::from_millis(DURATION_WAIT_MS);

/// A translation says it is on its way only when it takes this long: one made before is there at once, and a word that comes
/// and goes in a blink says nothing.
pub(crate) const TRANSLATING_AFTER: Duration = Duration::from_millis(500);

/// A translation that could not be had is asked for again while its song plays, after so many seconds each time, and then no
/// more: ten minutes in all, more than a song has, so that one whose network comes back has its own within a minute.
const TRANSLATED_AGAIN_S: [u64; 12] = [5, 15, 30, 60, 60, 60, 60, 60, 60, 60, 60, 60];

/// A line on the screen is not put out by times that would light it again this soon.
const LIT_MS: u64 = 1_000;

/// A song's other recording is synced beforehand when the two are this different in length and nothing says how.
const OTHER_LENGTH_MS: u64 = 1_000;

/// The track being followed and its lyrics. `epoch` is bumped on every track change, under
/// the same lock as `key`, and a resolution only lands if its epoch is still current.
///
/// A song that goes on in its other recording (its clip, or back) is the same track: its lyrics and its cover stay, and
/// only the times of the lines are each recording's ([`Current::shown`]).
///
/// So is one whose video's id comes after it, from the browser's extension, or goes when the extension falls silent
/// ([`is_enrichment`]): the id, once known, stays with the track.
struct Current {
    key: Option<String>,
    source: Option<String>,
    identity: Option<String>,
    epoch: u64,
    /// The newest lookup of the lyrics: the track's first one, or the one with its video's id. Only its miss is a miss.
    lookup: u64,
    /// Nothing was found without the id, which came later: the lookup with it is under way, and nothing on the screen says so.
    asking_again: bool,
    /// The lyrics found are YouTube Music's, which have no times, and a source that may have some with them failed: it is
    /// asked again while these have none ([`Current::may_get_better`]), and nothing on the screen says so.
    stand_in: bool,
    /// Bumped with `epoch`, at every turn to the other recording and when a sync starts over with the video's id: a sync's
    /// update only lands in its own.
    recording: u64,
    /// The video that plays, when the source knows it, and the song's other recording.
    video_id: Option<String>,
    pair: Option<Pair>,
    /// How long the recording that plays is, once the player says it.
    playing_ms: Option<u64>,
    /// The times heard in each recording of this track, by its video (or by [`UNKNOWN`]), and the ones whose session ended.
    heard: HashMap<String, Vec<Option<u64>>>,
    done: HashSet<String>,
    /// What the captions of each recording say, once asked for: of the lyrics as found, like `heard`.
    captions: HashMap<String, Captions>,
    /// Goes up whenever the lyrics as found are others: captions asked for the ones before are not theirs.
    text: u64,
    /// The session of the other recording, while this one plays ([`start_background_sync`]).
    background: Option<SyncTask>,
    /// When this track, or its turn, was detected: every step of its pipeline is logged in ms since then.
    detected_at: Instant,
    lyrics: LyricsState,
    /// What the lyrics of this track are resolved with (`None` when nothing plays): the retry loop's
    /// request, kept for "Try again" (`PlaybackHub::retry_lyrics`).
    request: Option<LyricsTrackRequest>,
    artwork: ArtworkState,
    /// The lyrics as found, before any sync times: every `Times` is applied to these.
    original: Option<LyricDocument>,
    /// How those read, whatever the person has on (`aux`).
    reading: Reading,
    aux: AuxPrefs,
    /// The translation of those, under way or over; replacing it stops the session.
    translation: Option<Translation>,
    /// Goes up with every translation that starts: what one says only lands while it is the current one.
    translations: u64,
    /// The audio sync of this track; replacing it stops a running session.
    sync: TrackSync,
    /// The times the sync of a recording was started again, and which recording.
    sync_tries: (u64, Tries),
}

/// The recording that plays, in `heard`, while its video is not known.
const UNKNOWN: &str = "";

/// The captions of one recording, asked for once.
enum Captions {
    /// Held for its `Drop`, which gives them up.
    Asked { _task: SyncTask },
    /// The time of each line; `None`, no captions that say what the lyrics say.
    Said(Option<Vec<Option<u64>>>),
}

impl Captions {
    fn times(&self) -> Option<&Vec<Option<u64>>> {
        match self {
            Self::Said(times) => times.as_ref(),
            Self::Asked { .. } => None,
        }
    }
}

/// One lookup of a track's lyrics.
#[derive(Clone, Copy)]
struct Lookup {
    epoch: u64,
    number: u64,
}

impl Current {
    fn next_lookup(&mut self) -> Lookup {
        self.lookup += 1;
        self.this_lookup()
    }

    fn this_lookup(&self) -> Lookup {
        Lookup { epoch: self.epoch, number: self.lookup }
    }

    /// Whether `resolution`, of `lookup`, may land: its track is the current one, and has no lyrics yet, or ones that
    /// only stand in for lyrics with times. Lyrics found land whichever lookup found them; a miss, only the newest one's,
    /// and once.
    fn takes(&self, lookup: Lookup, resolution: &Resolution) -> bool {
        let found = resolution.document.is_some();
        let open = match self.lyrics.status {
            LyricsStatus::Loading | LyricsStatus::Retrying => true,
            LyricsStatus::NotFound => self.asking_again,
            LyricsStatus::Found => return self.epoch == lookup.epoch && self.may_get_better() && resolution.document.as_ref().is_some_and(|document| self.is_better(document)),
            LyricsStatus::Idle => false,
        };
        self.epoch == lookup.epoch && open && (found || self.lookup == lookup.number)
    }

    /// Whether lyrics with times would be better than the ones found: not once these have their own, heard in the audio.
    fn may_get_better(&self) -> bool {
        self.stand_in && self.heard.is_empty()
    }

    /// Nothing of this track is on its way, but for the sync, nor to be asked for again.
    fn has_all_it_needs(&self) -> bool {
        matches!(self.lyrics.status, LyricsStatus::Found | LyricsStatus::NotFound) && !self.may_get_better() && self.artwork.status != ArtworkStatus::Loading
    }

    /// Whether `document` has times the lyrics shown have not. Where a line is lit already, by the video's captions, only times
    /// said to be of what plays take their place: others would put it out.
    fn is_better(&self, document: &LyricDocument) -> bool {
        let lit = self.lyrics.document.as_ref().is_some_and(|shown| shown.synced);
        document.synced && (!lit || document.length_ms.is_some() && self.playing_ms.is_some() && document.times_are_of(self.playing_ms))
    }

    /// Which recording the times of the lyrics as found are of. They were asked for one of the two (`request`), and may have
    /// come with the times of the other, or of a third one: their length says it.
    fn times_of(&self) -> TimesOf {
        let Some(original) = &self.original else { return TimesOf::Another };
        let mapped = self.pair.as_ref().filter(|pair| !pair.segments.is_empty());
        let asked = self.request.as_ref().filter(|request| request.video_id.is_some() && request.video_id.as_ref() == mapped.map(|pair| &pair.video_id));
        let other_ms = mapped.and_then(|pair| pair.duration_ms).or_else(|| asked?.duration_ms);
        // Times of a known length are of the other one only when its own is known too.
        let of_other = original.times_are_of(other_ms) && (other_ms.is_some() || original.length_ms.is_none());
        match () {
            _ if asked.is_some() && of_other => TimesOf::Other,
            _ if original.times_are_of(self.playing_ms) => TimesOf::Playing,
            _ if other_ms.is_some() && of_other => TimesOf::Other,
            _ => TimesOf::Another,
        }
    }

    /// The lyrics as found, with their times in the recording that plays: by the map, when they are of the other one. Times of
    /// neither are kept: the audio starts from them.
    fn base(&self) -> Option<LyricDocument> {
        let original = self.original.as_ref()?;
        let mapped = self.pair.as_ref().filter(|_| self.times_of() == TimesOf::Other);
        let moved = mapped.and_then(|pair| {
            let times = original.lines.iter().map(|line| pair.line_in_own(line.timestamp_ms?.saturating_add_signed(original.calibration_offset_ms)));
            timed(original, &times.collect::<Vec<_>>())
        });
        Some(moved.unwrap_or_else(|| original.clone()))
    }

    /// The lyrics with the best times there are of the recording that plays. With times of another one alone they are shown with
    /// none, until its captions or its audio say them: a line lit at the wrong time is worse than no line lit.
    fn shown(&self) -> Option<LyricDocument> {
        let original = self.original.as_ref()?;
        self.times().and_then(|times| with_times(original, &times)).or_else(|| {
            let base = self.base()?;
            Some(if self.times_of() == TimesOf::Another { base.untimed() } else { base })
        })
    }

    /// What may come after the song: its other recording, and the length of the one that plays, which may change too. The
    /// lyrics are shown again when that changes whose their times are.
    fn learn(&mut self, np: Option<&NowPlaying>, pair: Option<Pair>, position_ms: Option<u64>) {
        let before = self.times_of();
        self.pair = pair;
        self.playing_ms = np.and_then(known_length).or(self.playing_ms);
        if self.lyrics.status == LyricsStatus::Found && self.times_of() != before {
            tracing::info!(epoch = self.epoch, at_ms = since(self.detected_at), duration_ms = ?self.playing_ms, times_of = ?self.times_of(), "the lyrics have the times of another recording now");
            self.show(position_ms);
        }
    }

    /// The times heard in the recording that plays, else the ones heard in the other one and taken here by the map. The
    /// captions', here or there, are for the lines nobody heard, which are all until the audio is.
    fn times(&self) -> Option<Vec<Option<u64>>> {
        let own = self.video_id.as_deref().unwrap_or(UNKNOWN);
        let pair = self.pair.as_ref().filter(|pair| !pair.segments.is_empty());
        let best = |of: &dyn Fn(&str) -> Option<Vec<Option<u64>>>| {
            of(own).or_else(|| pair.and_then(|pair| Some(of(&pair.video_id)?.into_iter().map(|time| pair.line_in_own(time?)).collect())))
        };
        let heard = best(&|id| self.heard.get(id).cloned());
        let written = best(&|id| self.captions.get(id)?.times().cloned());
        match (heard, written) {
            (Some(heard), Some(written)) => Some(filled(heard, &written)),
            (heard, written) => heard.or(written),
        }
    }

    /// Shows the lyrics with the times there are now, at `position_ms`. The line that is lit stays so when it would be again
    /// within [`LIT_MS`]: it would go out and come back for nothing.
    fn show(&mut self, position_ms: Option<u64>) {
        let mut next = self.shown();
        if let (Some(before), Some(next), Some(position_ms)) = (&self.lyrics.document, &mut next, position_ms) {
            let lit = active_line_index(before, position_ms).filter(|line| active_line_index(next, position_ms) == line.checked_sub(1));
            let again = lit.and_then(|line| next.lines.get_mut(line)?.timestamp_ms.as_mut());
            if let Some(at) = again.filter(|at| **at <= position_ms + LIT_MS) {
                *at = position_ms;
            }
        }
        self.lyrics.document = next;
    }

    /// How the lyrics shown read, if the person wants it.
    fn romanization(&self) -> Option<Romanization> {
        self.reading.lines().filter(|_| self.aux.romanize).cloned()
    }

    /// Whether the sync of this recording was started again by itself.
    fn tried_again(&self) -> bool {
        self.sync_tries.0 == self.recording && self.sync_tries.1.any()
    }

    /// What the sync says before its session does.
    fn known_sync(&self) -> Option<SyncStatus> {
        self.video_id.as_ref().is_some_and(|id| self.heard.contains_key(id)).then_some(SyncStatus::Corrected)
    }

    /// The session these lyrics are to have, unless this recording had it.
    fn sync_to_start(&self) -> TrackSync {
        let had = self.video_id.as_ref().is_some_and(|id| self.done.contains(id) && self.heard.contains_key(id));
        match self.base() {
            Some(document) if !had => TrackSync::Pending { lines: document.lines, waiting_since: None },
            _ => TrackSync::None,
        }
    }

    /// The lines of both recordings, once heard, for the player to go from one to the other by. Only where there is no map.
    fn lines_of_both(&self) -> Option<HeardLines> {
        let pair = self.pair.as_ref().filter(|pair| pair.segments.is_empty())?;
        let video_id = self.video_id.clone()?;
        let (times, pair_times) = (self.heard.get(&video_id)?.clone(), self.heard.get(&pair.video_id)?.clone());
        Some(HeardLines { video_id, times, pair_id: pair.video_id.clone(), pair_times })
    }
}

/// One translation, by its number (`Current::translations`).
struct Translation {
    number: u64,
    /// How many were asked for before it, of the same lyrics.
    tries: usize,
    /// It could not be had, and the wait is over: the next tick asks for another, if the song plays.
    again: bool,
    /// Held for its `Drop`, which stops it.
    _task: SyncTask,
}

/// The recording the times of some lyrics are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimesOf {
    /// The one that plays, or nothing says otherwise.
    Playing,
    /// The song's other one, whose times a map takes to the one that plays.
    Other,
    /// None of the two.
    Another,
}

/// The length of what plays. A player that reports 0 has not read it yet.
fn known_length(np: &NowPlaying) -> Option<u64> {
    np.duration_ms.filter(|&length| length > 0)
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

/// `np` is the followed track, and only its video's id came or went, or that same video changed its names: the page's
/// player and the page's session may have the title in two languages (`crate::browser`).
fn is_enrichment(current: &Current, np: &NowPlaying) -> bool {
    let same = match (&current.video_id, &np.video_id) {
        (Some(ours), Some(theirs)) => ours == theirs,
        (None, None) => false,
        _ => current.identity == Some(np.identity()),
    };
    !np.is_lineas() && current.source.as_ref() == Some(&np.source) && same
}

/// Whether `np` is the followed track (that nothing plays, when it is `None`): the hub's one comparison of the two. A song
/// that goes on in its other recording is told apart by [`PlaybackHub::turn`].
fn same_track(current: &Current, np: Option<&NowPlaying>) -> bool {
    match np {
        Some(np) => current.key == Some(np.track_key()) || is_enrichment(current, np),
        None => current.key.is_none(),
    }
}

/// Keeps the id of the followed track's video, and the names it has now. `true` the first time the id is told.
fn adopt_id(current: &mut Current, np: &NowPlaying) -> bool {
    if np.video_id.is_none() || !is_enrichment(current, np) {
        return false;
    }
    let first = current.video_id.is_none();
    if let (Some(times), Some(id)) = (current.heard.remove(UNKNOWN), &np.video_id) {
        current.heard.insert(id.clone(), times); // what is on the screen stays
    }
    current.key = Some(np.track_key());
    current.identity = Some(np.identity());
    current.video_id = np.video_id.clone();
    if !first {
        return false;
    }
    tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), video_id = ?np.video_id, "the track's video is known");
    true
}

/// The task that applies one session's updates, or a recording's captions, or a translation. Dropping it (track change, hub
/// gone) aborts the task, which drops the session's receiver, which stops the session, or what the captions are read with.
pub(super) struct SyncTask(tokio::task::AbortHandle);

impl SyncTask {
    pub(super) fn of(task: tokio::task::JoinHandle<()>) -> Self {
        Self(task.abort_handle())
    }
}

impl Drop for SyncTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Shared {
    source: Arc<dyn NowPlayingSource>,
    resolver: Arc<Resolver>,
    artwork: Option<Arc<dyn ArtworkProvider>>,
    pictures: Option<Arc<dyn PictureAhead>>,
    sync: Option<Arc<dyn SyncProvider>>,
    captions: Option<Arc<dyn CaptionTimes>>,
    translation: Option<Arc<dyn TranslationProvider>>,
    player: Option<Arc<YouTubePlayer>>,
    browser: Option<BrowserCell>,
    reader: Reader,
    /// Rung when a track's lyrics or cover land, and by Linea's player when its song changes.
    bell: Bell,
    current: Mutex<Current>,
    /// Never locked with `current`.
    ahead: Mutex<Ahead>,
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
    pub fn with_options(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, options: HubOptions) -> Self {
        Self::with_reader(source, resolver, options, Arc::new(romanize_lines))
    }

    pub(super) fn with_reader(source: Arc<dyn NowPlayingSource>, resolver: Arc<Resolver>, options: HubOptions, reader: Reader) -> Self {
        let HubOptions { artwork, pictures, sync, captions, translation, player, browser } = options;
        let current = Current { key: None, source: None, identity: None, epoch: 0, lookup: 0, asking_again: false, stand_in: false, recording: 0, video_id: None, pair: None, playing_ms: None, heard: HashMap::new(), done: HashSet::new(), captions: HashMap::new(), text: 0, background: None, detected_at: Instant::now(), lyrics: LyricsState::idle(), request: None, artwork: ArtworkState::idle(), original: None, reading: Reading::Unread, aux: AuxPrefs::default(), translation: None, translations: 0, sync: TrackSync::None, sync_tries: (0, Tries::default()) };
        let bell = Bell::default();
        if let Some(player) = &player {
            player.rings(bell.clone());
        }
        Self { shared: Arc::new(Shared { source, resolver, artwork, pictures, sync, captions, translation, player, browser, reader, bell, current: Mutex::new(current), ahead: Mutex::default() }) }
    }

    /// Returns when there is something new to show: a track's lyrics or cover landed, or Linea's player went to another song.
    /// What the system's players do is only read at a tick: they often name a track in parts, and each part would be one.
    pub async fn news(&self) {
        self.shared.bell.rung().await;
    }

    /// Asks the player, so never under the hub's lock.
    fn cover_owner(&self, np: &NowPlaying) -> CoverOwner {
        let player = self.shared.player.as_ref().filter(|_| np.source == crate::player::SOURCE);
        CoverOwner::of(player.zip(np.video_id.as_deref()).and_then(|(player, id)| player.picture(id)))
    }

    /// The next song of Linea's player gets ready while it is the one that plays and all that is on the screen came; at any
    /// other time what was on its way for it stops, so that nothing is asked for beside what the song that plays needs.
    fn look_ahead(&self, np: Option<&NowPlaying>) {
        let player = self.shared.player.as_ref().filter(|_| np.is_some_and(|np| np.source == crate::player::SOURCE));
        let next = player.filter(|_| self.shared.current().has_all_it_needs()).and_then(|player| player.next_up());
        let next = next.and_then(|next| Wanted::of(next, self.shared.current().aux.translate));
        let givers = Givers { resolver: self.shared.resolver.clone(), artwork: self.shared.artwork.clone(), pictures: self.shared.pictures.clone(), translation: self.shared.translation.clone() };
        self.shared.ahead.lock().unwrap_or_else(|e| e.into_inner()).wants(next, &givers);
    }

    /// The song's other recording, when Linea's own player has it. Asks the player, so never under the hub's lock.
    fn other_recording(&self, np: &NowPlaying) -> Option<Pair> {
        let player = self.shared.player.as_ref().filter(|_| np.source == crate::player::SOURCE)?;
        player.other_recording(np.video_id.as_deref()?)
    }

    /// `np` is the followed song gone on in its other recording: the same track, now with this one's times. `false`: it is
    /// another track, or the same recording.
    fn turn(&self, current: &mut Current, np: &NowPlaying, pair: Option<&Pair>) -> bool {
        let Some(pair) = pair.filter(|pair| current.video_id.as_ref() == Some(&pair.video_id)) else { return false };
        current.key = Some(np.track_key());
        current.recording += 1;
        current.detected_at = Instant::now();
        current.video_id = np.video_id.clone();
        current.pair = Some(pair.clone());
        current.playing_ms = known_length(np);
        current.background = None; // its audio may come from the page now
        current.lyrics.sync = current.known_sync();
        current.lyrics.document = current.shown();
        current.sync = match self.shared.sync {
            Some(_) => current.sync_to_start(),
            None => TrackSync::None,
        };
        tracing::info!(epoch = current.epoch, video_id = ?np.video_id, mapped = !pair.segments.is_empty(), corrected = current.lyrics.sync.is_some(), "the song goes on in its other recording");
        true
    }

    /// The followed track's video is known only now. What was shown stays; what was still on its way starts over with the id,
    /// which is what finds the exact lyrics and the exact audio. Returns the lookup to start, if any.
    fn start_over_with_the_id(&self, current: &mut Current) -> Option<(Lookup, LyricsTrackRequest)> {
        if current.lyrics.status == LyricsStatus::Found {
            if matches!(current.sync, TrackSync::Running { .. }) && current.lyrics.sync != Some(SyncStatus::Corrected) {
                current.recording += 1;
                current.lyrics.sync = None;
                current.sync = current.sync_to_start();
            }
            return None;
        }
        let mut request = current.request.clone()?;
        request.video_id = current.video_id.clone();
        current.request = Some(request.clone());
        current.asking_again = current.lyrics.status == LyricsStatus::NotFound;
        Some((current.next_lookup(), request))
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
        let owner = np.as_ref().map(|np| self.cover_owner(np));
        let pair = np.as_ref().and_then(|np| self.other_recording(np));
        let changed = {
            let mut current = self.shared.current();
            if same_track(&current, np.as_ref()) || np.as_ref().is_some_and(|np| self.turn(&mut current, np, pair.as_ref())) {
                current.learn(np.as_ref(), pair, np.as_ref().map(|np| np.position_now(now_ms)));
                let again = np.as_ref().is_some_and(|np| adopt_id(&mut current, np)).then(|| self.start_over_with_the_id(&mut current)).flatten();
                start_pending_sync(&self.shared, &mut current, np.as_ref(), Some(now_ms));
                start_background_sync(&self.shared, &mut current, np.as_ref());
                start_reading(&self.shared, &mut current);
                start_translation(&self.shared, &mut current, np.as_ref().is_some_and(|np| np.playing));
                // YouTube Music's own recording of a song has a picture for a video, and nobody writes captions for it. Its clip,
                // which has the same cover, is told by the song it is of.
                let is_clip = current.pair.as_ref().is_some_and(|pair| pair.kind == ResultKind::Song);
                if is_clip || !matches!(owner, Some(CoverOwner::Song(_))) {
                    ask_for_captions(&self.shared, &mut current);
                }
                if let Some((lookup, request)) = again {
                    tokio::spawn(resolve_with_retry(Arc::downgrade(&self.shared), lookup, request, Duration::ZERO));
                }
                None
            } else {
                let request = np.as_ref().map(|np| request_of(np, pair.as_ref()));
                current.key = np.as_ref().map(NowPlaying::track_key);
                current.source = np.as_ref().map(|np| np.source.clone());
                current.identity = np.as_ref().map(NowPlaying::identity);
                current.epoch += 1;
                current.recording += 1;
                current.video_id = np.as_ref().and_then(|np| np.video_id.clone());
                current.pair = pair;
                current.playing_ms = np.as_ref().and_then(known_length);
                current.heard.clear();
                current.done.clear();
                current.captions.clear();
                current.text += 1;
                current.background = None;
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
                current.lyrics = if np.is_some() { LyricsState::loading() } else { LyricsState::idle() };
                current.request = request.clone();
                (current.asking_again, current.stand_in) = (false, false);
                current.artwork = self.pending_artwork(owner.as_ref());
                current.original = None;
                current.reading = Reading::Unread;
                current.translation = None;
                current.sync = TrackSync::None; // stops the previous track's session, or drops its pending one
                request.map(|request| (current.epoch, current.next_lookup(), request))
            }
        };
        self.look_ahead(np.as_ref());
        if let (Some((epoch, lookup, request)), Some(np)) = (changed, np) {
            tokio::spawn(resolve_with_retry(Arc::downgrade(&self.shared), lookup, request, artist_wait(&np)));
            if let (Some(provider), Some(CoverOwner::Catalog { or })) = (self.shared.artwork.clone(), owner) {
                tokio::spawn(resolve_artwork(Arc::downgrade(&self.shared), provider, epoch, np.title.clone(), np.artist.clone(), or));
            }
        }
        self.state(now_ms)
    }

    pub fn state(&self, now_ms: u64) -> AppState {
        let mut now_playing = self.shared.source.current();
        let position_ms = now_playing.as_ref().map(|np| np.position_now(now_ms));
        // The source is read live, the lyrics follow at the next tick: between the two, never pair
        // a track with the previous track's lyrics.
        // A song gone on in its other recording is the same track, at once.
        let owner = now_playing.as_ref().map(|np| self.cover_owner(np));
        let pair = now_playing.as_ref().and_then(|np| self.other_recording(np));
        let (lyrics, artwork) = {
            let mut current = self.shared.current();
            let same = same_track(&current, now_playing.as_ref()) || now_playing.as_ref().is_some_and(|np| self.turn(&mut current, np, pair.as_ref()));
            if let Some(np) = now_playing.as_mut().filter(|np| same && np.video_id.is_none()) {
                np.video_id = current.video_id.clone();
            }
            match &now_playing {
                _ if same => (current.lyrics.clone(), current.artwork.clone()),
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
        let browser = self.shared.browser.as_ref().map(|cell| cell.state(now_ms));
        AppState { now_playing, position_ms, lyrics, active_line, artwork, player, browser }
    }

    /// What the person wants under the lyrics, from now on. What they no longer want goes at once, and so does its work;
    /// lyrics that were read show it at once too. Others are read, and any are translated, from the next tick on. Never
    /// waits, on any thread, with a runtime or not.
    pub fn set_aux_prefs(&self, prefs: AuxPrefs) {
        let mut current = self.shared.current();
        if current.aux.translate != prefs.translate {
            current.translation = None;
            current.lyrics.translation = None;
        }
        current.aux = prefs;
        current.lyrics.romanization = current.romanization();
    }

    /// "Try again": while the current track's lyrics wait for a retry (`Retrying`), resolve them once,
    /// now, with the track's own request, and land the result through the retry loop's path
    /// (`apply_resolution_to`). No second loop: the loop of that track goes on with its backoff, and ends
    /// when it wakes to lyrics no longer `Retrying`. `true` when the lyrics are found; in any other state
    /// nothing is asked and the answer is `false`.
    pub async fn retry_lyrics(&self) -> bool {
        let (lookup, request) = {
            let current = self.shared.current();
            match (&current.request, current.lyrics.status) {
                (Some(request), LyricsStatus::Retrying) => (current.this_lookup(), request.clone()),
                _ => return false,
            }
        };
        tracing::info!(epoch = lookup.epoch, "lyrics retried now");
        let resolution = self.shared.resolver.resolve(&request).await;
        let reading = read_with(&self.shared, lookup, &resolution).await;
        let live = self.shared.source.current();
        apply_resolution_to(&self.shared, lookup, resolution, reading, live.as_ref());
        let current = self.shared.current();
        current.epoch == lookup.epoch && current.lyrics.status == LyricsStatus::Found
    }
}

/// What the lyrics of `np` are looked for with. A clip's are its song's: one song, one text, whichever plays.
pub(super) fn request_of(np: &NowPlaying, pair: Option<&Pair>) -> LyricsTrackRequest {
    let song = pair.filter(|pair| pair.kind == ResultKind::Song);
    let request = np.to_request();
    match song {
        Some(song) => LyricsTrackRequest { video_id: Some(song.video_id.clone()), duration_ms: song.duration_ms, ..request },
        None => request,
    }
}

/// Milliseconds since `instant`: the pipeline's one clock, read from the track's detection.
pub(crate) fn since(instant: Instant) -> u64 {
    instant.elapsed().as_millis() as u64
}

/// How long the lyrics of `np` wait for its artist: nothing is found without one, and only Linea's player says it after the
/// title.
fn artist_wait(np: &NowPlaying) -> Duration {
    if np.source == crate::player::SOURCE && np.artist.trim().is_empty() { ARTIST_WAIT } else { Duration::ZERO }
}

/// Resolve the lyrics of a track by one `lookup`; on a source failure, try again with backoff
/// while that track is still the current one and its lyrics still wait for a retry (`Retrying`, or YouTube Music's
/// standing in: lyrics found by "Try again", `PlaybackHub::retry_lyrics`, end the loop). Holds only a `Weak`, so a dropped
/// hub stops it. Each result lands through `apply_resolution_to`.
async fn resolve_with_retry(shared: Weak<Shared>, lookup: Lookup, request: LyricsTrackRequest, wait: Duration) {
    if !wait.is_zero() {
        tokio::time::sleep(wait).await; // with its artist, it is another track
    }
    let mut attempt = 0;
    loop {
        let Some(strong) = shared.upgrade() else { return };
        let foreseen = || {
            let mut current = strong.current();
            if current.epoch == lookup.epoch {
                current.lyrics.foreseen = true;
            }
        };
        let resolution = strong.resolver.resolve_foreseen(&request, foreseen).await;
        let reading = read_with(&strong, lookup, &resolution).await;
        // The duration the sync needs is read now: players often report it after the title.
        let live = strong.source.current();
        let retry = apply_resolution_to(&strong, lookup, resolution, reading, live.as_ref());
        drop(strong);
        if !retry {
            return;
        }
        tokio::time::sleep(retry_delay(attempt)).await;
        attempt = attempt.saturating_add(1);
        match shared.upgrade() {
            Some(strong) if still_retrying(&strong.current(), lookup) => {}
            _ => return, // the hub is gone, or so is the track, or its lyrics were found meanwhile
        }
    }
}

/// Whether the lyrics still wait for a retry of this lookup.
fn still_retrying(current: &Current, lookup: Lookup) -> bool {
    current.epoch == lookup.epoch && current.lookup == lookup.number && (current.lyrics.status == LyricsStatus::Retrying || current.may_get_better())
}

/// Lands one resolution of the lyrics of a track, the loop's and "Try again"'s alike: the
/// lyrics are shown at once and their audio sync is started (or left pending) under the same lock.
/// `reading` is how they read ([`read_with`]). `live` is the source's track as read when the resolution came back. It lands only while the lyrics of
/// that track are still unsettled ([`Current::takes`]), so a late result, the loop's or the button's,
/// never turns found lyrics back into a retry. `true` while the lyrics are to be tried again (a source
/// failed, and there are none or only YouTube Music's).
fn apply_resolution_to(shared: &Arc<Shared>, lookup: Lookup, resolution: Resolution, reading: Reading, live: Option<&NowPlaying>) -> bool {
    let mut current = shared.current();
    let retry = resolution.provider_failed;
    if !current.takes(lookup, &resolution) {
        // Another track, or already settled by another path; or lyrics that stand in, and still do while a source fails.
        return retry && still_retrying(&current, lookup);
    }
    if current.lyrics.status == LyricsStatus::Found {
        current.recording += 1; // the session of the ones they replace is of other lines
        current.background = None;
        current.done.clear();
    }
    current.asking_again = false;
    current.stand_in = retry && resolution.document.is_some();
    let status = match (&resolution.document, retry) {
        (Some(_), _) => LyricsStatus::Found,
        (None, true) => LyricsStatus::Retrying,
        (None, false) => LyricsStatus::NotFound,
    };
    if let Some(document) = &resolution.document {
        current.original = Some(document.clone());
        current.reading = reading;
        current.translation = None; // it is of the ones they replace
        current.captions.clear();
        current.text += 1;
        if let Some(np) = live {
            adopt_id(&mut current, np); // the session is to start with it
            if same_track(&current, Some(np)) {
                current.playing_ms = known_length(np).or(current.playing_ms);
            }
        }
        if shared.sync.is_some() {
            current.sync = current.sync_to_start();
        }
        start_pending_sync(shared, &mut current, live, None);
    }
    tracing::info!(
        epoch = lookup.epoch,
        at_ms = since(current.detected_at),
        status = ?status,
        origin = ?resolution.origin,
        synced = ?resolution.document.as_ref().map(|d| d.synced),
        lines = resolution.document.as_ref().map_or(0, |d| d.lines.len()),
        "lyrics resolved"
    );
    let document = resolution.document.and_then(|_| current.shown());
    current.lyrics = LyricsState { status, origin: Some(resolution.origin), document, romanization: current.romanization(), ..LyricsState::idle() };
    shared.bell.ring();
    retry
}

/// How the lyrics of `resolution`, of `lookup`, read, before they land: the two are shown at once. Only for who wants it and
/// for lyrics that would land now ([`Current::takes`]). Never under the hub's lock.
async fn read_with(shared: &Shared, lookup: Lookup, resolution: &Resolution) -> Reading {
    let wanted = {
        let current = shared.current();
        current.aux.romanize && current.takes(lookup, resolution)
    };
    match &resolution.document {
        Some(document) if wanted => Reading::Read(read(&shared.reader, &document.lines).await),
        _ => Reading::Unread,
    }
}

/// Reads lyrics that came while the person had the romanization off, now that it is on.
fn start_reading(shared: &Arc<Shared>, current: &mut Current) {
    let Some(original) = current.original.as_ref().filter(|_| current.aux.romanize && matches!(current.reading, Reading::Unread)) else { return };
    let (reader, lines, text) = (shared.reader.clone(), original.lines.clone(), current.text);
    current.reading = Reading::Asked;
    let shared = Arc::downgrade(shared);
    tokio::spawn(async move {
        let lines = read(&reader, &lines).await;
        let Some(shared) = shared.upgrade() else { return };
        let mut current = shared.current();
        if current.text == text {
            current.reading = Reading::Read(lines);
            current.lyrics.romanization = current.romanization();
        }
    });
}

/// Starts the translation of the lyrics on the screen, if the person wants one and it has not started, or could not be had
/// and is worth another try: paused, that one waits for who hears it. Only a tick does it, so the lyrics are shown first, and
/// whoever changes the preference needs no runtime.
fn start_translation(shared: &Arc<Shared>, current: &mut Current, playing: bool) {
    let (Some(provider), Some(target)) = (&shared.translation, current.aux.translate) else { return };
    let tries = match &current.translation {
        None => 0,
        Some(last) if last.again && playing => last.tries + 1,
        Some(_) => return,
    };
    let Some(document) = current.lyrics.document.clone() else { return };
    current.translations += 1;
    let number = current.translations;
    let task = tokio::spawn(translate(Arc::downgrade(shared), provider.clone(), number, tries, document, target));
    current.translation = Some(Translation { number, tries, again: false, _task: SyncTask::of(task) });
}

/// Asks for the translation `number`, once, and shows what comes; one that was kept is shown meanwhile. The hub aborts it as
/// the track, the lyrics or the preference changes. Of a failure the person sees nothing: the lyrics are there.
async fn translate(shared: Weak<Shared>, provider: Arc<dyn TranslationProvider>, number: u64, tries: usize, document: LyricDocument, target: Target) {
    let with_own = |change: &dyn Fn(&mut Current)| {
        let Some(shared) = shared.upgrade() else { return };
        let mut current = shared.current();
        if current.translation.as_ref().map(|translation| translation.number) == Some(number) {
            change(&mut current);
            shared.bell.ring();
        }
    };
    let tell = |status: TranslationStatus, lines: &HashMap<String, String>| {
        with_own(&|current| {
            tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), ?target, ?status, tries, lines = lines.len(), "translation");
            current.lyrics.translation = Some(TranslationState { status: status.clone(), target, lines: lines.clone() });
        });
    };
    let without = |reason: &'static str| tell(TranslationStatus::Unavailable { reason }, &HashMap::new());
    let request = match TranslationRequest::of(&document, target) {
        Ok(request) if provider.speaks(request.language, target) => request,
        Ok(_) => return without("language"),
        Err(reason) => return without(reason),
    };
    let kept = provider.kept(&request).await;
    if let Some(lines) = &kept {
        tell(TranslationStatus::Done, lines);
    }
    let mut asked = provider.translate(&request);
    let answer = match tokio::time::timeout(TRANSLATING_AFTER, &mut asked).await {
        Ok(answer) => answer,
        Err(_) => {
            // Once: a wait that starts again says nothing new.
            if tries == 0 && kept.is_none() {
                tell(TranslationStatus::Translating, &HashMap::new());
            }
            asked.await
        }
    };
    match answer {
        Translated::Lines(lines) if kept.as_ref() == Some(&lines) => {}
        Translated::Lines(lines) => tell(TranslationStatus::Done, &lines),
        Translated::Never => without("none"),
        Translated::Later { .. } if kept.is_some() => {}
        Translated::Later { after } => {
            if tries == 0 {
                without("later");
            }
            let Some(wait) = TRANSLATED_AGAIN_S.get(tries) else { return };
            tokio::time::sleep(after.max(Duration::from_secs(*wait))).await;
            with_own(&|current| current.translation.iter_mut().for_each(|translation| translation.again = true));
        }
    }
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
        strong.bell.ring();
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
    let (Some(provider), Some(np)) = (shared.sync.as_ref(), np) else { return };
    // Started again by itself, it is for who hears it: paused, it waits.
    if !same_track(current, Some(np)) || current.tried_again() && !np.playing {
        return;
    }
    let TrackSync::Pending { lines, waiting_since } = &mut current.sync else { return };
    let video_id = np.video_id.clone().or_else(|| current.video_id.clone());
    let Some(duration_ms) = known_length(np) else {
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
        video_id,
        detected_at: current.detected_at,
    };
    tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), duration_ms, video_id = ?request.video_id, "sync session started");
    // The session's statuses replace a "no-duration" said while it waited.
    if !current.tried_again() {
        current.lyrics.sync = current.known_sync();
    }
    let updates = provider.start(request, playhead(Arc::downgrade(shared)));
    let task = SyncTask(tokio::spawn(follow_sync(Arc::downgrade(shared), current.recording, updates)).abort_handle());
    current.sync = TrackSync::Running { _task: task };
}

/// The position of the track playing now, at the wall clock the app ticks with, read through a
/// `Weak` (a session never keeps the hub alive) and without the hub's lock. `None` when nothing
/// plays or the hub is gone.
fn playhead(shared: Weak<Shared>) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
    Arc::new(move || position(&*shared.upgrade()?))
}

fn position(shared: &Shared) -> Option<u64> {
    shared.source.current().map(|np| np.position_now(now_ms()))
}

/// Asks for the captions of the recording that plays, once per recording and text, unless its audio was heard already.
fn ask_for_captions(shared: &Arc<Shared>, current: &mut Current) {
    let (Some(provider), Some(id), Some(base)) = (&shared.captions, &current.video_id, current.base()) else { return };
    if current.captions.contains_key(id) || current.heard.contains_key(id) {
        return;
    }
    let mut lines = base.lines;
    for at in lines.iter_mut().filter_map(|line| line.timestamp_ms.as_mut()) {
        *at = at.saturating_add_signed(base.calibration_offset_ms);
    }
    let asked = land_captions(Arc::downgrade(shared), provider.clone(), id.clone(), current.text, lines);
    let task = SyncTask(tokio::spawn(asked).abort_handle());
    current.captions.insert(id.clone(), Captions::Asked { _task: task });
}

/// Shows the lyrics `text` with what the captions of the video `id` say, under what the audio said meanwhile. Nothing else
/// is told of them: the lyrics' source is the same, and so is what the sync says.
async fn land_captions(shared: Weak<Shared>, provider: Arc<dyn CaptionTimes>, id: String, text: u64, lines: Vec<LyricLine>) {
    let count = lines.len();
    let times = provider.times(&id, lines).await.filter(|times| times.len() == count);
    let Some(strong) = shared.upgrade() else { return };
    let position_ms = position(&strong);
    let mut current = strong.current();
    if current.text != text {
        return;
    }
    tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), video_id = %id, timed = times.as_ref().map(|times| times.iter().flatten().count()), lines = count, "captions read");
    let said = times.is_some();
    current.captions.insert(id, Captions::Said(times));
    if said {
        current.show(position_ms);
    }
}

/// Syncs the lyrics to the song's other recording too, once the session of the one that plays is over, so that the first
/// turn to it already goes on at the same line (`YouTubePlayer::heard`): only where YouTube Music gives no map of the two
/// and they are not as long. Once per recording, whatever comes of it.
fn start_background_sync(shared: &Arc<Shared>, current: &mut Current, np: Option<&NowPlaying>) {
    let (Some(provider), Some(np), Some(pair), Some(own)) = (shared.sync.as_ref(), np, &current.pair, &current.video_id) else { return };
    let heard = current.done.contains(own) && current.heard.contains_key(own);
    if current.background.is_some() || !heard || current.done.contains(&pair.video_id) || !pair.segments.is_empty() {
        return;
    }
    let (Some(own_ms), Some(duration_ms), Some(original)) = (np.duration_ms, pair.duration_ms, &current.original) else { return };
    if own_ms.abs_diff(duration_ms) <= OTHER_LENGTH_MS {
        return;
    }
    let request = SyncRequestCore {
        source: np.source.clone(),
        title: np.title.clone(),
        artist: np.artist.clone(),
        duration_ms,
        lines: original.lines.clone(),
        video_id: Some(pair.video_id.clone()),
        detected_at: current.detected_at,
    };
    tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), duration_ms, video_id = %pair.video_id, "sync session of the other recording started");
    let updates = provider.start(request, Arc::new(|| None));
    let task = tokio::spawn(follow_background_sync(Arc::downgrade(shared), current.recording, pair.video_id.clone(), updates));
    current.background = Some(SyncTask(task.abort_handle()));
}

/// Keeps what the session of the other recording hears. Nothing of it is shown.
async fn follow_background_sync(shared: Weak<Shared>, recording: u64, video_id: String, mut updates: mpsc::Receiver<SyncEvent>) {
    loop {
        let event = updates.recv().await;
        let Some(strong) = shared.upgrade() else { return };
        {
            let mut current = strong.current();
            if current.recording != recording {
                return;
            }
            match event {
                Some(SyncEvent::Times(times)) => {
                    current.heard.insert(video_id.clone(), times);
                }
                Some(SyncEvent::Status(_)) => continue,
                None => {
                    current.done.insert(video_id);
                    return;
                }
            }
        }
        tell_lines(&strong);
    }
}

/// The player goes from one recording to the other by the lines heard in both. Never under the hub's lock.
fn tell_lines(shared: &Shared) {
    let lines = shared.current().lines_of_both();
    if let Some((player, lines)) = shared.player.as_ref().zip(lines) {
        player.heard(lines);
    }
}

/// Applies the session's updates while its recording is current. The hub aborts this task on a track
/// change and on a turn, which drops `updates` and so stops the session. One that ended by a failure that passes
/// ([`Tries::again`]) is started again after a while, once its recording plays: nobody has to ask for it.
async fn follow_sync(shared: Weak<Shared>, recording: u64, mut updates: mpsc::Receiver<SyncEvent>) {
    while let Some(event) = updates.recv().await {
        let Some(strong) = shared.upgrade() else { return };
        if !land_sync(&strong, recording, event) {
            return;
        }
    }
    let again = {
        let Some(strong) = shared.upgrade() else { return };
        let mut current = strong.current();
        if current.recording != recording {
            return;
        }
        if current.sync_tries.0 != recording {
            current.sync_tries = (recording, Tries::default());
        }
        let ended_by = match &current.lyrics.sync {
            Some(SyncStatus::Unavailable { reason }) => reason.clone(),
            _ => String::new(),
        };
        match current.sync_tries.1.again(&ended_by) {
            Some(wait) => {
                tracing::info!(epoch = current.epoch, at_ms = since(current.detected_at), reason = ended_by, tries = ?current.sync_tries.1, wait_s = wait.as_secs(), "the sync is tried again");
                wait
            }
            None => {
                if let Some(id) = current.video_id.clone() {
                    current.done.insert(id);
                }
                return;
            }
        }
    };
    tokio::time::sleep(again).await;
    let Some(strong) = shared.upgrade() else { return };
    let mut current = strong.current();
    if current.recording == recording {
        // The next tick starts it.
        current.sync = current.sync_to_start();
    }
}

/// Applies one update of the session of `recording`; `false` (nothing changed) when that is no longer the current one.
/// `Times` rewrites the shown lyrics from the found ones ([`Current::show`]). Lyrics already corrected, in an earlier turn of this
/// recording, stay so: no status takes that back.
fn land_sync(shared: &Shared, recording: u64, event: SyncEvent) -> bool {
    {
        let position_ms = position(shared);
        let mut current = shared.current();
        if current.recording != recording {
            return false;
        }
        match event {
            // Started again, it is not told step by step: what was said stays until it is corrected, or fails.
            SyncEvent::Status(status) if current.tried_again() && !matches!(status, SyncStatus::Corrected | SyncStatus::Unavailable { .. }) => {}
            SyncEvent::Status(status) => current.lyrics.sync = current.known_sync().or(Some(status)),
            SyncEvent::Times(times) => {
                if current.original.as_ref().and_then(|original| timed(original, &times)).is_none() {
                    return true;
                }
                let id = current.video_id.clone().unwrap_or_else(|| UNKNOWN.into());
                current.heard.insert(id, times);
                current.show(position_ms);
            }
        }
    }
    tell_lines(shared);
    true
}

#[cfg(test)]
impl PlaybackHub {
    /// Delivers `event` as the session of `recording` would.
    pub(super) fn deliver_sync(&self, recording: u64, event: SyncEvent) -> bool {
        land_sync(&self.shared, recording, event)
    }

    pub(super) fn recording(&self) -> u64 {
        self.shared.current().recording
    }

    pub(super) fn epoch(&self) -> u64 {
        self.shared.current().epoch
    }

    /// Lands `resolution` as the newest lookup of the track at `epoch` would (the loop's and "Try again"'s path).
    pub(super) fn apply_resolution(&self, epoch: u64, resolution: Resolution, live: Option<&NowPlaying>) -> bool {
        let number = self.shared.current().lookup;
        apply_resolution_to(&self.shared, Lookup { epoch, number }, resolution, Reading::Unread, live)
    }
}
