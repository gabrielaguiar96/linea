//! Spike: the controls over the video (docs/spikes/video-imersivo.md). One window as Linea's, with Linea's page and the
//! video's, in one of four arrangements (`OV_MODE`), all with the same controls (`ui/controls.js`) and the same clip:
//!   hoje   the video's page over Linea's, in its place, the controls around it
//!   cheio  the same with the video in the whole window, and the controls hidden under it: what the size alone costs
//!   a      Linea's page over the video's, which has the whole window
//!   b      the video's page has the whole window and draws the controls too; Linea's is out of the window
//! What it finds goes to `OV_OUT`/probe.jsonl; the recordings, next to it, are read by `read.py`.
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl, Window};

mod os;
// The app's own, as it is.
#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "../../../src-tauri/src/ytmusic/native.rs"]
mod native;

/// What `native.rs` asks its parent for.
#[cfg(target_os = "linux")]
fn on_main<T: Send + 'static>(window: &Window, does: impl FnOnce() -> tauri::Result<T> + Send + 'static) -> tauri::Result<T> {
    let (tx, done) = mpsc::channel();
    window.run_on_main_thread(move || drop(tx.send(does())))?;
    done.recv().map_err(|_| tauri::Error::FailedToReceiveMessage)?
}

#[cfg(target_os = "linux")]
const RADIUS: f64 = 18.0;
const AWAY: f64 = -4000.0;

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn var(name: &str, or: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| or.into())
}

/// The clip's place in one column (`columnClip` of feat/video-uma-coluna) or in two (`besideParts`), in short.
fn place_of(width: f64, height: f64) -> (f64, f64, f64, f64) {
    if width >= 760.0 && width / height >= 1.3 {
        let video = width - (width * 0.36).clamp(320.0, 440.0) - 32.0;
        return (16.0, 48.0, video, (video * 9.0 / 16.0).round());
    }
    let inset = if width >= 520.0 { 20.0 } else { 0.0 };
    (inset, 48.0, width - 2.0 * inset, ((width - 2.0 * inset) * 9.0 / 16.0).round())
}

#[tauri::command]
fn place(app: tauri::AppHandle, width: f64, height: f64) {
    if let Some(page) = app.get_webview("page") {
        put(&page, place_of(width, height));
    }
}

fn put(page: &Webview, (x, y, width, height): (f64, f64, f64, f64)) {
    let _ = page.set_bounds(tauri::Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(width, height).into() });
}

struct Probe {
    out: PathBuf,
    mode: String,
    window: Window,
    linea: Webview,
    page: Webview,
    size: (f64, f64),
}

impl Probe {
    fn say(&self, what: &str, said: Value) {
        let line = json!({ "what": what, "mode": self.mode, "said": said });
        println!("{line}");
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(self.out.join("probe.jsonl")).expect("OV_OUT");
        let _ = writeln!(file, "{line}");
    }

    fn ask(&self, webview: &Webview, expression: &str) -> Value {
        let (tx, rx) = mpsc::channel();
        let js = format!("(() => {{ try {{ return JSON.stringify({expression}) ?? 'null'; }} catch (e) {{ return JSON.stringify({{ threw: String(e) }}); }} }})()");
        if webview.eval_with_callback(js, move |answer| drop(tx.send(answer))).is_err() {
            return Value::Null;
        }
        let answer = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_default();
        serde_json::from_str(&serde_json::from_str::<String>(&answer).unwrap_or(answer)).unwrap_or(Value::Null)
    }

    /// Who draws the controls.
    fn controls(&self) -> &Webview {
        if self.mode == "b" { &self.page } else { &self.linea }
    }

