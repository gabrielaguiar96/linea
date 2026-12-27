// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/linux_mpris.rs (parser), sem o retrato de UI
//! Linux: MPRIS over the session D-Bus. Any desktop player and Chrome publish
//! `org.mpris.MediaPlayer2.<name>`; `Position` is live there, so the read time is its clock.
//! The parser is pure and builds everywhere; the bus talk is Linux-only.

// The parser is only called by this platform's reader; elsewhere it is exercised by the tests.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

#[cfg(target_os = "linux")]
mod dbus_io;
#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use dbus_io::MprisSource;
#[cfg(target_os = "linux")]
pub(crate) use dbus_io::connect;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use linea_core::playback::NowPlaying;

/// `Properties.GetAll("org.mpris.MediaPlayer2.Player")`, flattened to what the clock and the
/// controls need.
#[derive(Debug, Default, Clone)]
pub(crate) struct MprisPlayerProps {
    pub playback_status: String,
    pub position_us: Option<i64>,
    pub track_id: Option<String>,
    pub title: Option<String>,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub length_us: Option<i64>,
    pub can_control: bool,
    pub can_seek: bool,
    /// 1.0 is full, and some go past it.
    pub volume: Option<f64>,
}

const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const SOURCE_PREFIX: &str = "mpris:";

/// `org.mpris.MediaPlayer2.spotify` → `spotify`.
pub(crate) fn player_label_for(bus_name: &str) -> String {
    bus_name.trim_start_matches(BUS_PREFIX).to_string()
}

/// `mpris:spotify` → `org.mpris.MediaPlayer2.spotify`; `None` for another platform's source.
pub(crate) fn bus_name_for_source(source: &str) -> Option<String> {
    source.strip_prefix(SOURCE_PREFIX).map(|label| format!("{BUS_PREFIX}{label}"))
}

/// The players whose `Volume` does nothing, by the start of their name on the bus: Chromium and what is made of it always say
/// 1.0 and drop what is written, and the rest was reported or was not seen to work. A tab has no volume of its own either.
const NO_VOLUME: [&str; 13] =
    ["spotify", "chromium", "chrome", "google-chrome", "brave", "msedge", "microsoft-edge", "vivaldi", "opera", "firefox", "plasma-browser-integration", "org.webkit.app-", "kdeconnect"];

/// How loud the player of `source` plays, 0 to 100: only of one that Linea may turn up or down.
pub(crate) fn volume_of(source: &str, props: &MprisPlayerProps) -> Option<u8> {
    let label = source.strip_prefix(SOURCE_PREFIX)?.to_ascii_lowercase();
    let takes = props.can_control && !NO_VOLUME.iter().any(|name| label.starts_with(name));
    props.volume.filter(|volume| takes && volume.is_finite()).map(|volume| (volume.clamp(0.0, 1.0) * 100.0).round() as u8)
}

/// How loud each player that takes a volume plays, by its source. One that does not answer keeps its last.
#[derive(Clone, Default)]
pub(crate) struct Volumes(Arc<Mutex<Levels>>);

#[derive(Default)]
struct Levels {
    of: HashMap<String, u8>,
    /// One more at each change the person asks for: a read that began before it says how it was, and is dropped.
    asked: u64,
}

impl Volumes {
    fn lock(&self) -> MutexGuard<'_, Levels> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn of(&self, source: &str) -> Option<u8> {
        self.lock().of.get(source).copied()
    }

    /// For a read that begins now ([`read`](Self::read)).
    pub(crate) fn asked(&self) -> u64 {
        self.lock().asked
    }

    /// What the player of `source` answered to a read that began at `asked`.
    pub(crate) fn read(&self, source: &str, props: &MprisPlayerProps, asked: u64) {
        let mut levels = self.lock();
        if levels.asked != asked {
            return;
        }
        match volume_of(source, props) {
            Some(volume) => drop(levels.of.insert(source.into(), volume)),
            None => drop(levels.of.remove(source)),
        }
    }

    /// The player of `source`, if it takes a volume, is told by `tells` to play this loud, 100 at most. Whether it was.
    pub(crate) fn turn(&self, source: &str, percent: u8, tells: impl FnOnce(u8) -> bool) -> bool {
        let percent = percent.min(100);
        if self.of(source).is_none() {
            return false;
        }
        let told = tells(percent);
        let mut levels = self.lock();
        // A read that began before now, even with the player already told, may have come before it did it.
        levels.asked += 1;
        if told {
            levels.of.insert(source.into(), percent);
        }
        told
    }
}

fn trimmed(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

/// One player's props, read at `read_at_ms`, as a track. `None` without title and artist.
pub(crate) fn now_playing_from_props(bus_name: &str, props: &MprisPlayerProps, read_at_ms: u64) -> Option<NowPlaying> {
    let title = trimmed(props.title.as_deref()).unwrap_or_default();
    let artist = props.artists.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).collect::<Vec<_>>().join(", ");
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    Some(NowPlaying {
        source: format!("{SOURCE_PREFIX}{}", player_label_for(bus_name)),
        title,
        artist,
        album: trimmed(props.album.as_deref()),
        duration_ms: props.length_us.and_then(|us| u64::try_from(us / 1_000).ok()).filter(|ms| *ms > 0),
        position_ms: props.position_us.and_then(|us| u64::try_from(us / 1_000).ok()).unwrap_or(0),
        position_at_ms: read_at_ms,
        playing: props.playback_status == "Playing",
        video_id: None,
        rate_permille: None,
    })
}
