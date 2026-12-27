// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs
//! The WinRT talk. Calls block (`.join()`) on the poller thread and on the caller of `act`.
use std::sync::Arc;
use std::time::Duration;

use linea_core::playback::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

use super::mixer::app_of;
use super::wasapi::WindowsMixer;
use super::{now_playing_from_fields, pick_session, poll, GsmtcFields, GsmtcStatus, Held};
use crate::latest::{now_ms, spawn_poller, Latest, PollerHandle};
use crate::own::OwnIdentity;
use crate::presence::Presence;
use crate::volume::Kept;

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

impl super::SessionRead for Session {
    type Error = windows::core::Error;

    fn app_id(&self) -> windows::core::Result<String> {
        Ok(self.SourceAppUserModelId()?.to_string_lossy())
    }

    fn read(&self) -> windows::core::Result<Option<NowPlaying>> {
        fields(self).map(|f| now_playing_from_fields(&f, now_ms()))
    }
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
    kept: Kept<WindowsMixer>,
    _poller: PollerHandle,
}

impl GsmtcSource {
    pub fn start(own: OwnIdentity) -> Arc<Self> {
        let latest = Latest::with_own(own);
        let mut held: Option<Held<Manager>> = None;
        let mut presence = Presence::new("gsmtc session");
        let poller = spawn_poller("gsmtc", POLL, latest.clone(), move || poll(&mut held, manager, sessions, &mut presence, now_ms));
        let plays = latest.clone();
        let kept = Kept::start(WindowsMixer, Box::new(move || plays.current().and_then(|track| Some((app_of(&track.source)?, track.playing)))));
        Arc::new(Self { latest, kept, _poller: poller })
    }
}

impl NowPlayingSource for GsmtcSource {
    fn name(&self) -> &'static str {
        "gsmtc"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.latest.current()
    }

    fn answered(&self) -> bool {
        self.latest.answered()
    }

    fn release(&self) -> bool {
        self.latest.release()
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        let track = self.current();
        let volume = track.as_ref().and_then(|track| self.kept.volume.of(&app_of(&track.source)?));
        (track, volume)
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.kept.volume.set(percent)
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        let Some(current) = self.current() else { return false };
        perform(&current, action).unwrap_or_else(|error| {
            tracing::warn!(%error, ?action, "gsmtc action failed");
            false
        })
    }
}
