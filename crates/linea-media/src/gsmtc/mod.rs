// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs (leitura e controle), com o relógio
// corrigido: a posição vale no LastUpdatedTime da sessão, não na hora da leitura (spike, results/clock.md).
//! Windows: the Global System Media Transport Controls. Sessions only update on events, so a
//! position is anchored at the session's `LastUpdatedTime`. The parser is pure and builds
//! everywhere; the WinRT talk is Windows-only.

// The parser is only called by this platform's reader; elsewhere it is exercised by the tests.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(test)]
mod tests;
#[cfg(windows)]
mod winrt_io;

#[cfg(windows)]
pub use winrt_io::GsmtcSource;

use linea_core::playback::NowPlaying;

use crate::presence::Presence;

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

/// Every listed session, by the rule of [`Presence`]: a session is there while `GetSessions` lists
/// it, known by its app id, and one whose read fails is its last answer under the limit. A browser
/// may list several sessions under one app id, and nothing tells them apart from one listing to the
/// next, so the app id names them together: their tracks when every one of them answered, or else
/// their last full answer (under the same limit). A failed tab thus never drops out for a tick and
/// hands the clock to its paused sibling (a new epoch, then another when it answers again). A
/// session whose app id cannot be read has no name: it is read when it answers and left out when it
/// does not. Each name is stamped right after its own reads: a slow session before it must not age
/// its clock.
pub(crate) fn read_sessions<S: SessionRead>(sessions: &[S], presence: &mut Presence, now_ms: impl Fn() -> u64) -> Vec<NowPlaying> {
    // The listing, in order: each app id once, where it first appears, and each session with none.
    enum Slot<'a, S> {
        Named(String, Vec<&'a S>),
        Unnamed(&'a S),
    }
    let mut slots: Vec<Slot<S>> = Vec::new();
    for session in sessions {
        let Ok(id) = session.app_id() else {
            slots.push(Slot::Unnamed(session));
            continue;
        };
        match slots.iter_mut().find_map(|slot| match slot {
            Slot::Named(name, members) if *name == id => Some(members),
            _ => None,
        }) {
            Some(members) => members.push(session),
            None => slots.push(Slot::Named(id, vec![session])),
        }
    }
    let names: Vec<String> = slots.iter().filter_map(|slot| if let Slot::Named(name, _) = slot { Some(name.clone()) } else { None }).collect();
    presence.listed(&names);
    let mut tracks = Vec::new();
    for slot in &slots {
        match slot {
            Slot::Unnamed(session) => tracks.extend(session.read().ok().flatten()),
            Slot::Named(name, members) => {
                let mut outcome: Result<Vec<NowPlaying>, S::Error> = Ok(Vec::new());
                for member in members {
                    match (member.read(), &mut outcome) {
                        (Ok(track), Ok(read)) => read.extend(track),
                        (Err(error), Ok(_)) => outcome = Err(error),
                        (_, Err(_)) => {}
                    }
                }
                tracks.extend(presence.answered_all(name, outcome, now_ms()));
            }
        }
    }
    tracks
}

/// One poll of the GSMTC reader: the manager (`cached`, asked for with `manager` when there is
/// none), its listing (`sessions`), then each session. A listing that gets no answer, and a manager
/// that does not come after a listing that named players, are the listing with no answer (the rule
/// and limit of [`Presence`]); the next poll asks for a fresh manager. With no manager and no
/// listing yet, the source cannot be read (`Err`: nothing is held).
pub(crate) fn poll<M, S: SessionRead, E: std::fmt::Display>(
    cached: &mut Option<M>,
    manager: impl FnOnce() -> Result<M, E>,
    sessions: impl FnOnce(&M) -> Result<Vec<S>, E>,
    presence: &mut Presence,
    now_ms: impl Fn() -> u64,
) -> Result<Vec<NowPlaying>, String> {
    if cached.is_none() {
        match manager() {
            Ok(fresh) => *cached = Some(fresh),
            Err(error) if presence.has_players() => return Ok(presence.unlisted(error, now_ms())),
            Err(error) => return Err(error.to_string()),
        }
    }
    match sessions(cached.as_ref().expect("set above")) {
        Ok(sessions) => Ok(read_sessions(&sessions, presence, now_ms)),
        Err(error) => {
            *cached = None;
            Ok(presence.unlisted(error, now_ms()))
        }
    }
}
