// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs (leitura e controle), com o relógio
// corrigido: a posição vale no LastUpdatedTime da sessão, não na hora da leitura (spike, results/clock.md).
//! Windows: the Global System Media Transport Controls. Sessions only update on events, so a
//! position is anchored at the session's `LastUpdatedTime`. The parser is pure and builds
//! everywhere; the WinRT talk is Windows-only.

// The parser is only called by this platform's reader; elsewhere it is exercised by the tests.
#![cfg_attr(not(windows), allow(dead_code))]

mod clocks;
mod mixer;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
mod winrt_io;

#[cfg(windows)]
pub use winrt_io::GsmtcSource;

use std::time::Duration;

use linea_core::playback::NowPlaying;

use crate::presence::Presence;
use crate::wake::{Look, RETRY};

/// 100 ns intervals from 1601-01-01 (WinRT `DateTime`) to 1970-01-01 UTC.
const UNIX_EPOCH_IN_UNIVERSAL_TIME: i64 = 116_444_736_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
const SOURCE_PREFIX: &str = "gsmtc:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GsmtcStatus {
    Playing,
    Paused,
    Stopped,
    Other,
}

/// One session's fields, as WinRT reports them.
#[derive(Debug, Clone)]
pub(crate) struct GsmtcFields {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub status: GsmtcStatus,
    pub position_ticks: i64,
    pub end_ticks: i64,
    pub last_updated_universal: i64,
}

/// WinRT `DateTime::UniversalTime` → unix ms (0 before 1970).
pub(crate) fn universal_time_to_unix_ms(universal: i64) -> u64 {
    u64::try_from(universal.saturating_sub(UNIX_EPOCH_IN_UNIVERSAL_TIME) / TICKS_PER_MS).unwrap_or(0)
}

/// `gsmtc:Spotify.exe` → `Spotify.exe`; `None` for another platform's source.
pub(crate) fn app_id_for_source(source: &str) -> Option<&str> {
    source.strip_prefix(SOURCE_PREFIX)
}

/// One session, read at unix ms `read_at_ms`, as a track. The position holds at the session's
/// `LastUpdatedTime`; when that is unknown or ahead of the read, at the read. `None` without
/// title and artist.
pub(crate) fn now_playing_from_fields(f: &GsmtcFields, read_at_ms: u64) -> Option<NowPlaying> {
    let (title, artist) = (f.title.trim(), f.artist.trim());
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    let updated = universal_time_to_unix_ms(f.last_updated_universal);
    Some(NowPlaying {
        source: format!("{SOURCE_PREFIX}{}", f.app_id),
        title: title.to_string(),
        artist: artist.to_string(),
        album: f.album.as_deref().map(str::trim).filter(|a| !a.is_empty()).map(str::to_string),
        duration_ms: u64::try_from(f.end_ticks / TICKS_PER_MS).ok().filter(|ms| *ms > 0),
        position_ms: u64::try_from(f.position_ticks / TICKS_PER_MS).unwrap_or(0),
        position_at_ms: if updated == 0 || updated > read_at_ms { read_at_ms } else { updated },
        playing: f.status == GsmtcStatus::Playing,
        video_id: None,
        rate_permille: None,
    })
}

/// The session `act` should drive: the current track's app, and among its sessions (two browser
/// profiles, say) the one showing the current track, playing first.
pub(crate) fn pick_session(sessions: &[GsmtcFields], current: &NowPlaying) -> Option<usize> {
    let app_id = app_id_for_source(&current.source)?;
    sessions
        .iter()
        .enumerate()
        .filter(|(_, f)| f.app_id == app_id)
        .max_by_key(|(i, f)| {
            let same_track = f.title.trim() == current.title && f.artist.trim() == current.artist;
            (same_track, f.status == GsmtcStatus::Playing, std::cmp::Reverse(*i))
        })
        .map(|(i, _)| i)
}

/// One GSMTC session, as the reader sees it: its app id (AUMID) and its read. WinRT's `Session` in
/// the app; a stand-in in the tests.
pub(crate) trait SessionRead {
    type Error: std::fmt::Display;
    fn app_id(&self) -> Result<String, Self::Error>;
    /// Its track, read now (`None`: it names none).
    fn read(&self) -> Result<Option<NowPlaying>, Self::Error>;
}

/// The name of a session for [`Presence`]: its place among the `count` sessions listed under its
/// app id, then the app id (`1/2 chrome`; the place comes first, so no app id can spell another
/// session's name).
pub(crate) fn session_name(app_id: &str, place: usize, count: usize) -> String {
    format!("{}/{count} {app_id}", place + 1)
}

