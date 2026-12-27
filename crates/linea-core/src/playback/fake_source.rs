use std::sync::Mutex;

use super::now_playing::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};

/// A now-playing source driven by hand (control CLI, tests): no real player involved.
#[derive(Debug, Default)]
pub struct FakeSource {
    inner: Mutex<Option<NowPlaying>>,
    volume: Mutex<FakeVolume>,
}

/// The volume of the fake player.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FakeVolume {
    /// It takes none.
    #[default]
    None,
    At(u8),
    /// The system would ask the person first, who will answer `allows`; it is at `at`.
    Unasked { at: u8, allows: bool },
}

impl FakeSource {
    pub fn set(&self, now_playing: Option<NowPlaying>) {
        *self.inner.lock().unwrap_or_else(|e| e.into_inner()) = now_playing;
    }

    /// How loud it plays from now on.
    pub fn plays_at(&self, volume: FakeVolume) {
        *self.volume.lock().unwrap_or_else(|e| e.into_inner()) = volume;
    }
}

impl NowPlayingSource for FakeSource {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        let volume = match *self.volume.lock().unwrap_or_else(|e| e.into_inner()) {
            FakeVolume::None => None,
            FakeVolume::At(percent) => Some(Loudness::At(percent)),
            FakeVolume::Unasked { .. } => Some(Loudness::Unasked),
        };
        (self.current(), volume)
    }

    fn ask_volume(&self) -> Option<u8> {
        let mut volume = self.volume.lock().unwrap_or_else(|e| e.into_inner());
        if let FakeVolume::Unasked { at, allows } = *volume {
            *volume = if allows { FakeVolume::At(at) } else { FakeVolume::None };
        }
        if let FakeVolume::At(percent) = *volume { Some(percent) } else { None }
    }

    fn set_volume(&self, percent: u8) -> bool {
        let takes = matches!(self.volume(), Some(Loudness::At(_)));
        if takes {
            self.plays_at(FakeVolume::At(percent.min(100)));
        }
        takes
    }

    /// Apply a transport action at `now_ms`, re-anchoring the position so the clock stays exact.
    /// `false` when nothing is playing, and for skips: the fake has no queue.
    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(np) = guard.as_mut() else { return false };
        let position = match action {
            PlaybackAction::Next | PlaybackAction::Previous => return false,
            PlaybackAction::Seek(position) => position,
            PlaybackAction::Play | PlaybackAction::Pause => np.position_now(now_ms),
        };
        np.position_ms = position;
        np.position_at_ms = now_ms;
        match action {
            PlaybackAction::Play => np.playing = true,
            PlaybackAction::Pause => np.playing = false,
            _ => {}
        }
        true
    }
}