    /// Records the window while `does` runs, `seconds` in all.
    fn record(&self, name: &str, seconds: f64, does: impl FnOnce()) {
        let mut tool = if cfg!(target_os = "macos") {
            let mut tool = std::process::Command::new(var("OV_REC", "rec"));
            tool.args([std::process::id().to_string(), self.out.join(format!("{name}.raw")).display().to_string(), seconds.to_string()]);
            tool
        } else {
            let mut tool = std::process::Command::new("ffmpeg");
            tool.args(["-nostdin", "-y", "-loglevel", "error"]);
            if cfg!(windows) {
                tool.args(["-f", "gdigrab", "-draw_mouse", "0", "-framerate", "60", "-i", "desktop"]);
            } else {
                tool.args(["-f", "x11grab", "-draw_mouse", "0", "-framerate", "60", "-i", &var("DISPLAY", ":0")]);
            }
            tool.args(["-t", &seconds.to_string(), "-fps_mode", "passthrough", "-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0"]).arg(self.out.join(format!("{name}.mkv")));
            tool
        };
        match tool.spawn() {
            Ok(mut child) => {
                sleep(1_200); // it takes a while to begin
                does();
                let _ = child.wait();
            }
            Err(error) => self.say("not recorded", json!(error.to_string())),
        }
    }

    fn raise(&self, webview: &Webview) {
        os::raise(&self.window, webview);
    }

    /// The window goes from one size to another as a change of form does: a size at each frame, for 0.6 s.
    fn grows(&self, from: (f64, f64), to: (f64, f64)) {
        let began = Instant::now();
        loop {
            let share = (began.elapsed().as_secs_f64() / 0.6).min(1.0);
            let eased = 1.0 - (1.0 - share).powi(3);
            let _ = self.window.set_size(LogicalSize::new((from.0 + (to.0 - from.0) * eased).round(), (from.1 + (to.1 - from.1) * eased).round()));
            if share >= 1.0 {
                return;
            }
            sleep(16);
        }
    }

    fn points(&self, name: &str) {
        let (width, height) = self.size;
        let mut said = serde_json::Map::new();
        for (point, at) in [("strip", (width / 2.0 + 120.0, 24.0)), ("search", (width / 2.0, 24.0)), ("middle", (width / 2.0, height * 0.3)), ("play", (width / 2.0, height - 40.0)), ("volume", (width - 36.0, height - 40.0)), ("edge", (2.0, height / 2.0))] {
            let system = os::under(&self.window, &self.linea, Some(&self.page), at);
            let of = |webview: &Webview, what: &str| {
                let (x, y) = webview.position().ok().zip(webview.window().scale_factor().ok()).map(|(p, s)| (f64::from(p.x) / s, f64::from(p.y) / s)).unwrap_or_default();
                self.ask(webview, &format!("window.{what}.at({}, {})", at.0 - x, at.1 - y))
            };
            let inside = if system == "linea" || self.mode == "b" { of(self.controls(), "controls") } else if system == "page" { of(&self.page, "page") } else { Value::Null };
            said.insert(point.into(), json!([system, inside]));
        }
        self.say(name, Value::Object(said));
    }

    fn costs(&self, seconds: u64) {
        self.ask(self.controls(), "window.controls.forget()");
        let (before, frames) = (self.ask(&self.page, "window.page.now()"), gtk_frames());
        let from = os::processor(&self.window, &self.linea, &self.page);
        let began = Instant::now();
        sleep(seconds * 1_000);
        let to = os::processor(&self.window, &self.linea, &self.page);
        let wall = began.elapsed().as_secs_f64();
        let (after, frames_after) = (self.ask(&self.page, "window.page.now()"), gtk_frames());
        let ticks = self.ask(self.controls(), "window.controls.ticks()");
        let mut percent = serde_json::Map::new();
        let mut sum = 0.0;
        for (name, end) in to.as_object().into_iter().flatten() {
            let used = (end.as_f64().unwrap_or(0.0) - from[name].as_f64().unwrap_or(0.0)) / wall * 100.0;
            if !["windowServer", "Xvfb", "picom", "dwm.exe"].contains(&name.as_str()) {
                sum += used;
            }
            percent.insert(name.clone(), json!((used * 10.0).round() / 10.0));
        }
        let gone = |name: &str| (after[name].as_f64().unwrap_or(0.0) - before[name].as_f64().unwrap_or(0.0)) / wall;
        let n = (frames_after.0 - frames.0) as f64;
        if gone("t") < 0.9 {
            self.say("THE CLIP STOOD STILL", json!([before, after]));
        }
        self.say("cost", json!({
            "wallS": wall, "cpuPercent": sum.round(), "each": percent,
            "clipS": gone("t") * wall, "decodedFps": gone("total"), "droppedFps": gone("dropped"), "presentedFps": gone("presented"),
            "controlsFps": ticks["count"].as_f64().unwrap_or(0.0) / wall, "controlsLongestMs": ticks["longest"],
            "gtkFps": n / wall, "gtkMsEach": if n > 0.0 { (frames_after.1 - frames.1) as f64 / n / 1000.0 } else { 0.0 },
        }));
    }

