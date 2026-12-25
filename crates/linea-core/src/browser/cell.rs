//! What the browser's tabs said last, and how the extension stands: written by the bridge and by the window's placing, read
//! by the clock's source and by the hub.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;

use super::enrich::position_now;
use super::report::{BrowserReport, Names};

/// The extension reports every 500 ms: a tab silent for three of them says nothing any more.
pub const BROWSER_FRESH_MS: u64 = 1_500;
/// A tab is forgotten once it is silent this long, its place in a song included.
const FORGOTTEN_MS: u64 = 10 * 60 * 1_000;

/// A tab's last report, and what the ones before it tell of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub report: BrowserReport,
    /// Its title is still the previous video's: the page has gone to another one, and its session has not followed yet.
    pub stale_title: bool,
    /// Where the video itself is, or where it was when an ad took its place.
    pub content_ms: u64,
    /// What the video is called: by its session, once it was seen out of any ad; in an ad before that, by the page's player.
    pub video: Option<Names>,
    /// What its last two ads were called. The system follows the page's session late (up to 2 s, measured), so it may still
    /// show an ad that is over.
    pub ads: Vec<Names>,
}

struct Tab {
    seen: Seen,
    /// The last video and title that went together.
    pair: Option<(String, String)>,
}

/// Why the window is not on the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AttachBlocked {
    /// The person turned it off.
    Off,
    Platform,
    Fullscreen,
    /// An ad has the video: its own words and link are where the lyrics would be.
    Ad,
    Unfocused,
    /// The tab, or most of its video, is out of sight.
    Hidden,
    Small,
    /// The browser's window has something at the page's side (a panel, its tools), so where the page starts is not known.
    Place,
    NoLyrics,
    Player,
    WindowHidden,
    /// The person is at Linea's Home.
    Home,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BridgeStatus {
    #[default]
    Off,
    On,
    /// Something else has the bridge's port: another Linea, of someone who develops it.
    PortBusy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserState {
    pub bridge: BridgeStatus,
    /// How many tabs report now.
    pub tabs: usize,
    /// The one whose video is the track.
    pub matched_tab: Option<u32>,
    pub attached: bool,
    pub attach_blocked: Option<AttachBlocked>,
}

#[derive(Default)]
struct Inner {
    tabs: BTreeMap<u32, Tab>,
    matched: Option<BrowserReport>,
    bridge: BridgeStatus,
    attached: bool,
    attach_blocked: Option<AttachBlocked>,
    /// The lyrics on the video go with the song.
    timed: bool,
}

/// Cheap to clone: every clone is the same cell.
#[derive(Clone, Default)]
pub struct BrowserCell(Arc<Mutex<Inner>>);

impl BrowserCell {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes a validated report. One older than the tab's last is dropped: two requests may cross.
    pub fn accept(&self, report: BrowserReport) {
        let mut inner = self.inner();
        let at = report.position_at_ms;
        inner.tabs.retain(|_, tab| at.saturating_sub(tab.seen.report.position_at_ms) < FORGOTTEN_MS);
        if inner.tabs.get(&report.tab_id).is_some_and(|tab| tab.seen.report.position_at_ms > at) {
            return;
        }
        let before = inner.tabs.remove(&report.tab_id);
        let (pair, last) = before.map_or((None, None), |tab| (tab.pair, Some(tab.seen)));
        let stale_title = pair.as_ref().is_some_and(|(video_id, title)| *video_id != report.video_id && report.session_title.as_ref() == Some(title));
        let same_video = last.filter(|seen| seen.report.video_id == report.video_id);
        let (last_ms, video, mut ads) = same_video.map_or((0, None, vec![]), |seen| (left_at(&seen, at), seen.video, seen.ads));
        let content_ms = if report.ad { last_ms } else { report.position_ms };
        let session = report.session().filter(|_| !stale_title);
        let video = match &session {
            Some(names) if !report.ad && !ads.contains(names) => session.clone(),
            _ => video.or_else(|| report.video().filter(|_| report.ad)),
        };
        if let Some(ad) = session.filter(|names| report.ad && video.as_ref() != Some(names) && !ads.contains(names)) {
            ads.push(ad);
            ads.drain(..ads.len().saturating_sub(2));
        }
        // Only a title that goes with its video is one to compare the next with.
        let pair = match &report.session_title {
            Some(title) if !stale_title => Some((report.video_id.clone(), title.clone())),
            _ => pair,
        };
        inner.tabs.insert(report.tab_id, Tab { seen: Seen { report, stale_title, content_ms, video, ads }, pair });
    }

    /// The tabs that still report at `now_ms`.
    pub fn fresh(&self, now_ms: u64) -> Vec<Seen> {
        self.inner().tabs.values().map(|tab| &tab.seen).filter(|seen| is_fresh(&seen.report, now_ms)).cloned().collect()
    }

    /// What this tab said last, while it still reports at `now_ms`.
    pub fn tab(&self, tab_id: u32, now_ms: u64) -> Option<BrowserReport> {
        self.inner().tabs.get(&tab_id).map(|tab| &tab.seen.report).filter(|report| is_fresh(report, now_ms)).cloned()
    }

    /// What this tab said last, however long ago.
    pub(super) fn last(&self, tab_id: u32) -> Option<BrowserReport> {
        self.inner().tabs.get(&tab_id).map(|tab| tab.seen.report.clone())
    }

    pub(super) fn set_matched(&self, matched: Option<BrowserReport>) {
        self.inner().matched = matched;
    }

    /// The report that says more of the current track, as of the last time the track was read.
    pub fn matched(&self) -> Option<BrowserReport> {
        self.inner().matched.clone()
    }

    pub fn set_bridge(&self, bridge: BridgeStatus) {
        self.inner().bridge = bridge;
    }

    /// Whether the window is on the video now, or why not; `timed`: the lyrics in it go with the song.
    pub fn set_attach(&self, attached: bool, blocked: Option<AttachBlocked>, timed: bool) {
        let mut inner = self.inner();
        inner.timed = timed;
        inner.attached = attached;
        inner.attach_blocked = blocked;
    }

    /// The lyrics are on this tab's video.
    pub fn attached_to(&self, tab_id: u32) -> bool {
        let inner = self.inner();
        inner.attached && inner.matched.as_ref().is_some_and(|report| report.tab_id == tab_id)
    }

    /// And they say what is sung as it is sung: YouTube's own captions would say it twice.
    pub fn timed_on(&self, tab_id: u32) -> bool {
        self.attached_to(tab_id) && self.inner().timed
    }

    pub fn state(&self, now_ms: u64) -> BrowserState {
        let inner = self.inner();
        BrowserState {
            bridge: inner.bridge,
            tabs: inner.tabs.values().filter(|tab| is_fresh(&tab.seen.report, now_ms)).count(),
            matched_tab: inner.matched.as_ref().map(|report| report.tab_id),
            attached: inner.attached,
            attach_blocked: inner.attach_blocked,
        }
    }
}

/// Where the video of `seen` was at `at_ms`, when the tab speaks again and it is of an ad. It played on since its last word, up
/// to 500 ms before: left there, the lyrics would go back as the ad comes.
fn left_at(seen: &Seen, at_ms: u64) -> u64 {
    if seen.report.ad {
        return seen.content_ms;
    }
    position_now(&seen.report, at_ms.min(seen.report.position_at_ms + BROWSER_FRESH_MS))
}

fn is_fresh(report: &BrowserReport, now_ms: u64) -> bool {
    now_ms.saturating_sub(report.position_at_ms) <= BROWSER_FRESH_MS
}
