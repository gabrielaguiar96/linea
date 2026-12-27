//! What the platform source sees, for the real-player tests (tests/media).
//!
//!   probe watch <seconds>                          one JSON line every 100 ms: {"wallMs", "answered", "nowPlaying"}
//!                                                  (`answered`: the system has been read once, whatever it said);
//!                                                  ends early when stdin closes
//!   probe act <play|pause|next|previous|seek> [ms]   exit 0 when the player took the action
//!
//! On macOS, `LINEA_MEDIAREMOTE_DIR` is the folder `scripts/macos/build-mediaremote-adapter.sh` prints.
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use linea_core::playback::PlaybackAction;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn usage() -> ExitCode {
    eprintln!("usage: probe watch <seconds> | probe act <play|pause|next|previous|seek> [ms]");
    ExitCode::from(2)
}

fn action(name: &str, ms: Option<&str>) -> Option<PlaybackAction> {
    Some(match name {
        "play" => PlaybackAction::Play,
        "pause" => PlaybackAction::Pause,
        "next" => PlaybackAction::Next,
        "previous" => PlaybackAction::Previous,
        "seek" => PlaybackAction::Seek(ms?.parse().ok()?),
        _ => return None,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let adapter = std::env::var_os("LINEA_MEDIAREMOTE_DIR").map(|dir| linea_media::AdapterPaths::in_dir(dir.as_ref()));
    let Some(source) = linea_media::source_but(linea_media::own::OwnIdentity::nobody(), adapter, false) else {
        eprintln!("probe: no system source on this platform");
        return ExitCode::from(3);
    };
    match args.first().map(String::as_str) {
        Some("watch") => {
            let Some(seconds) = args.get(1).and_then(|s| s.parse::<u64>().ok()) else { return usage() };
            let end = Instant::now() + Duration::from_secs(seconds);
            let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = closed.clone();
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            while Instant::now() < end && !closed.load(std::sync::atomic::Ordering::SeqCst) {
                let line = serde_json::json!({ "wallMs": now_ms(), "answered": source.answered(), "nowPlaying": source.current() });
                println!("{line}");
                std::thread::sleep(Duration::from_millis(100));
            }
            ExitCode::SUCCESS
        }
        Some("act") => {
            let Some(action) = args.get(1).and_then(|name| action(name, args.get(2).map(String::as_str))) else { return usage() };
            // The reader needs a moment to see the player before there is anything to act on.
            let deadline = Instant::now() + Duration::from_secs(5);
            while source.current().is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            if source.act(action, now_ms()) {
                ExitCode::SUCCESS
            } else {
                eprintln!("probe: {action:?} not applied");
                ExitCode::FAILURE
            }
        }
        _ => usage(),
    }
}