    fn run(&self) {
        let parts = var("OV_PARTS", "points,cost,fps,resize,form,ad,busy");
        let has = |part: &str| parts.split(',').any(|one| one == part);
        let over = self.mode == "a" || self.mode == "b";
        let full = (0.0, 0.0, self.size.0, self.size.1);
        // It plays.
        let began = Instant::now();
        while self.ask(&self.page, "window.page.now()")["t"].as_f64().unwrap_or(0.0) < 1.0 && began.elapsed() < Duration::from_secs(30) {
            sleep(200);
        }
        self.say("plays", json!({ "page": self.ask(&self.page, "window.page.now()"), "linea": self.ask(&self.linea, "[innerWidth, innerHeight, devicePixelRatio]"), "scale": self.window.scale_factor().ok(), "webview": tauri::webview_version().ok(), "place": if self.mode == "hoje" { json!(place_of(self.size.0, self.size.1)) } else { json!(full) }, "at": self.window.inner_position().ok().map(|p| [p.x, p.y]), "size": self.window.inner_size().ok().map(|s| [s.width, s.height]) }));
        sleep(2_000);
        if has("points") {
            self.points("points");
        }
        if has("fps") {
            self.record("fps", 6.0, || sleep(4_800));
        }
        if has("cost") {
            self.costs(var("OV_SECONDS", "60").parse().expect("OV_SECONDS"));
        }
        if has("resize") {
            let (small, wide, tall) = (self.size, (980.0, 552.0), (520.0, 700.0));
            self.record("resize", 7.0, || {
                for (from, to) in [(small, wide), (wide, tall), (tall, small)] {
                    self.grows(from, to);
                    sleep(1_000);
                }
            });
            self.say("after resize", json!({ "page": self.ask(&self.page, "window.page.now()"), "linea": self.ask(&self.linea, "[innerWidth, innerHeight]"), "size": self.window.inner_size().ok().map(|s| [s.width, s.height]) }));
        }
        if over && has("form") {
            // From the music's form, all of it Linea's, to the clip: the video is there already, under it.
            self.ask(self.controls(), "window.controls.over(false, false)");
            sleep(500);
            self.record("form", 3.0, || {
                self.ask(self.controls(), "window.controls.over(true)");
                sleep(900);
            });
        }
        if self.mode == "a" && has("ad") {
            let _ = self.linea.set_focus();
            self.ask(&self.linea, "window.controls.focus()");
            let before = json!([os::keyboard(&self.window, &self.linea, &self.page), self.ask(&self.linea, "window.controls.focused()")]);
            self.record("ad", 7.0, || {
                for _ in 0..3 {
                    let took = Instant::now();
                    // Linea's own background first, then the ad's page over it, in the place an ad has today.
                    self.ask(&self.linea, "window.controls.over(false, false)");
                    while self.ask(&self.linea, "window.controls.drawn()") != json!(true) {
                        sleep(2);
                    }
                    self.ask(&self.page, "window.page.ad(true)");
                    put(&self.page, place_of(self.size.0, self.size.1));
                    self.raise(&self.page);
                    self.say("to the ad", json!({ "ms": took.elapsed().as_millis() as u64 }));
                    sleep(900);
                    self.raise(&self.linea);
                    self.ask(&self.page, "window.page.ad(false)");
                    put(&self.page, full);
                    self.ask(&self.linea, "window.controls.over(true)");
                    sleep(700);
                }
            });
            self.ask(&self.linea, "window.controls.over(false, false)");
            self.ask(&self.page, "window.page.ad(true)");
            let ad = place_of(self.size.0, self.size.1);
            put(&self.page, ad);
            self.raise(&self.page);
            sleep(500);
            self.points("points in an ad");
            let skip = (ad.0 + ad.2 - 60.0, ad.1 + ad.3 - 32.0);
            self.say("skip button", json!([os::under(&self.window, &self.linea, Some(&self.page), skip), self.ask(&self.page, &format!("window.page.at({}, {})", skip.0 - ad.0, skip.1 - ad.1))]));
            self.raise(&self.linea);
            self.ask(&self.page, "window.page.ad(false)");
            put(&self.page, full);
            self.ask(&self.linea, "window.controls.over(true, false)");
            sleep(500);
            self.points("points after the ad");
            self.say("keyboard", json!({ "before": before, "after": [os::keyboard(&self.window, &self.linea, &self.page), self.ask(&self.linea, "window.controls.focused()")] }));
        }
        if over && has("busy") {
            self.ask(self.controls(), "window.controls.forget()");
            let _ = self.page.eval("window.page.busy(1000)");
            sleep(2_000);
            self.say("page busy for 1 s", self.ask(self.controls(), "window.controls.ticks()"));
        }
        self.say("done", json!(true));
    }
}

