//! The YouTube Music page spike (owner's question, 2026-12-23): can YouTube Music's own page be
//! Linea's player? In this platform's webview, placed inside Linea's window next to Linea's page:
//! 1. does a music video play, with sound asked for and no gesture;
//! 2. can the page show only the video, with nothing of YouTube's over it (an ad keeps its own UI);
//! 3. does it follow the window's size, and a change of song;
//! 4. does it go on with the window minimized, hidden, and the webview off the window;
//! 5. do the page's own calls give the home (recommendations) and a song's radio.
//!
//! A spike: nothing here is in the app. Records, one JSON line each, in `LINEA_PROBE_OUT`; a screenshot
//! is asked for with a `shot` record, which `scripts/ytm-probe/run.sh` takes.
//! `LINEA_PROBE_LOGIN=1` first shows the whole page and waits, up to 10 minutes, for the person to sign
//! in on Google's own page. The probe reads only whether someone is signed in.
//!
//!   cargo build -p linea --example ytm_probe --features ytm-probe,tauri/custom-protocol
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{LogicalPosition, LogicalSize, Webview, WebviewUrl, Window};

#[path = "ytm_probe/gate.rs"]
mod gate;
#[path = "ytm_probe/native.rs"]
mod native;

const PAGE_JS: &str = include_str!("ytm_probe/page.js");
const HOME: &str = "https://music.youtube.com/";
const TV: &str = "https://www.youtube.com/tv";

/// `LINEA_PROBE_SURFACE=tv`: YouTube's page for TVs, whose sign-in is a code confirmed in the person's
/// own browser, instead of YouTube Music's page.
fn tv() -> bool {
    std::env::var("LINEA_PROBE_SURFACE").as_deref() == Ok("tv")
}

struct Probe {
    out: PathBuf,
    window: Window,
    page: Webview,
    failed: bool,
}

impl Probe {
    fn record(&self, record: Value) {
        append(&self.out, &record);
    }

    /// `expression` in the page, as JSON; `Null` when it throws or answers nothing in 10 s.
    fn ask(&self, expression: &str) -> Value {
        let (tx, rx) = mpsc::channel();
        let js = format!("(() => {{ try {{ return JSON.stringify({expression}); }} catch (e) {{ return JSON.stringify({{ threw: String(e) }}); }} }})()");
        if self.page.eval_with_callback(js, move |answer| drop(tx.send(answer))).is_err() {
            return Value::Null;
        }
        let answer = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_default();
        // The webview serializes the string again.
        let text = serde_json::from_str::<String>(&answer).unwrap_or(answer);
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    fn snapshot(&self) -> Value {
        self.ask("window.__linea ? window.__linea.snapshot() : { path: location.host + location.pathname }")
    }

    fn check(&mut self, name: &str, ok: bool, detail: Value) {
        self.failed |= !ok;
        self.record(json!({ "kind": "check", "name": name, "ok": ok, "detail": detail }));
    }

    /// Waits until the content moves: two readings 2 s apart, playing, at least 1.2 s of it.
    fn plays(&self, limit: Duration) -> (bool, Value) {
        let started = Instant::now();
        let mut last = self.snapshot();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = self.snapshot();
            let moved = now["t"].as_f64().unwrap_or(0.0) - last["t"].as_f64().unwrap_or(0.0);
            if now["videoId"] == last["videoId"] && now["paused"] == json!(false) && now["ad"] == json!(false) && (1.2..4.0).contains(&moved) {
                return (true, now);
            }
            if started.elapsed() > limit {
                return (false, now);
            }
            last = now;
        }
    }

    /// The content over `seconds` with the window as it is now: real time it advanced.
    fn advances(&mut self, name: &str, seconds: u64) {
        std::thread::sleep(Duration::from_secs(2));
        let before = self.snapshot();
        std::thread::sleep(Duration::from_secs(seconds));
        let after = self.snapshot();
        let wall = (after["at"].as_f64().unwrap_or(0.0) - before["at"].as_f64().unwrap_or(0.0)) / 1000.0;
        let content = after["t"].as_f64().unwrap_or(0.0) - before["t"].as_f64().unwrap_or(0.0);
        let same = before["videoId"] == after["videoId"];
        self.check(name, same && wall > 0.0 && (content - wall).abs() < 1.0, json!({ "wallS": wall, "contentS": content, "sameVideo": same, "hidden": after["hidden"], "ad": after["ad"] }));
    }

