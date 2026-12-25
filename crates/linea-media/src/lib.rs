//! What the operating system says is playing, and control of that player (spec 4.2):
//! MPRIS on Linux, GSMTC on Windows, MediaRemote (through mediaremote-adapter) on the Mac.
//! Parsers are pure and build everywhere; each platform reader runs on its own thread and
//! keeps the latest track in a [`Latest`], so `current()` never talks to the player.

mod choose;
mod latest;
mod gsmtc;
mod mediaremote;
mod mpris;
pub mod own;
mod presence;
#[cfg(target_os = "linux")]
mod tray;
#[cfg(test)]
mod tests;

pub use choose::choose;
pub use latest::{spawn_poller, Latest, PollerHandle, EMPTY_GRACE_MS};
pub use mediaremote::AdapterPaths;
pub use presence::QUIET_LIMIT_MS;
#[cfg(target_os = "linux")]
pub use tray::tray_shown;

use linea_core::playback::NowPlayingSource;
use own::OwnIdentity;
use std::sync::Arc;

/// The reader for this platform, started, which leaves out Linea's own session; `None` where there is none or it cannot
/// start. `adapter` is where the Mac's mediaremote-adapter is (without it, no source there); elsewhere it is not read.
pub fn system_source(adapter: Option<AdapterPaths>) -> Option<Arc<dyn NowPlayingSource>> {
    source_but(OwnIdentity::current(), adapter)
}

/// The same, leaving out only the sessions of `own`.
pub fn source_but(own: OwnIdentity, adapter: Option<AdapterPaths>) -> Option<Arc<dyn NowPlayingSource>> {
    #[cfg(not(target_os = "macos"))]
    let _ = adapter;
    #[cfg(target_os = "linux")]
    return Some(mpris::MprisSource::start(own));
    #[cfg(windows)]
    return Some(gsmtc::GsmtcSource::start(own));
    #[cfg(target_os = "macos")]
    return mediaremote::MediaRemoteSource::start(adapter?, own).map(|source| source as Arc<dyn NowPlayingSource>);
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = own;
        None
    }
}