fn gtk_frames() -> (u64, u64) {
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        return (os::frames::COUNT.load(Relaxed), os::frames::MICROS.load(Relaxed));
    }
    #[allow(unreachable_code)]
    (0, 0)
}

/// The video's page and its clip, from another origin than Linea's, as YouTube Music is.
fn serve(clip: PathBuf) -> u16 {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("a port");
    let port = server.server_addr().to_ip().expect("an address").port();
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            // A thread each: a player that has enough for now leaves its request where it is.
            let clip = clip.clone();
            std::thread::spawn(move || {
                let header = |name: &str, value: &str| tiny_http::Header::from_bytes(name, value).expect("a header");
                if request.url() != "/clip.mp4" {
                    let _ = request.respond(tiny_http::Response::from_string(include_str!("../page/index.html")).with_header(header("Content-Type", "text/html; charset=utf-8")));
                    return;
                }
                let mut file = std::fs::File::open(&clip).expect("OV_CLIP");
                let all = file.metadata().map(|m| m.len()).unwrap_or(0);
                let range = request.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.as_str().trim_start_matches("bytes=").to_string());
                let (from, to) = match range.as_deref().and_then(|r| r.split_once('-')) {
                    Some((from, to)) => (from.parse().unwrap_or(0), to.parse().unwrap_or(all - 1).min(all - 1)),
                    None => (0, all - 1),
                };
                let _ = file.seek(SeekFrom::Start(from));
                let length = to + 1 - from;
                let headers = vec![header("Content-Type", "video/mp4"), header("Accept-Ranges", "bytes"), header("Content-Range", &format!("bytes {from}-{to}/{all}"))];
                let _ = request.respond(tiny_http::Response::new(if range.is_some() { 206.into() } else { 200.into() }, headers, file.take(length), Some(length as usize), None).with_chunked_threshold(usize::MAX));
            });
        }
    });
    port
}

