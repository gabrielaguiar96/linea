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
