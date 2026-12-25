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

/// `source`'s track with what the tab that plays it says, at `now_ms`. Of several that match, the nearest to the system's clock,
/// where the one it was already (`followed`) has the doubt (`JUMP_MS`): two tabs with the same video both speak twice a second,
/// and by the last word the song would go from one's place to the other's and back. Of two as near, the lower tab.
pub fn enrich(source: Option<NowPlaying>, seen: &[Seen], followed: Option<u32>, now_ms: u64) -> Enriched {
    let Some(np) = source else { return Enriched { now_playing: None, matched: None } };
    if np.is_lineas() {
        return Enriched { now_playing: Some(np), matched: None };
    }
    let matching = seen.iter().filter(|seen| matches(&np, seen, now_ms));
    let far = |report: &BrowserReport| if report.ad { 0 } else { apart_ms(&np, report, now_ms) };
    let nearest = matching.min_by_key(|Seen { report, .. }| {
        let is_followed = followed == Some(report.tab_id);
        (far(report).saturating_sub(if is_followed { JUMP_MS } else { 0 }), !is_followed, report.tab_id)
    });
    let Some(best) = nearest else {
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
    let together = || report.playing == np.playing && apart_ms(np, report, now_ms) <= BROWSER_MAX_SKEW_MS;
    names == *video && (report.ad || together())
}

fn apart_ms(np: &NowPlaying, report: &BrowserReport, now_ms: u64) -> u64 {
    position_now(report, now_ms).abs_diff(np.position_now(now_ms))
}

pub(super) fn position_now(report: &BrowserReport, now_ms: u64) -> u64 {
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

/// How long what the system says first waits for the word of the tab that has the track: it speaks within 100 ms of a
/// change, and twice a second anyway.
pub(super) const AHEAD_MS: u64 = 700;
/// The system's own clock, read again and again, strays less than this: more is a seek.
const JUMP_MS: u64 = 1_000;

/// The system may tell of a change before the tab does. An ad, or the next video, would then be a track of nobody's, and the
/// lyrics would go and come back; a seek would be undone by the tab's last word, and done again. So until the tab's next
/// word, a track with other names stays as it was, and one with the same names goes by the system's clock.
#[derive(Default)]
pub(super) struct Ahead {
    /// The last track a tab said more of, and the system's own names for it.
    agreed: Option<(Names, Enriched)>,
    /// The system's last word.
    last: Option<NowPlaying>,
    /// When it last changed.
    since: Option<u64>,
}

impl Ahead {
    pub(super) fn settle(&mut self, source: Option<NowPlaying>, seen: &[Seen], now_ms: u64) -> Enriched {
        let followed = self.agreed.as_ref().and_then(|(_, agreed)| agreed.matched.as_ref()).map(|report| report.tab_id);
        let (now, last) = (enrich(source.clone(), seen, followed, now_ms), std::mem::replace(&mut self.last, source.clone()));
        let (Some(np), Some(last)) = (source, last.filter(|last| source_of(&self.last) == Some(&last.source))) else {
            return self.agree(now);
        };
        if changed(&last, &np, now_ms) {
            self.since = Some(now_ms);
        }
        let waits = self.since.filter(|since| now_ms.saturating_sub(*since) < AHEAD_MS);
        let (Some(since), Some((names, before))) = (waits, &self.agreed) else { return self.agree(now) };
        let Some(tab) = before.matched.as_ref().filter(|tab| !seen.iter().any(|seen| seen.report.tab_id == tab.tab_id && seen.report.position_at_ms > since)) else {
            return self.agree(now);
        };
        if Names::new(&np.title, &np.artist) != *names {
            // The tab may have said it already: then nothing is ahead of it.
            return if now.matched.is_some() { self.agree(now) } else { before.clone() };
        }
        if tab.ad {
            return self.agree(now);
        }
        let on_its_clock = before.now_playing.clone().map(|track| NowPlaying { playing: np.playing, position_ms: np.position_ms, position_at_ms: np.position_at_ms, ..track });
        Enriched { now_playing: on_its_clock, matched: before.matched.clone() }
    }

    /// Nobody is ahead: `now` is what there is.
    fn agree(&mut self, now: Enriched) -> Enriched {
        self.since = None;
        let names = self.last.as_ref().map(|np| Names::new(&np.title, &np.artist));
        self.agreed = names.filter(|_| now.matched.is_some()).map(|names| (names, now.clone()));
        now
    }
}

fn source_of(np: &Option<NowPlaying>) -> Option<&String> {
    np.as_ref().map(|np| &np.source)
}

/// Whether the same player now says something its last word did not lead to.
fn changed(last: &NowPlaying, np: &NowPlaying, now_ms: u64) -> bool {
    let names = |np: &NowPlaying| Names::new(&np.title, &np.artist);
    names(last) != names(np) || last.playing != np.playing || last.position_now(now_ms).abs_diff(np.position_now(now_ms)) > JUMP_MS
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