fn main() {
    // On a Mac somebody uses it is never seen nor in front, and the clip has no sound. Elsewhere, only a machine of the CI's.
    if !cfg!(target_os = "macos") && std::env::var("CI").as_deref() != Ok("true") {
        eprintln!("over-video: only on a CI machine (CI=true), or on macOS, out of sight");
        std::process::exit(2);
    }
    let out = PathBuf::from(var("OV_OUT", "out"));
    std::fs::create_dir_all(&out).expect("OV_OUT");
    let mode = var("OV_MODE", "a");
    assert!(["hoje", "cheio", "a", "b"].contains(&mode.as_str()), "OV_MODE");
    let size = var("OV_SIZE", "600x741");
    let size = size.split_once('x').map(|(w, h)| (w.parse::<f64>().expect("OV_SIZE"), h.parse::<f64>().expect("OV_SIZE"))).expect("OV_SIZE");
    let port = serve(PathBuf::from(var("OV_CLIP", "clip.mp4")));
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![place])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            os::stage::prepare(app);
            let window = WindowBuilder::new(app, "main").title("Linea").inner_size(size.0, size.1).position(20.0, 10.0).transparent(true).decorations(false).shadow(false).always_on_top(!cfg!(target_os = "macos")).visible_on_all_workspaces(cfg!(target_os = "macos")).visible(false).focused(!cfg!(target_os = "macos")).focusable(!cfg!(target_os = "macos")).build()?;
            let (zero, all) = (LogicalPosition::new(0.0, 0.0), LogicalSize::new(size.0, size.1));
            let linea = WebviewBuilder::new("linea", WebviewUrl::App("index.html".into())).transparent(true).focused(false).initialization_script(format!("window.__MODE = {};", json!(mode)));
            let linea = if mode == "b" { linea } else { linea.auto_resize() };
            let linea = window.add_child(linea, if mode == "b" { LogicalPosition::new(AWAY, 0.0) } else { zero }, all)?;
            let mut page = WebviewBuilder::new("page", WebviewUrl::External(format!("http://127.0.0.1:{port}/").parse()?)).transparent(true).focused(false).initialization_script(format!("window.__SOFT = {};", cfg!(target_os = "linux")));
            if mode == "b" {
                page = page.initialization_script(include_str!("../ui/controls.js"));
            }
            if mode != "hoje" {
                page = page.auto_resize();
            }
            #[cfg(target_os = "linux")]
            let page = if var("OV_PAGE", "soft") == "soft" { native::add_soft(&window, page, zero, all)? } else { window.add_child(page, zero, all)? };
            #[cfg(not(target_os = "linux"))]
            let page = window.add_child(page, zero, all)?;
            #[cfg(target_os = "linux")]
            {
                native::draw_apart(&linea, 0.0)?;
                native::draw_apart(&page, RADIUS)?;
                os::draws_in_order(&linea);
            }
            // As the app does for its border (`pointer.rs`).
            #[cfg(windows)]
            window.set_resizable(true)?;
            if mode == "hoje" {
                put(&page, place_of(size.0, size.1));
            }
            #[cfg(target_os = "macos")]
            {
                os::stage::draw_covered(&linea);
                os::stage::draw_covered(&page);
            }
            #[cfg(not(target_os = "macos"))]
            window.show()?;
            let probe = Probe { out: out.clone(), mode: mode.clone(), window, linea, page, size };
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                sleep(1_500);
                // Shown from `setup` it stays out of the screen: AppKit is not done launching the app.
                #[cfg(target_os = "macos")]
                {
                    let window = probe.window.clone();
                    os::on_main(&probe.window, move || os::stage::show(&window).is_ok());
                    sleep(500);
                }
                #[cfg(target_os = "linux")]
                {
                    let window = probe.window.clone();
                    os::on_main(&probe.window, move || os::frames::watch(&window));
                }
                let top = match probe.mode.as_str() {
                    "a" => &probe.linea,
                    _ => &probe.page,
                };
                probe.raise(top);
                probe.run();
                handle.exit(0);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("over-video");
    std::process::exit(app.run_return(|_, _| {}));
}
