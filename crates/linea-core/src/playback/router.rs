use std::sync::Arc;

use super::fake_source::FakeSource;
use super::now_playing::{NowPlaying, NowPlayingSource, PlaybackAction};

/// Who owns the clock (spec 4.2): the fake source while it has a track (control builds only
/// pass one), otherwise the platform source. One rule, no fallback chain.
pub struct SourceRouter {
    fake: Option<Arc<FakeSource>>,
    system: Option<Arc<dyn NowPlayingSource>>,
}

impl SourceRouter {
    pub fn new(fake: Option<Arc<FakeSource>>, system: Option<Arc<dyn NowPlayingSource>>) -> Self {
        Self { fake, system }
    }

    fn owner(&self) -> Option<&dyn NowPlayingSource> {
        match &self.fake {
            Some(fake) if fake.current().is_some() => Some(fake.as_ref()),
            _ => self.system.as_deref(),
        }
    }
}

impl NowPlayingSource for SourceRouter {
    fn name(&self) -> &'static str {
        self.owner().map_or("none", |source| source.name())
    }

    fn current(&self) -> Option<NowPlaying> {
        // One read of the fake: the CLI may clear it between two.
        self.fake.as_ref().and_then(|fake| fake.current()).or_else(|| self.system.as_ref()?.current())
    }

    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        self.owner().is_some_and(|source| source.act(action, now_ms))
    }
}
