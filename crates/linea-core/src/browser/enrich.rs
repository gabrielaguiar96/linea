//! The one rule by which a browser's report says more of the track the system already shows: its video's id and its exact
//! position. A report never brings a track of its own, and never says anything of Linea's own player (plan 7, Global
//! Constraints).
use std::sync::{Arc, Mutex};

use super::cell::{BrowserCell, Seen};
use super::report::{BrowserReport, Names};
use crate::playback::{advanced_ms, now_ms, NowPlaying, NowPlayingSource, PlaybackAction};

/// The two clocks read the same `<video>`, the system's by way of the browser: this far apart, they are two videos.
pub const BROWSER_MAX_SKEW_MS: u64 = 5_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Enriched {
    pub now_playing: Option<NowPlaying>,
    /// The report that did it.
    pub matched: Option<BrowserReport>,
}

/// `source`'s track with what the tab that plays it says, at `now_ms`. Of several that match, the newest report; of two as
/// new, the lower tab.
pub fn enrich(source: Option<NowPlaying>, seen: &[Seen], now_ms: u64) -> Enriched {
    let Some(np) = source else { return Enriched { now_playing: None, matched: None } };
    if np.is_lineas() {
        return Enriched { now_playing: Some(np), matched: None };
    }
    let matching = seen.iter().filter(|seen| matches(&np, seen, now_ms));
    let Some(best) = matching.max_by_key(|seen| (seen.report.position_at_ms, std::cmp::Reverse(seen.report.tab_id))) else {
        return Enriched { now_playing: Some(np), matched: None };
    };
    Enriched { now_playing: Some(told(np, best)), matched: Some(best.report.clone()) }
}

fn matches(np: &NowPlaying, seen: &Seen, now_ms: u64) -> bool {
    let (report, names) = (&seen.report, Names::new(&np.title, &np.artist));
    let Some(video) = seen.video.as_ref().filter(|_| !seen.stale_title) else { return false };
    if seen.ads.contains(&names) {
        return true;
    }
    // An ad has a clock and a state of its own: neither says which video it interrupts.
    let together = || report.playing == np.playing && position_now(report, now_ms).abs_diff(np.position_now(now_ms)) <= BROWSER_MAX_SKEW_MS;
    names == *video && (report.ad || together())
}

fn position_now(report: &BrowserReport, now_ms: u64) -> u64 {
    let moved = if report.playing { advanced_ms(now_ms.saturating_sub(report.position_at_ms), report.rate_permille) } else { 0 };
    report.position_ms + moved
}

fn told(np: NowPlaying, seen: &Seen) -> NowPlaying {
    let report = &seen.report;
    // What the system says of an ad is the ad's: its names and its length are not the video's.
    let of_an_ad = report.ad || seen.ads.contains(&Names::new(&np.title, &np.artist));
    let np = match &seen.video {
        Some(video) if of_an_ad => NowPlaying { title: video.title.clone(), artist: video.artist.clone(), album: None, duration_ms: None, ..np },
        _ => np,
    };
    NowPlaying {
        video_id: Some(report.video_id.clone()),
        // In an ad, the song waits where the ad found it.
        playing: report.playing && !report.ad,
        position_ms: seen.content_ms,
        position_at_ms: report.position_at_ms,
        duration_ms: report.duration_ms.or(np.duration_ms),
        rate_permille: report.rate_permille.or(np.rate_permille),
        ..np
    }
}

/// How long a new name waits for the word of the tab that had the track: it speaks within 100 ms of a change, and twice a
/// second anyway.
pub(super) const AHEAD_MS: u64 = 700;

/// The system may tell of a tab's change before the tab does: for that moment an ad, or the next video, would be a track of
/// nobody's, and the lyrics would go and come back. The track stays as it was until the tab's next word.
#[derive(Default)]
pub(super) struct Ahead {
    /// The last track a tab said more of, and the system's own names for it.
    agreed: Option<(Names, Enriched)>,
    /// When the system was first seen with other names.
    since: Option<u64>,
}

impl Ahead {
    pub(super) fn settle(&mut self, source: Option<NowPlaying>, seen: &[Seen], now_ms: u64) -> Enriched {
        let now = enrich(source.clone(), seen, now_ms);
        if let (Some(np), Some(_)) = (&source, &now.matched) {
            *self = Self { agreed: Some((Names::new(&np.title, &np.artist), now.clone())), since: None };
            return now;
        }
        if let (Some(np), Some((names, before))) = (&source, &self.agreed) {
            let since = *self.since.get_or_insert(now_ms);
            let same_player = before.now_playing.as_ref().is_some_and(|agreed| agreed.source == np.source);
            let silent = before.matched.as_ref().is_some_and(|last| !seen.iter().any(|tab| tab.report.tab_id == last.tab_id && tab.report.position_at_ms > since));
            if same_player && silent && Names::new(&np.title, &np.artist) != *names && now_ms.saturating_sub(since) < AHEAD_MS {
                return before.clone();
            }
        }
        *self = Self::default();
        now
    }
}

/// The clock's owner with what the browser says of its track: the same owner, the same player to act on.
pub struct EnrichedSource {
    inner: Arc<dyn NowPlayingSource>,
    cell: BrowserCell,
    ahead: Mutex<Ahead>,
}

impl EnrichedSource {
    pub fn new(inner: Arc<dyn NowPlayingSource>, cell: BrowserCell) -> Self {
        Self { inner, cell, ahead: Mutex::default() }
    }
}

impl NowPlayingSource for EnrichedSource {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn current(&self) -> Option<NowPlaying> {
        let now_ms = now_ms();
        let mut ahead = self.ahead.lock().unwrap_or_else(|e| e.into_inner());
        let Enriched { now_playing, matched } = ahead.settle(self.inner.current(), &self.cell.fresh(now_ms), now_ms);
        self.cell.set_matched(matched);
        now_playing
    }

    fn answered(&self) -> bool {
        self.inner.answered()
    }

    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        self.inner.act(action, now_ms)
    }
}
