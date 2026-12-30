//! Where each session's song is, across what Windows tells apart: that it plays or stopped is one event, where it was at that
//! moment is another, a little later or never. Read between the two, a song that stops would be back where it last said it
//! was, and one that goes on would be as far ahead as it was stopped for.
use std::collections::HashMap;

use linea_core::playback::NowPlaying;

/// What a session said of its place, and what came of it.
struct Clock {
    /// The place it told, and when it held.
    told: (u64, u64),
    /// The song by the clock that goes on from there.
    now: NowPlaying,
}

/// One clock for each session, by its app and its place among the app's, as in [`super::session_name`].
#[derive(Default)]
pub(crate) struct Clocks(HashMap<(String, usize, usize), Clock>);

impl Clocks {
    /// `sessions` as they were read at `now_ms`. While a session's word of its place is the one it had, its song goes on from
    /// where it was here: a change of anything else only stops it there or lets it go on. A new word of it is always taken.
    pub(crate) fn go_on(&mut self, sessions: Vec<NowPlaying>, now_ms: u64) -> Vec<NowPlaying> {
        let sources: Vec<String> = sessions.iter().map(|np| np.source.clone()).collect();
        let place = |at: usize| {
            let listed = |sources: &[String], source: &String| sources.iter().filter(|other| *other == source).count();
            (sources[at].clone(), listed(&sources[..at], &sources[at]), listed(&sources, &sources[at]))
        };
        let mut before = std::mem::take(&mut self.0);
        let mut goes_on = |(at, np): (usize, NowPlaying)| {
            let (place, told) = (place(at), (np.position_ms, np.position_at_ms));
            let now = match before.remove(&place) {
                Some(clock) if clock.told == told && clock.now.playing == np.playing => NowPlaying { position_ms: clock.now.position_ms, position_at_ms: clock.now.position_at_ms, ..np },
                Some(clock) if clock.told == told => NowPlaying { position_ms: clock.now.position_now(now_ms), position_at_ms: now_ms, ..np },
                _ => np,
            };
            self.0.insert(place, Clock { told, now: now.clone() });
            now
        };
        sessions.into_iter().enumerate().map(&mut goes_on).collect()
    }
}
