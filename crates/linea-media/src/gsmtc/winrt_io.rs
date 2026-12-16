// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs
//! The WinRT talk. Calls block (`.join()`) on the poller thread and on the caller of `act`.
use std::sync::Arc;
use std::time::Duration;

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

use super::{now_playing_from_fields, pick_session, GsmtcFields, GsmtcStatus};
use crate::latest::{now_ms, spawn_poller, Latest, PollerHandle};
use crate::presence::Presence;

const POLL: Duration = Duration::from_millis(250);

fn manager() -> windows::core::Result<Manager> {
    Manager::RequestAsync()?.join()
}

fn sessions(manager: &Manager) -> windows::core::Result<Vec<Session>> {
    let view = manager.GetSessions()?;
    Ok((0..view.Size()?).filter_map(|i| view.GetAt(i).ok()).collect())
}

fn status(status: Status) -> GsmtcStatus {
    match status {
        Status::Playing => GsmtcStatus::Playing,
        Status::Paused => GsmtcStatus::Paused,
        Status::Stopped => GsmtcStatus::Stopped,
        _ => GsmtcStatus::Other,
    }
}

fn fields(session: &Session) -> windows::core::Result<GsmtcFields> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let timeline = session.GetTimelineProperties()?;
    let album = properties.AlbumTitle()?.to_string_lossy();
    Ok(GsmtcFields {
        app_id: session.SourceAppUserModelId()?.to_string_lossy(),
        title: properties.Title()?.to_string_lossy(),
        artist: properties.Artist()?.to_string_lossy(),
        album: (!album.is_empty()).then_some(album),
        status: status(session.GetPlaybackInfo()?.PlaybackStatus()?),
        position_ticks: timeline.Position()?.Duration,
        end_ticks: timeline.EndTime()?.Duration,
        last_updated_universal: timeline.LastUpdatedTime()?.UniversalTime,
    })
}

/// Every listed session, by the rule of [`Presence`]: a session is there while `GetSessions` lists
/// it, known by its app id; one whose read fails is its last answer under the limit (a session
/// whose app id cannot be read has no name to hold, and is left out). Each one is stamped right
/// after its own read: a slow session before it must not age its clock.
fn read_sessions(sessions: &[Session], presence: &mut Presence) -> Vec<NowPlaying> {
    let named: Vec<(String, &Session)> = sessions.iter().filter_map(|s| Some((s.SourceAppUserModelId().ok()?.to_string_lossy(), s))).collect();
    presence.listed(&named.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>());
    named
        .iter()
        .filter_map(|(name, session)| {
            let outcome = fields(session).map(|f| now_playing_from_fields(&f, now_ms()));
            presence.answered(name, outcome, now_ms())
        })
        .collect()
}

fn perform(current: &NowPlaying, action: PlaybackAction) -> windows::core::Result<bool> {
    let manager = manager()?;
    let read: Vec<(Session, GsmtcFields)> = sessions(&manager)?.into_iter().filter_map(|s| fields(&s).ok().map(|f| (s, f))).collect();
    let candidates: Vec<GsmtcFields> = read.iter().map(|(_, f)| f.clone()).collect();
    let Some((session, _)) = pick_session(&candidates, current).and_then(|i| read.into_iter().nth(i)) else {
        return Ok(false);
    };
    match action {
        PlaybackAction::Play => session.TryPlayAsync()?.join(),
        PlaybackAction::Pause => session.TryPauseAsync()?.join(),
        PlaybackAction::Next => session.TrySkipNextAsync()?.join(),
        PlaybackAction::Previous => session.TrySkipPreviousAsync()?.join(),
        PlaybackAction::Seek(ms) => {
            let ticks = i64::try_from(ms).unwrap_or(i64::MAX / 10_000).saturating_mul(10_000);
            session.TryChangePlaybackPositionAsync(ticks)?.join()
        }
    }
}

/// The Windows source: every 250 ms, read every GSMTC session and keep the clock owner.
pub struct GsmtcSource {
    latest: Latest,
    _poller: PollerHandle,
}

impl GsmtcSource {
    pub fn start() -> Arc<Self> {
        let latest = Latest::default();
        let mut cached: Option<Manager> = None;
        let mut presence = Presence::new("gsmtc session");
        let poller = spawn_poller("gsmtc", POLL, latest.clone(), move || {
            if cached.is_none() {
                cached = Some(manager().map_err(|e| e.to_string())?);
            }
            let listing = sessions(cached.as_ref().expect("set above"));
            match listing {
                Ok(sessions) => Ok(read_sessions(&sessions, &mut presence)),
                // The listing got no answer: the last one stands, and the next read asks for a
                // fresh manager.
                Err(error) => {
                    cached = None;
                    Ok(presence.unlisted(error, now_ms()))
                }
            }
        });
        Arc::new(Self { latest, _poller: poller })
    }
}

impl NowPlayingSource for GsmtcSource {
    fn name(&self) -> &'static str {
        "gsmtc"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.latest.current()
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        let Some(current) = self.current() else { return false };
        perform(&current, action).unwrap_or_else(|error| {
            tracing::warn!(%error, ?action, "gsmtc action failed");
            false
        })
    }
}
