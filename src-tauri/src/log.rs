//! The app's log: tracing events on stderr, in every build, and the few of them a person can send in a short file of its own
//! (`crate::log_file`). Nothing is sent anywhere. What stderr says is the kind of build's:
//! - control, which every test runner keeps as the app's `app.log` (run-linux.sh, run-app.ts). At info, the track's
//!   pipeline from its detection: the hub (`linea_core::playback`: the track, its lyrics, its cover, the session's start),
//!   the sync (`linea_sync`: each step's time, each chunk's, why a session ended, and the sync's search,
//!   `linea_sync::fetch::searched`), the system player's reports (`linea_media`: a track gone blank and held for its
//!   grace, a player leaving the bus, normal events at info) and the YouTube Music page's steps (`linea_lib::ytmusic`: how
//!   long until it is open, ready and playing); everything else at warn, so a warning is a real problem. Each pipeline
//!   line carries `at_ms`, the ms since the track was detected.
//! - release: never what the person listens to, since on a Linux desktop an app's stderr stays in the journal. The app
//!   and the system player's reports at info; the hub, which says the title at info, at warn; the sync
//!   and the captions, whose warnings repeat yt-dlp's and the speech server's own words, at error.
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::{Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Registry;

fn filter(control: bool) -> Targets {
    let targets = Targets::new().with_default(LevelFilter::WARN).with_target("linea_media", LevelFilter::INFO);
    if control {
        targets.with_target("linea_sync", LevelFilter::INFO).with_target("linea_core::playback", LevelFilter::INFO).with_target("linea_lib::ytmusic", LevelFilter::INFO)
    } else {
        targets.with_target("linea_lib", LevelFilter::INFO).with_target("linea_sync", LevelFilter::ERROR).with_target("linea_lib::captions", LevelFilter::ERROR)
    }
}

fn layer<S, W>(control: bool, writer: W) -> impl Layer<S>
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing_subscriber::fmt::layer().with_ansi(false).with_writer(writer).with_filter(filter(control))
}

/// Once, at start. A subscriber already set (none is, in the app) is left alone.
pub fn init() {
    let _ = tracing::subscriber::set_global_default(Registry::default().with(layer(cfg!(feature = "control"), std::io::stderr)).with(crate::log_file::layer()));
    tracing::info!(os = std::env::consts::OS, "Linea {} starts", env!("CARGO_PKG_VERSION"));
    let told = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // Where, and not what it says: that may have a line of the lyrics.
        if let Some(at) = panic.location() {
            tracing::error!("a thread panicked at {}:{}", at.file(), at.line());
        }
        told(panic);
    }));
}

/// Why the app could not start. Tauri's own panic message follows it.
pub fn startup_failed(error: &std::io::Error) {
    tracing::error!("Linea cannot start: {error}");
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{Registry, SubscriberExt};

    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What the log of a kind of build says of `events`.
    fn said(control: bool, events: impl FnOnce()) -> String {
        let text = Arc::new(Mutex::new(Vec::new()));
        let writer = text.clone();
        tracing::subscriber::with_default(Registry::default().with(super::layer(control, move || Buffer(writer.clone()))), events);
        let text = String::from_utf8(text.lock().unwrap().clone()).unwrap();
        assert!(!text.contains('\u{1b}'), "no colour codes in a file: {text}");
        text
    }

    #[test]
    fn the_pipeline_logs_at_info_and_the_rest_only_at_warn() {
        let text = said(true, || {
            tracing::info!(target: "linea_sync::session", ms = 812, "sync audio downloaded");
            tracing::warn!(target: "linea_sync::session", step = "download", error = "ERROR: HTTP Error 403: Forbidden", "sync unavailable");
            tracing::info!(target: "linea_core::playback::hub", at_ms = 0, "track detected");
            tracing::info!(target: "linea_sync::fetch::searched", how = "youtube-videos", "sync search");
            tracing::info!(target: "linea_lib::player", "an info line from elsewhere");
            tracing::info!(target: "linea_core::lyrics::resolve", "an info line from the resolver");
            tracing::info!(target: "linea_lib::ytmusic", ms = 640, "the song plays");
            tracing::info!(target: "linea_media::latest", "media track blank: held for the grace");
            tracing::warn!(target: "linea_lib::player", "a warning from elsewhere");
        });
        assert!(text.contains("sync audio downloaded ms=812"), "{text}");
        assert!(text.contains("sync unavailable step=\"download\" error=\"ERROR: HTTP Error 403: Forbidden\""), "{text}");
        assert!(text.contains("a warning from elsewhere"), "{text}");
        assert!(text.contains(" INFO linea_media::latest: media track blank: held for the grace"), "{text}");
        assert!(text.contains("track detected at_ms=0"), "{text}");
        assert!(text.contains("the song plays ms=640"), "{text}");
        assert!(text.contains("sync search how=\"youtube-videos\""), "{text}");
        assert!(!text.contains("an info line from elsewhere"), "{text}");
        assert!(!text.contains("an info line from the resolver"), "{text}");
    }

    #[test]
    fn a_release_never_logs_what_plays() {
        let text = said(false, || {
            tracing::info!(target: "linea_core::playback::hub", title = "a song", "track detected");
            tracing::info!(target: "linea_sync::session", video_id = "a video", "sync audio download started");
            tracing::warn!(target: "linea_sync::session", error = "ERROR: [youtube] a video: Video unavailable", "sync unavailable");
            tracing::warn!(target: "linea_lib::captions", error = "yt-dlp: ERROR: [youtube] a video: Video unavailable", "no captions");
            tracing::info!(target: "linea_media::mediaremote", "mediaremote adapter: here");
            tracing::info!(target: "linea_lib::opening", "first screen decided");
            tracing::warn!(target: "linea_core::playback::hub", "artwork lookup failed; trying again");
            tracing::error!(target: "linea_sync::session", "cannot align the lyrics");
        });
        assert!(!text.contains("a song") && !text.contains("a video"), "{text}");
        for line in ["mediaremote adapter: here", "first screen decided", "artwork lookup failed", "cannot align the lyrics"] {
            assert!(text.contains(line), "{line}: {text}");
        }
    }

    #[test]
    fn a_startup_failure_reaches_stderr() {
        for control in [true, false] {
            let text = said(control, || super::startup_failed(&std::io::Error::other("the control server could not listen on 127.0.0.1: denied")));
            assert!(text.contains("ERROR linea_lib::log: Linea cannot start: the control server could not listen on 127.0.0.1: denied\n"), "{text}");
        }
    }
}
