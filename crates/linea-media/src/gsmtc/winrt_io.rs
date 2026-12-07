// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs
//! The WinRT talk. Calls block (`.get()`) on the poller thread and on the caller of `act`.
use std::sync::Arc;
use std::time::Duration;

use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

use super::{app_id_for_source, now_playing_from_fields, GsmtcFields, GsmtcStatus};
use crate::latest::{now_ms, spawn_poller, Latest, PollerHandle};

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

fn read_all(manager: &Manager) -> Result<Vec<NowPlaying>, String> {
    let sessions = sessions(manager).map_err(|e| e.to_string())?;
    let read_at = now_ms();
    // A session that fails to answer (its app is closing) is skipped, not fatal.
    Ok(sessions.iter().filter_map(|s| fields(s).ok()).filter_map(|f| now_playing_from_fields(&f, read_at)).collect())
}

fn perform(app_id: &str, action: PlaybackAction) -> windows::core::Result<bool> {
    let manager = manager()?;
    let Some(session) = sessions(&manager)?
        .into_iter()
        .find(|s| s.SourceAppUserModelId().map(|id| id.to_string_lossy() == app_id).unwrap_or(false))
    else {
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
        let poller = spawn_poller("gsmtc", POLL, latest.clone(), move || {
            if cached.is_none() {
                cached = Some(manager().map_err(|e| e.to_string())?);
            }
            let result = read_all(cached.as_ref().expect("set above"));
            if result.is_err() {
                cached = None; // ask for a fresh manager on the next read
            }
            result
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
        let Some(app_id) = app_id_for_source(&current.source) else { return false };
        perform(app_id, action).unwrap_or_else(|error| {
            tracing::warn!(%error, ?action, "gsmtc action failed");
            false
        })
    }
}
