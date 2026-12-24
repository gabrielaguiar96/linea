//! The control build's log: tracing events on stderr, which every test runner keeps as the app's
//! `app.log` (run-linux.sh, run-app.ts). At info, the track's pipeline from its detection: the hub
//! (`linea_core::playback`: the track, its lyrics, its cover, the session's start), the sync
//! (`linea_sync`: each step's time, each chunk's, why a session ended, and the sync's search,
//! `linea_sync::fetch::searched`) and the system player's reports (`linea_media`: a track gone blank and
//! held for its grace, a player leaving the bus, normal events at info) and the YouTube Music page's steps
//! (`linea_lib::ytmusic`: how long until it is open, ready and playing); everything else at warn, so
//! a warning is a real problem. Each pipeline line carries `at_ms`, the ms
//! since the track was detected. Release builds have no subscriber; this is not the
//! app's logging (plan 8), only what the e2e reads.
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::Registry;

fn subscriber<W>(writer: W) -> impl tracing::Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let filter = Targets::new()
        .with_target("linea_sync", LevelFilter::INFO)
        .with_target("linea_core::playback", LevelFilter::INFO)
        .with_target("linea_media", LevelFilter::INFO)
        .with_target("linea_lib::ytmusic", LevelFilter::INFO)
        .with_default(LevelFilter::WARN);
    Registry::default().with(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(writer)).with(filter)
}

/// The line a control build writes on stderr when `RunEvent::Exit` runs: the e2e reads it to tell the
/// app's own exit path from an exit elsewhere (`a_sigterm_saves_the_position_and_exits_143`).
pub const EXIT_LINE: &str = "linea: RunEvent::Exit";

/// `RunEvent::Exit` ran: [`EXIT_LINE`], on stderr, whatever the log's filter.
pub fn exit_reached() {
    eprintln!("{EXIT_LINE}");
}

/// Once, at start. A subscriber already set (none is, in the app) is left alone.
pub fn init() {
    let _ = tracing::subscriber::set_global_default(subscriber(std::io::stderr));
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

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

    #[test]
    fn the_pipeline_logs_at_info_and_the_rest_only_at_warn() {
        let text = Arc::new(Mutex::new(Vec::new()));
        let writer = text.clone();
        let subscriber = super::subscriber(move || Buffer(writer.clone()));
        tracing::subscriber::with_default(subscriber, || {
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
        let text = String::from_utf8(text.lock().unwrap().clone()).unwrap();
        assert!(text.contains("sync audio downloaded ms=812"), "{text}");
        assert!(text.contains("sync unavailable step=\"download\" error=\"ERROR: HTTP Error 403: Forbidden\""), "{text}");
        assert!(text.contains("a warning from elsewhere"), "{text}");
        assert!(text.contains(" INFO linea_media::latest: media track blank: held for the grace"), "{text}");
        assert!(text.contains("track detected at_ms=0"), "{text}");
        assert!(text.contains("the song plays ms=640"), "{text}");
        assert!(text.contains("sync search how=\"youtube-videos\""), "{text}");
        assert!(!text.contains("an info line from elsewhere"), "{text}");
        assert!(!text.contains("an info line from the resolver"), "{text}");
        assert!(!text.contains('\u{1b}'), "no colour codes in a file: {text}");
    }
}
