//! The Premium probe (docs/plans/2026-12-17-youtube-premium-login.md, Task 1): in this platform's
//! webview, does YouTube's frame inside the player's chain (the app's page → `http://localhost:<port>/
//! yt-frame.html` → `www.youtube.com/embed`) see a cookie of `.youtube.com` set in first party, and
//! can it set one of its own? That is what the embed needs to see a signed-in account (Premium).
//!
//! The chain is the embed gate's (`embed_gate.rs`: its window, its page, the frame server in Gate
//! mode, whose `gate.js` makes YouTube's frame). Before the frame is set, the fake cookie
//! `LINEA_PROBE` is planted in `.youtube.com` (`Secure`, `SameSite=None`), as a site the person visited
//! would have it. `premium_probe/probe.js` runs in every frame: in YouTube's, it reads the cookie names
//! (never a value) and writes `LINEA_SET`; the player's frame relays that to the records.
//!
//! `LINEA_PROBE_TRACKING` picks the leg: `default` (the profile as WebView2 makes it), `basic` or
//! `none` (WebView2's `PreferredTrackingPreventionLevel`, set before the frame loads; Windows only:
//! elsewhere only `default` runs, and another leg exits with 2). Each run has a fresh data directory,
//! so the tracking prevention's engagement mitigations start from nothing. On macOS, where wry takes no
//! data directory, the window's store is a non-persistent one (`incognito`): the probe never writes
//! to the process's default store.
//!
//! Records, one JSON line each in `LINEA_GATE_OUT`, among the gate's own: `probe` (the leg, the data
//! directory), `tracking` (the level asked for and read back, or the error), `planted`, then the
//! script's `cookie` records (`early`, at the frame's start, and `late`, 8 s on).
//!
//! Exit: 0 at the first `late` record; 3 with none within 2 minutes; 2 on a setup error or when run
//! outside CI without being asked (it opens a window and plays YouTube, AGENTS.md rule 4).
//!
//!   cargo build -p linea --example premium_probe --features embed-gate,tauri/custom-protocol
//!   LINEA_ALLOW_WINDOWS=1 LINEA_GATE_OUT=probe.jsonl LINEA_PROBE_TRACKING=basic target/debug/examples/premium_probe
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use linea_lib::frame::{FrameApi, FrameServer};
use tauri::webview::PageLoadEvent;
use tauri::{WebviewWindow, WebviewWindowBuilder};

const PROBE_JS: &str = include_str!("premium_probe/probe.js");
const DEADLINE: Duration = Duration::from_secs(120);

/// The leg: WebView2's tracking prevention level, or the profile's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leg {
    Default,
    Basic,
    None,
}

impl Leg {
    fn parse(value: Option<&str>) -> Option<Leg> {
        match value.unwrap_or("default") {
            "default" => Some(Leg::Default),
            "basic" => Some(Leg::Basic),
            "none" => Some(Leg::None),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Leg::Default => "default",
            Leg::Basic => "basic",
            Leg::None => "none",
        }
    }
}

fn main() {
    if std::env::var("CI").as_deref() != Ok("true") && std::env::var("LINEA_ALLOW_WINDOWS").as_deref() != Ok("1") {
        eprintln!("premium_probe: it opens a window and plays YouTube; it runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1");
        std::process::exit(2);
    }
    let Some(out) = std::env::var_os("LINEA_GATE_OUT").map(PathBuf::from) else {
        eprintln!("premium_probe: set LINEA_GATE_OUT to the file that receives the records");
        std::process::exit(2);
    };
    let Some(leg) = Leg::parse(std::env::var("LINEA_PROBE_TRACKING").ok().as_deref()) else {
        eprintln!("premium_probe: LINEA_PROBE_TRACKING is default, basic or none");
        std::process::exit(2);
    };
    if !cfg!(windows) && leg != Leg::Default {
        eprintln!("premium_probe: a tracking prevention level is WebView2's only; here LINEA_PROBE_TRACKING is default");
        std::process::exit(2);
    }
    let server = FrameServer::start(FrameApi::Gate).unwrap_or_else(|error| {
        eprintln!("premium_probe: frame server: {error}");
        std::process::exit(2);
    });
    let frame_url = serde_json::to_string(&server.url()).expect("a URL is a JSON string");
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let data_dir = std::env::temp_dir().join(format!("linea-premium-probe-{}-{stamp}", std::process::id()));
    let app = tauri::Builder::default()
        .setup(move |app| {
            let config = app.config().app.windows.iter().find(|w| w.label == "gate").cloned().ok_or("the config has no `gate` window")?;
            append(&out, &serde_json::json!({ "kind": "probe", "leg": leg.name(), "dataDir": data_dir.display().to_string(), "pid": std::process::id() }));
            let (loaded_tx, loaded) = mpsc::channel();
            let builder = WebviewWindowBuilder::from_config(app.handle(), &config)?.data_directory(data_dir.clone());
            // macOS: wry has no data directory there; a non-persistent store keeps the probe's cookie out
            // of the process's default store.
            #[cfg(target_os = "macos")]
            let builder = builder.incognito(true);
            let window = builder
                .initialization_script_for_all_frames(PROBE_JS)
                .on_page_load(move |_, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        let _ = loaded_tx.send(());
                    }
                })
                .build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // The page first, then the cookie and the level, then the frame: YouTube's frame never
                // loads before the cookie is planted.
                if loaded.recv_timeout(Duration::from_secs(30)).is_err() {
                    append(&out, &serde_json::json!({ "kind": "no-page" }));
                    return handle.exit(3);
                }
                let (done_tx, done) = mpsc::channel();
                prepare(&window, out.clone(), leg, done_tx);
                if done.recv_timeout(Duration::from_secs(30)).is_err() {
                    append(&out, &serde_json::json!({ "kind": "not-prepared" }));
                    return handle.exit(2);
                }
                if let Err(error) = window.eval(format!("document.getElementById(\"frame\").src = {frame_url};")) {
                    append(&out, &serde_json::json!({ "kind": "no-frame", "error": error.to_string() }));
                    return handle.exit(2);
                }
                handle.exit(watch(&out));
            });
            Ok(())
        })
        .build(tauri::generate_context!("examples/embed_gate/tauri.conf.json"))
        .expect("error while building the Premium probe");
    let code = app.run_return(|_, _| {});
    drop(server);
    std::process::exit(code);
}

