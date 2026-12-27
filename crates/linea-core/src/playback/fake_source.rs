use std::sync::Mutex;

use super::now_playing::{NowPlaying, NowPlayingSource, PlaybackAction};

/// A now-playing source driven by hand (control CLI, tests): no real player involved.
#[derive(Debug, Default)]
pub struct FakeSource {
    inner: Mutex<Option<NowPlaying>>,
    volume: Mutex<Option<u8>>,
}

impl FakeSource {
    pub fn set(&self, now_playing: Option<NowPlaying>) {
        *self.inner.lock().unwrap_or_else(|e| e.into_inner()) = now_playing;
    }

    /// How loud it plays from now on; `None`, as at first: a player that takes no volume.
    pub fn plays_at(&self, volume: Option<u8>) {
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

    fn volume(&self) -> Option<u8> {
        *self.volume.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.volume.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|volume| *volume = percent.min(100)).is_some()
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
