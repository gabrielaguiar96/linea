//! The control build's log: tracing events on stderr, which every test runner keeps as the app's
//! `app.log` (run-linux.sh, run-app.ts). The sync at info (each step's time, each chunk's, and why a
//! session ended), everything else at warn. Release builds have no subscriber; this is not the
//! app's logging (plan 8), only what the e2e reads.
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::Registry;

fn subscriber<W>(writer: W) -> impl tracing::Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let filter = Targets::new().with_target("linea_sync", LevelFilter::INFO).with_default(LevelFilter::WARN);
    Registry::default().with(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(writer)).with(filter)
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
    fn the_sync_logs_at_info_and_the_rest_only_at_warn() {
        let text = Arc::new(Mutex::new(Vec::new()));
        let writer = text.clone();
        let subscriber = super::subscriber(move || Buffer(writer.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "linea_sync::session", ms = 812, "sync audio downloaded");
            tracing::warn!(target: "linea_sync::session", step = "download", error = "ERROR: HTTP Error 403: Forbidden", "sync unavailable");
            tracing::info!(target: "linea_lib::player", "an info line from elsewhere");
            tracing::warn!(target: "linea_media::mpris", "a warning from elsewhere");
        });
        let text = String::from_utf8(text.lock().unwrap().clone()).unwrap();
        assert!(text.contains("sync audio downloaded ms=812"), "{text}");
        assert!(text.contains("sync unavailable step=\"download\" error=\"ERROR: HTTP Error 403: Forbidden\""), "{text}");
        assert!(text.contains("a warning from elsewhere"), "{text}");
        assert!(!text.contains("an info line from elsewhere"), "{text}");
        assert!(!text.contains('\u{1b}'), "no colour codes in a file: {text}");
    }
}