/// Every listed session, by the rule of [`Presence`]: a session is there while `GetSessions` lists
/// it, and one whose read fails is its own last answer under the limit, while every session that
/// answers is read fresh. A browser lists several sessions under one app id and WinRT gives a
/// session no other identity, so a session is known by its app id and its place among the sessions
/// listed under that app id ([`session_name`]): a failed tab never drops out for a tick and hands
/// the clock to its paused sibling (two track switches: to the sibling, and back when it answers
/// again), and it hides nothing of the tabs that answer. The count is part of the name: when a tab
/// opens or closes, the places may name other sessions, so no last answer is carried across that
/// change (a tab closed during a failure is gone, and a tab that fails right then is left out until
/// it answers: the two track switches above, when a sibling is there). Known cost: the place assumes
/// `GetSessions` keeps its order while the count stays the same. A reorder, or a tab closed and
/// another opened within one read, while the session that moved fails, reads another
/// session's last answer for up to `QUIET_LIMIT_MS` (30 s); whether WinRT returns the same session
/// objects from one listing to the next (an identity that could replace the place) is still to be
/// measured on Windows. A session whose app id cannot be read has no name: it is read when it
/// answers and left out when it does not, and it is counted under no app id, so its siblings' places
/// and count shift as if it had closed (the change above). Each session is stamped right after its
/// own read: a slow session before it must not age its clock.
pub(crate) fn read_sessions<S: SessionRead>(sessions: &[S], presence: &mut Presence, now_ms: impl Fn() -> u64) -> Vec<NowPlaying> {
    let ids: Vec<Option<String>> = sessions.iter().map(|session| session.app_id().ok()).collect();
    let count = |id: &str| ids.iter().flatten().filter(|other| other.as_str() == id).count();
    // Each session's name, in the listing's order (`None`: its app id cannot be read).
    let mut seen: Vec<&str> = Vec::new();
    let names: Vec<Option<String>> = ids
        .iter()
        .map(|id| {
            let id = id.as_deref()?;
            let place = seen.iter().filter(|other| **other == id).count();
            seen.push(id);
            Some(session_name(id, place, count(id)))
        })
        .collect();
    presence.listed(&names.iter().flatten().cloned().collect::<Vec<_>>());
    let mut tracks = Vec::new();
    for (session, name) in sessions.iter().zip(&names) {
        match name {
            None => tracks.extend(session.read().ok().flatten()),
            Some(name) => tracks.extend(presence.answered(name, session.read(), now_ms())),
        }
    }
    tracks
}

/// How long one manager is read. Its sessions are copies that its process keeps by the system's events, and one that misses
/// an event stays as it was until the next change: a song that plays reads as stopped, or with no length. Measured on
/// Windows 11, 8 readers of each kind over the same 73 openings of a browser: held for good, 18 of 584 times one was still
/// wrong 2.6 s on, and another manager in the same process was right in all 18; renewed every 2 s, none. A request takes
/// 14 ms: too much for every read.
pub(crate) const RENEW_MS: u64 = 2_000;

/// The sessions tell of every change, position included (it holds at `LastUpdatedTime`), so nothing is read at a pace but for
/// the event a manager misses ([`RENEW_MS`]): while the window is on the screen, another one says how it all is, and as it
/// comes back it is read at once.
pub(crate) fn pace(look: Look) -> Option<Duration> {
    match look {
        Look { unsure: true, .. } => Some(RETRY),
        // A little more, so that by then the one held is old.
        Look { seen: true, .. } => Some(Duration::from_millis(RENEW_MS + 20)),
        Look { seen: false, .. } => None,
    }
}

/// The manager in use, and since when (unix ms).
pub(crate) struct Held<M> {
    manager: M,
    since: u64,
}

/// One poll of the GSMTC reader: the manager (`held`, asked for with `manager` when there is none or it is
/// [`RENEW_MS`] old; one that does not come leaves the held one in its place, and is asked for again at the next poll), its
/// listing (`sessions`), then each session. A listing that gets no answer, and a manager
/// that does not come after a listing that named players, are the listing with no answer (the rule
/// and limit of [`Presence`]); the next poll asks for a fresh manager. With no manager and no
/// listing yet, the source cannot be read (`Err`: nothing is held).
pub(crate) fn poll<M, S: SessionRead, E: std::fmt::Display>(
    held: &mut Option<Held<M>>,
    manager: impl FnOnce() -> Result<M, E>,
    sessions: impl FnOnce(&M) -> Result<Vec<S>, E>,
    presence: &mut Presence,
    now_ms: impl Fn() -> u64,
) -> Result<Vec<NowPlaying>, String> {
    let since = now_ms();
    if held.as_ref().is_none_or(|held| since.abs_diff(held.since) >= RENEW_MS) {
        match manager() {
            Ok(manager) => *held = Some(Held { manager, since }),
            Err(error) if held.is_some() => tracing::debug!(%error, "no other gsmtc manager: the one held is read on"),
            Err(error) if presence.has_players() => return Ok(presence.unlisted(error, now_ms())),
            Err(error) => return Err(error.to_string()),
        }
    }
    match sessions(&held.as_ref().expect("set above").manager) {
        Ok(sessions) => Ok(read_sessions(&sessions, presence, now_ms)),
        Err(error) => {
            *held = None;
            Ok(presence.unlisted(error, now_ms()))
        }
    }
}