    fn shot(&self, name: &str) {
        self.record(json!({ "kind": "shot", "name": name }));
        std::thread::sleep(Duration::from_secs(3));
    }

    /// The video's webview in Linea's window: 16:9 at the left of a window of this width.
    fn place(&self, width: f64, height: f64) -> tauri::Result<(f64, f64)> {
        self.window.set_size(LogicalSize::new(width, height))?;
        let video = (width - 340.0, (width - 340.0) * 9.0 / 16.0);
        self.page.set_position(LogicalPosition::new(20.0, 48.0))?;
        self.page.set_size(LogicalSize::new(video.0, video.1))?;
        Ok(video)
    }

    fn fills(&mut self, name: &str, size: (f64, f64)) {
        std::thread::sleep(Duration::from_secs(2));
        let now = self.snapshot();
        let near = |value: &Value, want: f64| (value.as_f64().unwrap_or(-1.0) - want).abs() <= 2.0;
        let ok = near(&now["window"][0], size.0) && near(&now["window"][1], size.1) && now["rect"][0] == json!(0) && now["rect"][1] == json!(0) && near(&now["rect"][2], size.0) && near(&now["rect"][3], size.1);
        self.check(name, ok, json!({ "asked": [size.0, size.1], "window": now["window"], "rect": now["rect"], "native": now["native"] }));
    }

    /// Seconds of each reading out of sight: `LINEA_PROBE_AWAY_S` (15; a long run asks for more).
    fn away() -> u64 {
        std::env::var("LINEA_PROBE_AWAY_S").ok().and_then(|s| s.parse().ok()).unwrap_or(15)
    }

