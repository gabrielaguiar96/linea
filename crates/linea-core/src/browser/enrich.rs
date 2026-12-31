//! The one rule by which a browser's report says more of the track the system already shows: its video's id and its exact
//! position. A report never brings a track of its own, and never says anything of Linea's own player (plan 7, Global
//! Constraints).
use std::sync::{Arc, Mutex};

use super::cell::{BrowserCell, Seen};
use super::report::{BrowserReport, Names};
use crate::playback::{advanced_ms, now_ms, Loudness, NowPlaying, NowPlayingSource, PlaybackAction};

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
/// A page that goes may come back, as one that is loaded again: until then its track is only held, as at any blank.
pub(super) const LEFT_MS: u64 = 1_000;
/// The system's own clock, read again and again, strays less than this: more is a seek.
const JUMP_MS: u64 = 1_000;

/// The system may tell of a change before the tab does. An ad, or the next video, would then be a track of nobody's, and the
/// lyrics would go and come back; a seek would be undone by the tab's last word, and done again. So until the tab's next
/// word, a track with other names stays as it was, and one with the same names goes by the system's clock. But one that stops
/// and is elsewhere at once is an ad that comes, told with the video's names still: the song waits where it was.
#[derive(Default)]
pub(super) struct Ahead {
    /// The last track a tab said more of, and the system's own names for it.
    agreed: Option<(Names, Enriched)>,
    /// The system's last word.
    last: Option<NowPlaying>,
    /// When it last changed.
    since: Option<u64>,
    /// Since when the tab says it plays, or that it stopped, and the system does not yet.
    tab_first: Option<u64>,
    /// The tab that had the track last, and by what names of the system's: it may be gone by now.
    had: Option<(Names, u32)>,
}

impl Ahead {
    pub(super) fn settle(&mut self, source: Option<NowPlaying>, seen: &[Seen], now_ms: u64) -> Enriched {
        let followed = self.agreed.as_ref().and_then(|(_, agreed)| agreed.matched.as_ref()).map(|report| report.tab_id);
        let (now, last) = (enrich(source.clone(), seen, followed, now_ms), std::mem::replace(&mut self.last, source.clone()));
        let (Some(np), Some(last)) = (source, last.filter(|last| source_of(&self.last) == Some(&last.source))) else {
            return self.agree(now);
        };
        let tab_first = self.tab_first.take();
        if let Some(kept) = self.goes_by_the_tab(&now, &np, seen, tab_first.unwrap_or(now_ms), now_ms) {
            self.tab_first = tab_first.or(Some(now_ms));
            return kept;
        }
        if changed(&last, &np, now_ms) {
            // What the tab said already is no news.
            self.since = (tab_first.is_none() || now.matched.is_none()).then_some(now_ms);
        }
        let waits = self.since.filter(|since| now_ms.saturating_sub(*since) < AHEAD_MS);
        let (Some(since), Some((names, before))) = (waits, &self.agreed) else { return self.agree(now) };
        // A page's last word may come after the system's, and be of a moment earlier: no other comes, and it is the tab's word.
        let last_word = seen.iter().map(|seen| &seen.report).find(|report| report.left && before.matched.as_ref().is_some_and(|tab| tab.tab_id == report.tab_id));
        let before = Enriched { matched: last_word.cloned().or_else(|| before.matched.clone()), ..before.clone() };
        let Some(tab) = before.matched.as_ref().filter(|tab| !seen.iter().any(|seen| seen.report.tab_id == tab.tab_id && seen.report.position_at_ms > since)) else {
            return self.agree(now);
        };
        if Names::new(&np.title, &np.artist) != *names {
            // The tab may have said it already: then nothing is ahead of it.
            return if now.matched.is_some() { self.agree(now) } else { before };
        }
        if tab.ad {
            return self.agree(now);
        }
        let on_its_clock = before.now_playing.map(|track| {
            let was_at = track.position_now(since);
            let is_the_ads = track.playing && !np.playing && np.position_ms.abs_diff(was_at) > JUMP_MS;
            let (position_ms, position_at_ms) = if is_the_ads { (was_at, since) } else { (np.position_ms, np.position_at_ms) };
            NowPlaying { playing: np.playing, position_ms, position_at_ms, ..track }
        });
        Enriched { now_playing: on_its_clock, matched: before.matched }
    }

    /// The tab too may be first: a press on its page is known here before the system is read again. The two then disagree on
    /// whether it plays, and the track would be nobody's until they do. For as long as the system may take, it is still the
    /// tab's, by the tab's own word.
    fn goes_by_the_tab(&self, now: &Enriched, np: &NowPlaying, seen: &[Seen], since: u64, now_ms: u64) -> Option<Enriched> {
        let (names, before) = self.agreed.as_ref().filter(|_| now.matched.is_none() && now_ms.saturating_sub(since) < AHEAD_MS)?;
        let tab = before.matched.as_ref()?;
        let same_system = Names::new(&np.title, &np.artist) == *names && np.playing == tab.playing;
        let turned = seen.iter().find(|seen| seen.report.tab_id == tab.tab_id && seen.report.playing != tab.playing)?;
        let same_video = turned.report.video_id == tab.video_id && !tab.ad && !turned.report.ad;
        (same_system && same_video).then(|| Enriched { now_playing: Some(told(np.clone(), turned)), matched: Some(turned.report.clone()) })
    }

    /// The track's tab went, and nobody speaks of the track any more: whatever the system still has of it is of a page that is
    /// not there.
    fn is_over(&mut self, np: Option<&NowPlaying>, cell: &BrowserCell, now_ms: u64) -> bool {
        self.had.take_if(|(names, _)| np.is_none_or(|np| Names::new(&np.title, &np.artist) != *names));
        let Some((names, tab_id)) = &self.had else { return false };
        let gone = cell.last(*tab_id).is_some_and(|report| report.left && now_ms.saturating_sub(report.position_at_ms) >= LEFT_MS);
        gone && !cell.fresh(now_ms).iter().any(|seen| !seen.report.left && seen.video.as_ref() == Some(names))
    }

    /// Nobody is ahead: `now` is what there is.
    fn agree(&mut self, now: Enriched) -> Enriched {
        self.since = None;
        let names = self.last.as_ref().map(|np| Names::new(&np.title, &np.artist));
        if let (Some(names), Some(report)) = (&names, &now.matched) {
            self.had = Some((names.clone(), report.tab_id));
        }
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
        self.with_volume().0
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        let now_ms = now_ms();
        let mut ahead = self.ahead.lock().unwrap_or_else(|e| e.into_inner());
        let (mut np, mut volume) = self.inner.with_volume();
        if ahead.is_over(np.as_ref(), &self.cell, now_ms) && self.inner.release() {
            (np, volume) = self.inner.with_volume();
        }
        let Enriched { now_playing, matched } = ahead.settle(np, &self.cell.fresh(now_ms), now_ms);
        self.cell.set_matched(matched);
        (now_playing, volume)
    }

    fn answered(&self) -> bool {
        self.inner.answered()
    }

    fn release(&self) -> bool {
        self.inner.release()
    }

    fn ask_volume(&self) -> Option<u8> {
        self.inner.ask_volume()
    }

    fn set_volume(&self, percent: u8) -> bool {
        self.inner.set_volume(percent)
    }

    fn act(&self, action: PlaybackAction, now_ms: u64) -> bool {
        self.inner.act(action, now_ms)
    }
}
