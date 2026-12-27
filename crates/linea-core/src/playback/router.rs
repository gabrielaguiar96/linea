use std::sync::Arc;

use super::fake_source::FakeSource;
use super::now_playing::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};

/// Who owns the clock (spec 4.2, plan 5). The first that holds, in this order: the fake source
/// with a track (control builds only pass one); Linea's player playing; the system playing;
/// the player with a track; the system. One rule, no fallback chain.
pub struct SourceRouter {
    fake: Option<Arc<FakeSource>>,
    player: Option<Arc<dyn NowPlayingSource>>,
    system: Option<Arc<dyn NowPlayingSource>>,
}

impl SourceRouter {
    pub fn new(fake: Option<Arc<FakeSource>>, player: Option<Arc<dyn NowPlayingSource>>, system: Option<Arc<dyn NowPlayingSource>>) -> Self {
        Self { fake, player, system }
    }

    /// The owner and its track, each source read once: the CLI may clear the fake, and the player
    /// may pause, between two reads.
    fn owner(&self) -> (Option<&dyn NowPlayingSource>, Option<NowPlaying>) {
        if let Some(fake) = &self.fake {
            if let Some(np) = fake.current() {
                return (Some(fake.as_ref()), Some(np));
            }
        }
        let player = self.player.as_deref().map(|source| (source, source.current()));
        let system = self.system.as_deref().map(|source| (source, source.current()));
        let playing = |read: &Option<(&dyn NowPlayingSource, Option<NowPlaying>)>| {
            read.as_ref().is_some_and(|(_, np)| np.as_ref().is_some_and(|np| np.playing))
        };
        let has_track = |read: &Option<(&dyn NowPlayingSource, Option<NowPlaying>)>| read.as_ref().is_some_and(|(_, np)| np.is_some());
        let chosen = if playing(&player) {
            player
        } else if playing(&system) {
            system
        } else if has_track(&player) {
            player
        } else {
            system
        };
        chosen.map_or((None, None), |(source, np)| (Some(source), np))
    }

    /// Pauses the system's player, and only when it is playing: Linea's own player is about to
    /// play, and two players at once would mix. `None` when it was not playing (or there is none),
    /// so nothing was asked; otherwise whether it took the pause. Asked once, never again.
    pub fn pause_system(&self, now_ms: u64) -> Option<bool> {
        let system = self.system.as_deref()?;
        system.current().filter(|np| np.playing)?;
        Some(system.act(PlaybackAction::Pause, now_ms))
    }
}

impl NowPlayingSource for SourceRouter {
    fn name(&self) -> &'static str {
        self.owner().0.map_or("none", |source| source.name())
    }

    fn current(&self) -> Option<NowPlaying> {
        self.owner().1
    }

    /// The system's word, the only one that comes late; the fake with a track owns the clock whatever the system says.
    fn answered(&self) -> bool {
        self.fake.as_ref().is_some_and(|fake| fake.current().is_some()) || self.system.as_ref().is_none_or(|system| system.answered())
    }

    /// The system's alone holds one.
    fn release(&self) -> bool {
        self.system.as_ref().is_some_and(|system| system.release())
    }

    fn volume(&self) -> Option<Loudness> {
        self.owner().0?.volume()
    }

    fn ask_volume(&self) -> Option<u8> {
        self.owner().0?.ask_volume()
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.owner().0.is_some_and(|source| source.set_volume(percent))
    }

    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        self.owner().0.is_some_and(|source| source.act(action, now_ms))
    }
}
