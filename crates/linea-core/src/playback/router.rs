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

/// What a source said in one read.
struct Read<'a> {
    source: &'a dyn NowPlayingSource,
    track: Option<NowPlaying>,
    volume: Option<Loudness>,
}

impl SourceRouter {
    pub fn new(fake: Option<Arc<FakeSource>>, player: Option<Arc<dyn NowPlayingSource>>, system: Option<Arc<dyn NowPlayingSource>>) -> Self {
        Self { fake, player, system }
    }

    /// The owner, its track and its volume, each source read once: the CLI may clear the fake, and the player
    /// may pause, between two reads. `None` with no source at all.
    fn owner(&self) -> Option<Read<'_>> {
        fn read(source: &dyn NowPlayingSource) -> Read<'_> {
            let (track, volume) = source.with_volume();
            Read { source, track, volume }
        }
        if let Some(fake) = self.fake.as_deref().map(|fake| read(fake)).filter(|fake| fake.track.is_some()) {
            return Some(fake);
        }
        let (player, system) = (self.player.as_deref().map(read), self.system.as_deref().map(read));
        let playing = |read: &Option<Read>| read.as_ref().is_some_and(|read| read.track.as_ref().is_some_and(|np| np.playing));
        let has_track = |read: &Option<Read>| read.as_ref().is_some_and(|read| read.track.is_some());
        if playing(&player) {
            player
        } else if playing(&system) {
            system
        } else if has_track(&player) {
            player
        } else {
            system
        }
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
        self.owner().map_or("none", |owner| owner.source.name())
    }

    fn current(&self) -> Option<NowPlaying> {
        self.owner()?.track
    }

    /// The system's word, the only one that comes late; the fake with a track owns the clock whatever the system says.
    fn answered(&self) -> bool {
        self.fake.as_ref().is_some_and(|fake| fake.current().is_some()) || self.system.as_ref().is_none_or(|system| system.answered())
    }

    /// The system's alone holds one.
    fn release(&self) -> bool {
        self.system.as_ref().is_some_and(|system| system.release())
    }

    fn watched(&self, seen: bool) {
        if let Some(system) = &self.system {
            system.watched(seen);
        }
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        self.owner().map_or((None, None), |owner| (owner.track, owner.volume))
    }

    fn ask_volume(&self) -> Option<u8> {
        self.owner()?.source.ask_volume()
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.owner().is_some_and(|owner| owner.source.set_volume(percent))
    }

    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        self.owner().is_some_and(|owner| owner.source.act(action, now_ms))
    }
}