    /// The TV page's own sign-in: it shows a code (a `shot`), the person confirms it in their browser,
    /// and the page goes on by itself. Up to 10 minutes.
    fn sign_in_by_code(&mut self) -> tauri::Result<()> {
        self.page.set_position(LogicalPosition::new(0.0, 0.0))?;
        self.page.set_size(LogicalSize::new(1100.0, 619.0))?;
        let started = Instant::now();
        while self.ask("window.__linea.drawn()")["code"] != json!(true) && self.snapshot()["signedIn"] != json!(true) && started.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_secs(1));
        }
        std::thread::sleep(Duration::from_secs(3));
        self.shot("tv-code");
        while self.snapshot()["signedIn"] != json!(true) && self.ask("window.__linea.drawn()")["signIn"] != json!(0) && started.elapsed() < Duration::from_secs(600) {
            std::thread::sleep(Duration::from_secs(1));
        }
        self.window.set_always_on_top(false)?;
        std::thread::sleep(Duration::from_secs(8));
        self.shot("tv-after");
        let after = self.snapshot();
        self.check("sign-in", started.elapsed() < Duration::from_secs(600), json!({ "afterS": started.elapsed().as_secs(), "signedIn": after["signedIn"], "drawn": self.ask("window.__linea.drawn()") }));
        Ok(())
    }

    fn run(&mut self, ids: &[String]) -> tauri::Result<()> {
        // The TV page asks for its code only in sight: a window behind others is `document.hidden`.
        self.window.set_always_on_top(tv())?;
        if std::env::var("LINEA_PROBE_CHECK").as_deref() == Ok("signed-in") {
            // Nothing plays: only whether the sign-in of an earlier run is still there.
            let now = self.snapshot();
            self.check("still signed in", now["signedIn"] == json!(true), json!({ "signedIn": now["signedIn"] }));
            return Ok(());
        }
        if std::env::var("LINEA_PROBE_CHECK").as_deref() == Ok("home") {
            // Whose home it is, and what its cards open. Nothing is asked to play: does the page, on its own?
            self.ask("window.__linea.askHome()");
            std::thread::sleep(Duration::from_secs(8));
            let now = self.snapshot();
            self.record(json!({ "kind": "home", "signedIn": now["signedIn"], "homes": self.ask("window.__linea.homes()"), "alone": { "videoId": now["videoId"].is_string(), "state": now["state"], "paused": now["paused"], "frames": now["frames"] } }));
            return Ok(());
        }
        if std::env::var("LINEA_PROBE_CHECK").as_deref() == Ok("tv-code") {
            std::thread::sleep(Duration::from_secs(14));
            let drawn = self.ask("window.__linea.drawn()");
            self.check("the TV page gives a code", drawn["code"] == json!(true), json!({ "drawn": drawn, "errors": self.snapshot()["errors"] }));
            self.shot("tv-code");
            return Ok(());
        }
        if std::env::var("LINEA_PROBE_LOGIN").as_deref() == Ok("1") {
            self.page.set_position(LogicalPosition::new(0.0, 0.0))?;
            self.page.set_size(LogicalSize::new(1100.0, 760.0))?;
            let started = Instant::now();
            while self.snapshot()["signedIn"] != json!(true) && started.elapsed() < Duration::from_secs(600) {
                std::thread::sleep(Duration::from_secs(1));
            }
            let signed_in = self.snapshot()["signedIn"] == json!(true);
            self.check("sign-in", signed_in, json!({ "afterS": started.elapsed().as_secs() }));
        }
        if tv() {
            self.sign_in_by_code()?;
            for (name, route) in [("tv-music", "#/browse?c=FEtopics_music"), ("tv-home", "#/")] {
                self.ask(&format!("window.__linea.go({})", json!(route)));
                std::thread::sleep(Duration::from_secs(6));
                let drawn = self.ask("window.__linea.drawn()");
                self.check(name, drawn["tiles"].as_u64().unwrap_or(0) > 0, drawn);
                self.shot(name);
            }
            self.ask(&format!("window.__linea.load({})", json!(ids[0])));
        } else {
            self.page.navigate(format!("{HOME}watch?v={}", ids[0]).parse().expect("a watch URL"))?;
        }
        std::thread::sleep(Duration::from_secs(5));
        let (mut played, mut at) = self.plays(Duration::from_secs(45));
        let without_help = played;
        if !played {
            self.record(json!({ "kind": "helped", "before": at, "play": self.ask("window.__linea.play()") }));
            (played, at) = self.plays(Duration::from_secs(45));
        }
        self.check("plays", played, json!({ "alone": without_help, "snapshot": at }));
        self.shot("page");
        let size = self.place(1000.0, 480.0)?;
        std::thread::sleep(Duration::from_secs(2));
        let isolated = self.ask("window.__linea.isolate(true)");
        self.fills("video fills its place", size);
        let over = self.ask("window.__linea.over()");
        self.check("nothing over the video", over["over"].as_array().is_some_and(Vec::is_empty), json!({ "at once": isolated["over"], "later": over["over"] }));
        self.shot("isolated");
        let size = self.place(1280.0, 640.0)?;
        self.fills("follows the window's size", size);
        self.shot("isolated-large");
        self.record(json!({ "kind": "load", "answer": self.ask(&format!("window.__linea.load({})", json!(ids[1]))) }));
        std::thread::sleep(Duration::from_secs(3));
        let (played, at) = self.plays(Duration::from_secs(45));
        self.check("the next song plays", played && at["videoId"] == json!(ids[1]), at);
        self.fills("still fills after the change", size);
        let over = self.ask("window.__linea.over()");
        self.check("nothing over it after the change", over["over"].as_array().is_some_and(Vec::is_empty), over);
        self.shot("changed");
        self.record(json!({ "kind": "pause", "answer": self.ask("window.__linea.pause()") }));
        std::thread::sleep(Duration::from_secs(3));
        let paused = self.snapshot();
        let over = self.ask("window.__linea.over()");
        self.check("nothing over it paused", paused["paused"] == json!(true) && over["over"].as_array().is_some_and(Vec::is_empty), json!({ "paused": paused["paused"], "over": over["over"] }));
        self.shot("paused");
        self.ask("window.__linea.play()");
        let _ = self.plays(Duration::from_secs(20));
        self.window.minimize()?;
        self.advances("goes on minimized", Self::away());
        self.window.unminimize()?;
        std::thread::sleep(Duration::from_secs(2));
        self.advances("goes on restored", 5);
        self.window.hide()?;
        self.advances("goes on hidden", Self::away());
        self.window.show()?;
        self.page.set_position(LogicalPosition::new(-8000.0, 0.0))?;
        self.advances("goes on off the window", Self::away());
        self.page.set_position(LogicalPosition::new(20.0, 48.0))?;
        self.shot("back");
        if tv() {
            // Does the TV's sign-in hold on YouTube Music's page too?
            self.page.navigate(HOME.parse().expect("a URL"))?;
            std::thread::sleep(Duration::from_secs(8));
            let music = self.snapshot();
            self.check("signed in on YouTube Music too", music["signedIn"] == json!(true), json!({ "signedIn": music["signedIn"], "path": music["path"] }));
            return Ok(());
        }
        self.ask(&format!("window.__linea.askLists({})", json!(ids[1])));
        std::thread::sleep(Duration::from_secs(8));
        let lists = self.ask("window.__linea.asked()");
        self.check("home", lists["home"]["shelves"].as_u64().unwrap_or(0) > 0, lists["home"].clone());
        self.check("radio", lists["radio"]["songs"].as_u64().unwrap_or(0) > 1, lists["radio"].clone());
        Ok(())
    }
}

