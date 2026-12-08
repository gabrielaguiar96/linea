//! The embed gate (plan 5, Task 1): does the official YouTube player play in the production frame
//! (`http://localhost:<port>/yt-frame.html`, from `player::frame`) inside this platform's webview?
//!
//! A window configured like the app's `main` (transparent, no frame, always on top, 960 x 600) shows a
//! page from the app's own scheme, with the new global CSP (`frame-src http://localhost:*`), that only
//! frames the server's page with the production `sandbox` and `allow`. No IPC. Inside the frame,
//! `gate.js` plays the clips of `scripts/fixtures/embed-gate-videos.json` with no click and posts its
//! records to the server, which appends them to `LINEA_GATE_OUT` (one JSON line each).
//!
//! The app leaves its own records too: `app` at start (pid, executable, identifier: what the system's
//! media session may name it by), and `no-boot` or `deadline` when it gives up. In Gate mode the
//! server logs every request but the records to stderr (method, path, Referer, Origin,
//! Sec-Fetch-Dest), so a frame that never booted shows how far it got.
//!
//! Exit code: 0 after the gate's `done` record with every video measured; 5 when the gate gave up
//! (a `fatal` record: no player, or a script error); 6 when `done` counts fewer videos than the list;
//! 3 when the frame never booted (no `boot` record within a minute: the frame was blocked or never
//! loaded); 4 at the deadline; 2 on a setup error or when run outside CI without being asked.
//!
//! It opens a window and plays sound, so it runs only in CI (`CI=true`) or when asked with
//! `LINEA_ALLOW_WINDOWS=1` (AGENTS.md, rule 4: nothing does that on a developer's desktop).
//!
//!   cargo build -p linea --example embed_gate --features embed-gate,tauri/custom-protocol
//!   LINEA_ALLOW_WINDOWS=1 LINEA_GATE_OUT=gate.jsonl target/debug/examples/embed_gate
//!
//! Always with `tauri/custom-protocol`: the page comes embedded with the production CSP, as in the
//! real `main`, and without it this context and the library's would both emit the macOS Info.plist
//! symbol.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use linea_lib::frame::{self, FrameApi, FrameServer};
use tauri::WebviewWindowBuilder;

const BOOT_TIMEOUT: Duration = Duration::from_secs(60);
/// 32 videos of 15 s, up to 45 s each when an ad or a slow start holds the content back.
const DEADLINE: Duration = Duration::from_secs(35 * 60);

fn main() {
    if std::env::var("CI").as_deref() != Ok("true") && std::env::var("LINEA_ALLOW_WINDOWS").as_deref() != Ok("1") {
        eprintln!("embed_gate: it opens a window and plays YouTube; it runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1");
        std::process::exit(2);
    }
    let Some(out) = std::env::var_os("LINEA_GATE_OUT").map(PathBuf::from) else {
        eprintln!("embed_gate: set LINEA_GATE_OUT to the file that receives the records");
        std::process::exit(2);
    };
    let server = FrameServer::start(FrameApi::Gate).unwrap_or_else(|error| {
        eprintln!("embed_gate: frame server: {error}");
        std::process::exit(2);
    });
    eprintln!("embed_gate: frame at {}", server.url());
    // The page's only moving part, from outside it: the main frame gets the frame's URL at load. The
    // guard is for WebView2, which runs initialization scripts in child frames too.
    let frame_url = serde_json::to_string(&server.url()).expect("a URL is a JSON string");
    let script = format!(
        r#"if (window.self === window.top) document.addEventListener("DOMContentLoaded", () => {{ document.getElementById("frame").src = {frame_url}; }});"#
    );
    let app = tauri::Builder::default()
        .setup(move |app| {
            let config = app.config().app.windows.iter().find(|w| w.label == "gate").cloned().ok_or("the config has no `gate` window")?;
            let exe = std::env::current_exe().map(|path| path.display().to_string()).unwrap_or_default();
            let identifier = &app.config().identifier;
            append(&out, &serde_json::json!({ "kind": "app", "pid": std::process::id(), "exe": exe, "identifier": identifier }));
            WebviewWindowBuilder::from_config(app.handle(), &config)?.initialization_script(script).build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || handle.exit(watch(&out)));
            Ok(())
        })
        .build(tauri::generate_context!("examples/embed_gate/tauri.conf.json"))
        .expect("error while building the embed gate");
    let code = app.run_return(|_, _| {});
    drop(server);
    std::process::exit(code);
}

/// Waits on the records file: at the `done` record, 0, or 5 after a `fatal` one, or 6 when it counts
/// fewer videos than the list; 3 with no `boot` record by `BOOT_TIMEOUT`; 4 at `DEADLINE`. A timeout
/// leaves its own record, so the file tells why the gate ended.
fn watch(out: &Path) -> i32 {
    let started = Instant::now();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let records = records(out);
        let kinds: Vec<&str> = records.iter().filter_map(|r| r.get("kind").and_then(|k| k.as_str())).collect();
        if let Some(done) = records.iter().find(|r| r.get("kind").and_then(|k| k.as_str()) == Some("done")) {
            let measured = done.get("videos").and_then(|v| v.as_u64()).unwrap_or(0);
            return if kinds.contains(&"fatal") {
                5
            } else if measured != frame::gate_video_count() as u64 {
                6
            } else {
                0
            };
        }
        let waited = started.elapsed();
        if !kinds.contains(&"boot") && waited >= BOOT_TIMEOUT {
            append(out, &serde_json::json!({ "kind": "no-boot", "afterMs": waited.as_millis() as u64 }));
            return 3;
        }
        if waited >= DEADLINE {
            append(out, &serde_json::json!({ "kind": "deadline", "afterMs": waited.as_millis() as u64 }));
            return 4;
        }
    }
}

fn records(out: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(out).unwrap_or_default().lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn append(out: &Path, record: &serde_json::Value) {
    let file = std::fs::OpenOptions::new().create(true).append(true).open(out);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{record}");
    }
}