/// WebView2: the leg's tracking prevention level on the profile, read back, and the cookie planted by
/// the profile's cookie manager. `done` gets a message when both are in.
#[cfg(windows)]
fn prepare(window: &WebviewWindow, out: PathBuf, leg: Leg, done: mpsc::Sender<()>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Profile3, ICoreWebView2_13, ICoreWebView2_2, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
    };
    use windows_core::{w, Interface};
    let records = out.clone();
    let sent = window.with_webview(move |webview| {
        let out = records;
        // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
        let level = unsafe {
            (|| -> windows_core::Result<i32> {
                let core = webview.controller().CoreWebView2()?;
                let profile: ICoreWebView2Profile3 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
                match leg {
                    Leg::Default => {}
                    Leg::Basic => profile.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC)?,
                    Leg::None => profile.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE)?,
                }
                let mut read = COREWEBVIEW2_TRACKING_PREVENTION_LEVEL(-1);
                profile.PreferredTrackingPreventionLevel(&mut read)?;
                Ok(read.0)
            })()
        };
        match level {
            Ok(read) => append(&out, &serde_json::json!({ "kind": "tracking", "leg": leg.name(), "read": read })),
            Err(error) => append(&out, &serde_json::json!({ "kind": "tracking", "leg": leg.name(), "error": error.to_string() })),
        }
        // SAFETY: as above.
        let planted = unsafe {
            (|| -> windows_core::Result<()> {
                let manager = webview.controller().CoreWebView2()?.cast::<ICoreWebView2_2>()?.CookieManager()?;
                let cookie = manager.CreateCookie(w!("LINEA_PROBE"), w!("yt1"), w!(".youtube.com"), w!("/"))?;
                cookie.SetIsSecure(true)?;
                cookie.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE)?;
                manager.AddOrUpdateCookie(&cookie)
            })()
        };
        append(&out, &serde_json::json!({ "kind": "planted", "error": planted.err().map(|e| e.to_string()) }));
        let _ = done.send(());
    });
    if let Err(error) = sent {
        append(&out, &serde_json::json!({ "kind": "tracking", "error": error.to_string() }));
    }
}

/// Elsewhere: the cookie only, through Tauri (the leg is `default`: `main` refused the others).
#[cfg(not(windows))]
fn prepare(window: &WebviewWindow, out: PathBuf, leg: Leg, done: mpsc::Sender<()>) {
    use tauri::webview::cookie::{Cookie, SameSite};
    debug_assert_eq!(leg, Leg::Default);
    let cookie = Cookie::build(("LINEA_PROBE", "yt1")).domain(".youtube.com").path("/").secure(true).same_site(SameSite::None).build();
    let planted = window.set_cookie(cookie);
    append(&out, &serde_json::json!({ "kind": "planted", "error": planted.err().map(|e| e.to_string()) }));
    let _ = done.send(());
}

/// Waits for the first `late` record (0), or 3 at the deadline, which leaves its own record.
fn watch(out: &Path) -> i32 {
    let started = Instant::now();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let late = std::fs::read_to_string(out)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .any(|r| r.get("kind").and_then(|k| k.as_str()) == Some("cookie") && r.get("phase").and_then(|p| p.as_str()) == Some("late"));
        if late {
            return 0;
        }
        if started.elapsed() >= DEADLINE {
            append(out, &serde_json::json!({ "kind": "deadline", "afterMs": started.elapsed().as_millis() as u64 }));
            return 3;
        }
    }
}

fn append(out: &Path, record: &serde_json::Value) {
    let file = std::fs::OpenOptions::new().create(true).append(true).open(out);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{record}");
    }
}