fn main() {
    // Out of sight, on a Mac someone is using (native::stage): only the gate's window knows how.
    let unseen = cfg!(target_os = "macos") && std::env::var("LINEA_BACKGROUND").as_deref() == Ok("1") && std::env::var_os("LINEA_PROBE_RUN").is_some();
    if !unseen && !cfg!(target_os = "linux") && std::env::var("CI").as_deref() != Ok("true") && std::env::var("LINEA_ALLOW_WINDOWS").as_deref() != Ok("1") {
        eprintln!("ytm_probe: it opens a window and plays YouTube Music; it runs in CI (CI=true), with LINEA_ALLOW_WINDOWS=1, or out of sight on macOS (LINEA_BACKGROUND=1, scripts/ytm-probe/mac.sh)");
        std::process::exit(2);
    }
    let Some(out) = std::env::var_os("LINEA_PROBE_OUT").map(PathBuf::from) else {
        eprintln!("ytm_probe: set LINEA_PROBE_OUT to the file that receives the records");
        std::process::exit(2);
    };
    let ids: Vec<String> = std::env::var("LINEA_PROBE_IDS").unwrap_or_else(|_| "kJQP7kiw5Fk,YQHsXMglC9A,JGwWNGJdvx8,RgKAFK5djSk,OPf0YbXqDm0,CevxZvSJLk8".into()).split(',').map(str::to_string).collect();
    assert!(ids.len() >= 2, "LINEA_PROBE_IDS names two videos");
    let data_dir = std::env::var_os("LINEA_PROBE_DATA").map(PathBuf::from);
    let app = tauri::Builder::default()
        .setup(move |app| {
            if std::env::var_os("LINEA_PROBE_RUN").is_some() {
                return gate::setup(app, out, ids, data_dir).map_err(Into::into);
            }
            let window = WindowBuilder::new(app, "main").title("Linea YouTube Music probe").inner_size(1100.0, 760.0).resizable(true).build()?;
            window.add_child(WebviewBuilder::new("linea", WebviewUrl::App("index.html".into())).auto_resize(), LogicalPosition::new(0.0, 0.0), LogicalSize::new(1100.0, 760.0))?;
            let mut page = WebviewBuilder::new("ytm", WebviewUrl::External(if tv() { TV } else { HOME }.parse().expect("a URL"))).initialization_script(PAGE_JS);
            // The TV's sign-in from nothing: not the one an earlier run left in the default store.
            if tv() {
                page = page.incognito(true);
            }
            if let Some(dir) = data_dir {
                page = page.data_directory(dir);
            }
            if let Ok(agent) = std::env::var("LINEA_PROBE_AGENT") {
                page = page.user_agent(&agent);
            }
            let page = window.add_child(page, LogicalPosition::new(20.0, 48.0), LogicalSize::new(760.0, 428.0))?;
            append(&out, &json!({ "kind": "probe", "os": std::env::consts::OS, "webview": tauri::webview_version().ok() }));
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(6));
                let mut probe = Probe { out, window, page, failed: false };
                let result = probe.run(&ids);
                probe.record(json!({ "kind": "done", "failed": probe.failed, "error": result.as_ref().err().map(ToString::to_string), "last": probe.snapshot() }));
                handle.exit(if result.is_err() { 2 } else { i32::from(probe.failed) });
            });
            Ok(())
        })
        .build(tauri::generate_context!("examples/ytm_probe/tauri.conf.json"))
        .expect("error while building the YouTube Music probe");
    std::process::exit(app.run_return(|_, _| {}));
}

fn append(out: &Path, record: &Value) {
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(out) {
        let _ = writeln!(file, "{record}");
    }
}
