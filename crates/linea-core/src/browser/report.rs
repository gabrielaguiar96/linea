//! What the browser's extension says of the YouTube tab it is in, twice a second while there is a video.
//!
//! The stores and the app update each at its own pace, so either may be the older one. What this app does not know is ignored,
//! and what an older extension does not say has a default. Without a field of the clock, or of who speaks, there is no report;
//! without anything else there is one that says less. `REPORT_VERSION` goes up only when a field changes its meaning.
use serde::{Deserialize, Deserializer, Serialize};

use crate::youtube::is_video_id;

/// The only version of the report there is.
pub const REPORT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    Youtube,
    YoutubeMusic,
}

/// One report, as the extension sends it. Everything it reads from the page is here: no address, no cover, no account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserReport {
    pub v: u32,
    pub tab_id: u32,
    pub provider: Provider,
    pub video_id: String,
    /// `navigator.mediaSession.metadata`, raw: what the browser tells the system.
    pub session_title: Option<String>,
    pub session_artist: Option<String>,
    /// The video's own names, as the page's player has them (`videoDetails` of this very `video_id`): in an ad the session
    /// has the ad's.
    #[serde(default)]
    pub video_title: Option<String>,
    #[serde(default)]
    pub video_artist: Option<String>,
    /// The video's own length, an ad's never.
    #[serde(default)]
    pub duration_ms: Option<u64>,
    /// The `<video>`'s, at `position_at_ms` of the machine's wall clock. During an ad, the ad's.
    pub position_ms: u64,
    pub position_at_ms: u64,
    #[serde(default)]
    pub rate_permille: Option<u32>,
    pub playing: bool,
    #[serde(default)]
    pub ad: bool,
    #[serde(default)]
    pub page_visible: bool,
    #[serde(default)]
    pub window_focused: bool,
    /// The person's choice in the extension: YouTube's own captions go while the lyrics are on the video.
    #[serde(default)]
    pub hide_captions_pref: bool,
    /// The page's last word: it goes, with its tab or to another page, and its video with it.
    #[serde(default)]
    pub left: bool,
    /// `None` too when it lacks what this app needs to know where the video is: the rest of the report goes on without it.
    #[serde(default, deserialize_with = "whole_or_none")]
    pub geometry: Option<Geometry>,
}

fn whole_or_none<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Geometry>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(from)?).ok())
}

/// The browser's window and the video in it, raw. The window's place and outer size are in the desktop's units; what is inside
/// the page, in CSS pixels, which its zoom makes bigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub screen_x: f64,
    pub screen_y: f64,
    pub outer_width: f64,
    pub outer_height: f64,
    /// The work area of the screen the window is on, in the browser's units: Windows has no other word for which screen it is.
    #[serde(default)]
    pub screen: Option<Area>,
    pub inner_width: f64,
    pub inner_height: f64,
    /// The screen's scale times the page's zoom.
    pub device_pixel_ratio: f64,
    /// The tab's zoom, which the page itself cannot tell from the screen's scale.
    #[serde(default = "no_zoom")]
    pub zoom: f64,
    /// Where the page starts in the browser's window, by the pointer's last move over it; `None` until it moves.
    #[serde(default)]
    pub page_at: Option<Point>,
    pub video: Area,
    /// YouTube's own controls are over the video now.
    pub controls_visible: bool,
    pub fullscreen: bool,
}

fn no_zoom() -> f64 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReportError {
    #[error("not a version this app knows")]
    Version,
    #[error("not a YouTube video id")]
    VideoId,
    #[error("a number that cannot be")]
    Numbers,
}

/// A title and an artist, as they are compared: with no space around.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub title: String,
    pub artist: String,
}

impl Names {
    pub fn new(title: &str, artist: &str) -> Self {
        Self { title: title.trim().into(), artist: artist.trim().into() }
    }

    fn of(title: &Option<String>, artist: &Option<String>) -> Option<Self> {
        Some(Self::new(title.as_ref()?, artist.as_ref()?))
    }
}

impl BrowserReport {
    pub fn session(&self) -> Option<Names> {
        Names::of(&self.session_title, &self.session_artist)
    }

    pub fn video(&self) -> Option<Names> {
        Names::of(&self.video_title, &self.video_artist)
    }
}

pub fn validate(report: &BrowserReport) -> Result<(), ReportError> {
    if report.v != REPORT_VERSION {
        return Err(ReportError::Version);
    }
    if !is_video_id(&report.video_id) {
        return Err(ReportError::VideoId);
    }
    let rate = report.rate_permille.is_none_or(|rate| rate > 0);
    if report.position_at_ms == 0 || !rate || !report.geometry.as_ref().is_none_or(Geometry::is_possible) {
        return Err(ReportError::Numbers);
    }
    Ok(())
}

impl Geometry {
    fn is_possible(&self) -> bool {
        let place = |x: f64, y: f64| x.is_finite() && y.is_finite();
        let size = |width: f64, height: f64| place(width, height) && width >= 0.0 && height >= 0.0;
        let area = |area: &Area| place(area.x, area.y) && size(area.width, area.height);
        let of_the_window = place(self.screen_x, self.screen_y) && size(self.outer_width, self.outer_height) && size(self.inner_width, self.inner_height);
        let scales = [self.device_pixel_ratio, self.zoom].iter().all(|n| n.is_finite() && *n > 0.0);
        of_the_window && scales && self.page_at.is_none_or(|at| place(at.x, at.y)) && self.screen.as_ref().is_none_or(area) && area(&self.video)
    }
}
