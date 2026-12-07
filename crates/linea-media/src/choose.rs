use linea_core::playback::NowPlaying;
use std::cmp::Reverse;

/// The one session that owns the clock among the ones the system reports (spec 4.2):
/// playing beats paused; among equals, the current `owner` keeps the clock (two players
/// playing at once must not flip-flop), then the freshest report, then the name, so the
/// choice is deterministic.
pub fn choose(candidates: Vec<NowPlaying>, owner: Option<&str>) -> Option<NowPlaying> {
    candidates
        .into_iter()
        .max_by_key(|np| (np.playing, owner == Some(np.source.as_str()), np.position_at_ms, Reverse(np.source.clone())))
}
