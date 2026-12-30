// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/windows_gsmtc.rs
//! The WinRT talk. Calls block (`.join()`) on the poller thread and on the caller of `act`.
use std::sync::Arc;

use linea_core::playback::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};
use windows::core::RuntimeType;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

use super::clocks::Clocks;
use super::mixer::app_of;
use super::wasapi::WindowsMixer;
use super::{now_playing_from_fields, pace, pick_session, poll, GsmtcFields, GsmtcStatus, Held};
use crate::latest::{now_ms, Latest};
use crate::own::OwnIdentity;
use crate::presence::Presence;
use crate::volume::Kept;
use crate::wake::{spawn_reader, Found, ReaderHandle, Wake};

fn manager() -> windows::core::Result<Manager> {
    Manager::RequestAsync()?.join()
}

fn sessions(manager: &Manager) -> windows::core::Result<Vec<Session>> {
    let view = manager.GetSessions()?;
    Ok((0..view.Size()?).filter_map(|i| view.GetAt(i).ok()).collect())
}

/// What the system tells of one listing: another session comes or goes, and what one of these plays, whether it does and where
/// it is changed. Heard for as long as this lives.
struct Ears {
    manager: (Manager, Option<i64>),
    sessions: Vec<(Session, [Option<i64>; 3])>,
}

impl Ears {
    fn of(manager: &Manager, sessions: &[Session], wake: &Wake) -> Self {
        fn rings<S: RuntimeType + 'static, A: RuntimeType + 'static>(wake: &Wake) -> TypedEventHandler<S, A> {
            let wake = wake.clone();
            TypedEventHandler::new(move |_, _| {
                wake.ring();
                Ok(())
            })
        }
        let of_one = |session: &Session| {
            let told = [session.MediaPropertiesChanged(&rings(wake)), session.PlaybackInfoChanged(&rings(wake)), session.TimelinePropertiesChanged(&rings(wake))];
            (session.clone(), told.map(Result::ok))
        };
        Self { manager: (manager.clone(), manager.SessionsChanged(&rings(wake)).ok()), sessions: sessions.iter().map(of_one).collect() }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        // One that is gone needs no goodbye.
        let (manager, listed) = &self.manager;
        let _ = listed.map(|token| manager.RemoveSessionsChanged(token));
        for (session, [media, playback, timeline]) in &self.sessions {
            let _ = media.map(|token| session.RemoveMediaPropertiesChanged(token));
            let _ = playback.map(|token| session.RemovePlaybackInfoChanged(token));
            let _ = timeline.map(|token| session.RemoveTimelinePropertiesChanged(token));
        }
    }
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

/// The Windows source: as the system tells of a change, and at the [`pace`] of what it may miss, reads every GSMTC session and
/// keeps the clock owner.
pub struct GsmtcSource {
    latest: Latest,
    kept: Kept<WindowsMixer>,
    wake: Wake,
    _reader: ReaderHandle,
}

impl GsmtcSource {
    pub fn start(own: OwnIdentity) -> Arc<Self> {
        let latest = Latest::with_own(own);
        let mut held: Option<Held<Manager>> = None;
        let mut presence = Presence::new("gsmtc session");
        let plays = latest.clone();
        let kept = Kept::start(WindowsMixer, Box::new(move || plays.current().and_then(|track| Some((app_of(&track.source)?, track.playing)))), Wake::default());
        let wake = Wake::default();
        let (rings, mut ears, mut clocks) = (wake.clone(), None, Clocks::default());
        let reader = spawn_reader("gsmtc", wake.clone(), latest.clone(), Some(kept.wake.clone()), pace, move || {
            // Heard before they are read: what changes between the two rings.
            let listed = |manager: &Manager| {
                let sessions = sessions(manager)?;
                ears = Some(Ears::of(manager, &sessions, &rings));
                Ok(sessions)
            };
            let sessions = poll(&mut held, manager, listed, &mut presence, now_ms).map(|sessions| clocks.go_on(sessions, now_ms()));
            Found { sessions, quiet: presence.quiet() }
        });
        Arc::new(Self { latest, kept, wake, _reader: reader })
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

    fn watched(&self, seen: bool) {
        self.wake.watched(seen);
        self.kept.wake.watched(seen);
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
