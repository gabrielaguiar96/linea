//! The gate of the plan "YouTube Music inside Linea" (Task 1): Linea's real window (transparent, no
//! borders, always on top) with three webviews (Linea's screen, the page, Google's sheet), and what the
//! prototype promises measured on it. `LINEA_PROBE_RUN` names the parts, in order:
//!   corners, swap, resize, drag, sheet      the window (each with a recording, `rec/<name>`)
//!   times                                   page made to home, click to sound, 5 times
//!   home, lists, atv, bad                   what the page itself asks, gets and says
//!   minimized, covered                      five songs, one after the other, out of sight; memory
//!   hand                                    20 s for a person to drag and resize the window
//!   repl                                    follows LINEA_PROBE_CMDS, for exploring
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use tauri::{LogicalPosition, LogicalSize, Manager, PhysicalPosition, Rect, WindowEvent};

use super::*;

const BAD: &str = "blocked=sJL6WA-aGkQ,private=yZIXLfi8CZQ,removed=MzMaC3-uOcQ";
pub const WIDTH: f64 = 712.0;
pub const HEIGHT: f64 = 396.0;
const HOME_HEIGHT: f64 = 470.0;
const SHEET: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F&hl=pt-BR";

/// Where the page is: over the cover, following the window, or out of the window (still playing).
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Video,
    Away,
}

/// The video's rect in a window this wide: what Linea's screen draws its cover with, too.
fn video_rect(width: f64) -> (f64, f64, f64, f64) {
    let video = width - 280.0;
    (20.0, 50.0, video, video * 9.0 / 16.0)
}

fn put(page: &Webview, place: Place, width: f64) {
    let (x, y, w, h) = video_rect(width);
    let x = if place == Place::Video { x } else { -4000.0 };
    let _ = page.set_bounds(Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w, h).into() });
}

pub struct Gate {
    out: PathBuf,
    app: tauri::AppHandle,
    window: Window,
    shell: Webview,
    data: Option<PathBuf>,
    place: Arc<Mutex<(Place, Option<Webview>)>>,
    probe: Option<Probe>,
    ids: Vec<String>,
    failed: bool,
}

fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.into())
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Safari's own user agent, with this Mac's Safari version: WKWebView's default one is refused by the
/// page ("not optimized for your browser"). Elsewhere the webview's default works.
fn agent() -> Option<String> {
    if let Ok(agent) = std::env::var("LINEA_PROBE_AGENT") {
        return Some(agent);
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    let read = Command::new("defaults").args(["read", "/Applications/Safari.app/Contents/Info", "CFBundleShortVersionString"]).output().ok()?;
    let version = String::from_utf8_lossy(&read.stdout).trim().to_string();
    Some(format!("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{version} Safari/605.1.15"))
}

/// The probe is out of sight on a Mac someone is using, and its window is drawn (`under`) or not.
fn unseen() -> bool {
    #[cfg(target_os = "macos")]
    return native::stage::on().is_some();
    #[cfg(not(target_os = "macos"))]
    false
}

/// The recordings of an unseen window need WebKit to draw it all the same (`LINEA_PROBE_DRAW=1`).
fn draws() -> bool {
    !unseen() || std::env::var_os("LINEA_PROBE_DRAW").is_some()
}

pub fn setup(app: &mut tauri::App, out: PathBuf, ids: Vec<String>, data: Option<PathBuf>) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    native::stage::prepare(app);
    // The `main` entry of tauri.conf.json, but for the size.
    let mut window = WindowBuilder::new(app, "main")
        .title("Linea")
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(320.0, 54.0)
        .position(60.0, 60.0)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .resizable(true)
        .shadow(false);
    if unseen() {
        // Lower on the screen: here a window grows up from its bottom edge, and all of it must stay under the wallpaper.
        window = window.visible(false).focused(false).focusable(false).position(60.0, 250.0);
    }
    let window = window.build()?;
    let shell = window.add_child(WebviewBuilder::new("linea", WebviewUrl::App("index.html".into())).transparent(true).auto_resize(), LogicalPosition::new(0.0, 0.0), LogicalSize::new(WIDTH, HEIGHT))?;
    #[cfg(target_os = "macos")]
    {
        if unseen() && draws() {
            native::stage::draw_covered(&shell);
        }
        native::stage::show(&window)?;
    }
    let place = Arc::new(Mutex::new((Place::Away, None::<Webview>)));
    let (placed, seen) = (place.clone(), out.clone());
    let scale = window.clone();
    window.on_window_event(move |event| match event {
        // The page follows the window from the window's own event, as the product would.
        WindowEvent::Resized(size) => {
            let width = size.to_logical::<f64>(scale.scale_factor().unwrap_or(1.0)).width;
            if let (place, Some(page)) = &*placed.lock().unwrap() {
                put(page, *place, width);
            }
            append(&seen, &json!({ "kind": "resized", "at": now_ms() as u64, "size": [size.width, size.height] }));
        }
        WindowEvent::Moved(at) => append(&seen, &json!({ "kind": "moved", "at": now_ms() as u64, "to": [at.x, at.y] })),
        _ => {}
    });
    append(&out, &json!({ "kind": "gate", "os": std::env::consts::OS, "webview": tauri::webview_version().ok(), "scale": window.scale_factor().ok() }));
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        sleep(2500);
        let mut gate = Gate { out, app: handle.clone(), window, shell, data, place, probe: None, ids, failed: false };
        for part in env("LINEA_PROBE_RUN", "").split(',').filter(|p| !p.is_empty()) {
            gate.record(json!({ "kind": "part", "name": part, "at": now_ms() as u64 }));
            if let Err(error) = gate.part(part) {
                gate.check(part, false, json!({ "error": error.to_string() }));
            }
        }
        gate.record(json!({ "kind": "done", "failed": gate.failed }));
        handle.exit(i32::from(gate.failed));
    });
    Ok(())
}

impl Gate {
    fn record(&self, record: Value) {
        append(&self.out, &record);
    }

    fn check(&mut self, name: &str, ok: bool, detail: Value) {
        self.failed |= !ok;
        self.record(json!({ "kind": "check", "name": name, "ok": ok, "detail": detail }));
    }

    fn part(&mut self, name: &str) -> tauri::Result<()> {
        match name {
            "corners" => self.corners(),
            "swap" => self.swap(),
            "resize" => self.resize(),
            "drag" => self.drag(),
            "sheet" => self.sheet(),
            "times" => self.times(),
            "home" => self.home(),
            "lists" => self.lists(),
            "atv" => self.atv(),
            "bad" => self.bad(),
            "minimized" | "covered" => self.changes(name),
            "hand" => self.hand(),
            "repl" => self.repl(),
            other => {
                self.check(other, false, json!("no such part"));
                Ok(())
            }
        }
    }

    // ---- the page ----

    /// Makes the page (out of the window), and gives when it was asked for.
    fn open(&mut self) -> tauri::Result<Instant> {
        let started = Instant::now();
        let known = self.known();
        let mut page = WebviewBuilder::new(format!("ytm{}", now_ms()), WebviewUrl::External(HOME.parse().expect("a URL")))
            .initialization_script(format!("window.__LINEA_IDS = {}; window.__LINEA_QUIET = {};", json!(known), unseen()))
            .initialization_script(PAGE_JS)
            .transparent(true);
        if let Some(dir) = &self.data {
            page = page.data_directory(dir.clone());
        }
        if let Some(agent) = agent() {
            page = page.user_agent(&agent);
        }
        let (_, _, w, h) = video_rect(WIDTH);
        // Without the account: a store of its own, empty, never on disk.
        if std::env::var_os("LINEA_PROBE_FRESH").is_some() {
            page = page.incognito(true);
        }
        let page = self.window.add_child(page, LogicalPosition::new(-4000.0, 50.0), LogicalSize::new(w, h))?;
        #[cfg(target_os = "macos")]
        if unseen() && draws() {
            native::stage::draw_covered(&page);
        }
        if cfg!(target_os = "linux") && std::env::var_os("LINEA_PROBE_HOLE").is_none() {
            // WebKitGTK's accelerated path stops drawing a video under a CSS `clip-path` (measured): there
            // the corners are the widget's own.
            native::round(&page, 10.0, false);
        }
        #[cfg(target_os = "linux")]
        if std::env::var_os("LINEA_PROBE_HARD").is_none() {
            native::soft(&page);
        }
        // Accelerated, Linea's own screen redraws the part behind the video 50 px off (a black strip and
        // black corners, measured): it draws on a surface of its own too.
        #[cfg(target_os = "linux")]
        match env("LINEA_PROBE_SHELL", "own").as_str() {
            "own" => native::round(&self.shell, 0.0, false),
            "soft" => native::soft(&self.shell),
            _ => {}
        }
        *self.place.lock().unwrap() = (Place::Away, Some(page.clone()));
        self.probe = Some(Probe { out: self.out.clone(), window: self.window.clone(), page, failed: false });
        Ok(started)
    }

    fn close(&mut self) {
        *self.place.lock().unwrap() = (Place::Away, None);
        if let Some(probe) = self.probe.take() {
            let _ = probe.page.close();
        }
        sleep(1500);
    }

    fn probe(&self) -> &Probe {
        self.probe.as_ref().expect("the page is open")
    }

    fn js(&self, expression: &str) -> Value {
        self.probe().ask(expression)
    }

    fn until(&self, limit_ms: u64, every_ms: u64, mut ready: impl FnMut(&Self) -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(limit_ms) {
            if ready(self) {
                return true;
            }
            sleep(every_ms);
        }
        false
    }

    /// The page is open on its home, with shelves on it.
    fn at_home(&mut self) -> tauri::Result<()> {
        if self.probe.is_none() {
            self.open()?;
        }
        let ready = self.until(40_000, 100, |g| g.js("window.__linea ? window.__linea.shelves().filter((s) => s.cards).length : 0").as_u64().unwrap_or(0) > 0) && self.until(20_000, 50, |g| g.js("window.__linea.ready()") == json!(true));
        let now = self.probe().snapshot();
        if !ready {
            self.check("home drawn", false, now.clone());
        }
        // The account is there, or is not, as this run was told: anything else ends it, with nothing tried.
        if let Some(wanted) = std::env::var_os("LINEA_PROBE_ACCOUNT") {
            if now["signedIn"] != json!(wanted == "1") {
                self.record(json!({ "kind": "account", "wanted": wanted == "1", "signedIn": now["signedIn"] }));
                self.record(json!({ "kind": "done", "failed": true }));
                std::process::exit(3);
            }
        }
        Ok(())
    }

    /// Every id the probe itself asks for: no other is ever recorded.
    fn known(&self) -> Vec<String> {
        let bad = env("LINEA_PROBE_BAD", BAD);
        self.ids.iter().cloned().chain([env("LINEA_PROBE_ATV", "yjo_aXygRDI")]).chain(bad.split(',').filter_map(|p| p.split_once('=')).map(|p| p.1.to_string())).collect()
    }

    fn system(&self) -> Value {
        #[cfg(target_os = "macos")]
        return native::stage::state(&self.window);
        #[cfg(not(target_os = "macos"))]
        Value::Null
    }

    fn put(&self, place: Place) {
        let width = self.window.inner_size().map(|s| s.to_logical::<f64>(self.window.scale_factor().unwrap_or(1.0)).width).unwrap_or(WIDTH);
        let mut placed = self.place.lock().unwrap();
        placed.0 = place;
        if let Some(page) = &placed.1 {
            put(page, place, width);
        }
    }

    /// The song `id` is the one that plays, its own content (not an ad's) moving. How long it took.
    fn sounds(&self, id: &str, limit_ms: u64) -> Option<(u64, bool)> {
        let started = Instant::now();
        let (mut last, mut ad) = (f64::MAX, false);
        while started.elapsed() < Duration::from_millis(limit_ms) {
            let now = self.probe().snapshot();
            if unseen() && now["loudest"].as_f64().unwrap_or(0.0) > 0.02 {
                self.record(json!({ "kind": "loud", "of": now["loudest"] }));
                std::process::exit(4);
            }
            ad |= now["ad"] == json!(true);
            let t = now["t"].as_f64().unwrap_or(0.0);
            if now["videoId"] == json!(id) && now["paused"] == json!(false) && now["ad"] == json!(false) && now["state"] == json!(1) && t > last {
                return Some((started.elapsed().as_millis() as u64, ad));
            }
            self.js("window.__linea.keep()");
            last = if now["ad"] == json!(true) || now["videoId"] != json!(id) { f64::MAX } else { t };
            sleep(60);
        }
        None
    }

    /// A song playing with only its video, in its place. Without an account a session's first song comes
    /// after ads that may take minutes (nothing here skips them), and its own stream may then be refused
    /// (`errorCode`): both are recorded, and a refused one is asked for again.
    fn playing(&mut self, id: &str, at: f64) -> tauri::Result<bool> {
        self.at_home()?;
        self.js("window.__linea.isolate(true)");
        if cfg!(target_os = "linux") {
            self.js("document.documentElement.classList.add('linea-square')");
        }
        let started = Instant::now();
        let mut sounds = None;
        for turn in 0..4 {
            self.js(&format!("window.__linea.start({}, {at})", json!(id)));
            let mut refused = Value::Null;
            while started.elapsed() < Duration::from_secs(400) {
                sounds = self.sounds(id, 3_000);
                if sounds.is_some() {
                    break;
                }
                let now = self.probe().snapshot();
                if !now["errorCode"].is_null() && now["ad"] == json!(false) && now["t"] == json!(0) {
                    refused = now["errorCode"].clone();
                    break;
                }
            }
            if turn > 0 || !refused.is_null() || started.elapsed() > Duration::from_secs(5) {
                self.record(json!({ "kind": "slow-start", "id": id, "turn": turn, "refused": refused, "afterS": started.elapsed().as_secs(), "silent": if sounds.is_none() { self.probe().snapshot() } else { Value::Null } }));
            }
            if refused.is_null() {
                break;
            }
        }
        self.js("window.__linea.isolate(true)");
        Ok(sounds.is_some())
    }

    fn class(&self, class: &str, on: bool) {
        let _ = self.shell.eval(format!("document.body.classList.toggle({}, {on})", json!(class)));
    }

    // ---- recordings ----

    /// The window's own pixels for `seconds`, as many frames a second as the machine gives, lossless:
    /// `rec/<name>.mkv` (Linux, Windows) or `rec/<name>/<ms>.png` (macOS, only the probe's window).
    fn recording(&self, name: &str, seconds: f64) -> Option<Child> {
        let dir = self.out.parent()?.join("rec");
        let _ = std::fs::create_dir_all(&dir);
        let at = self.window.outer_position().ok()?;
        let size = self.window.outer_size().ok()?;
        let (w, h) = ((size.width + 40) & !1, (size.height + 40) & !1);
        let (x, y) = ((at.x - 20).max(0), (at.y - 20).max(0));
        let mut command = if cfg!(target_os = "macos") {
            let mut c = Command::new(env("LINEA_PROBE_REC", "rec"));
            c.args([std::process::id().to_string(), dir.join(name).to_string_lossy().into_owned(), seconds.to_string()]);
            c
        } else {
            let mut c = Command::new(env("LINEA_PROBE_REC", "ffmpeg"));
            c.args(["-nostdin", "-y", "-loglevel", "error"]);
            if cfg!(windows) {
                c.args(["-f", "gdigrab", "-draw_mouse", "0", "-framerate", "60", "-offset_x", &x.to_string(), "-offset_y", &y.to_string(), "-video_size", &format!("{w}x{h}"), "-i", "desktop"]);
            } else {
                c.args(["-f", "x11grab", "-draw_mouse", "0", "-framerate", "60", "-video_size", &format!("{w}x{h}"), "-i", &format!("{}+{x},{y}", env("DISPLAY", ":0"))]);
            }
            c.args(["-t", &seconds.to_string(), "-fps_mode", "vfr", "-c:v", "libx264rgb", "-qp", "0", "-preset", "ultrafast"]).arg(dir.join(format!("{name}.mkv")));
            c
        };
        let log = std::fs::File::create(dir.join(format!("{name}.log"))).ok()?;
        let child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).spawn();
        self.record(json!({ "kind": "rec", "name": name, "at": now_ms() as u64, "region": [x, y, w, h], "window": [at.x, at.y, size.width, size.height], "started": child.is_ok() }));
        sleep(1200);
        child.ok()
    }

    fn recorded(&self, child: Option<Child>) {
        if let Some(mut child) = child {
            let _ = child.wait();
        }
    }

    fn still(&self, name: &str) {
        if !draws() {
            return;
        }
        sleep(400);
        let rec = self.recording(name, 1.0);
        self.recorded(rec);
    }

    // ---- the parts ----

    fn corners(&mut self) -> tauri::Result<()> {
        let plays = self.playing(&self.ids[0].clone(), 60.0)?;
        self.put(Place::Video);
        self.still("corners");
        if cfg!(target_os = "linux") {
            self.check("corners recorded", plays, self.probe().snapshot());
            return Ok(());
        }
        self.js("document.documentElement.style.setProperty('--linea-radius', '0px')");
        native::round(&self.probe().page, 10.0, false);
        self.still("corners-native");
        native::round(&self.probe().page, 0.0, false);
        self.js("document.documentElement.style.removeProperty('--linea-radius')");
        self.still("corners-off");
        self.check("corners recorded", plays, self.probe().snapshot());
        Ok(())
    }

    /// The cover still in its place, then the song's first frame, twice each way: the page already over
    /// the cover, transparent until that frame ("place"), or brought in from out of the window ("move").
    fn swap(&mut self) -> tauri::Result<()> {
        // A session's first song may come after minutes of ads: that one is not a measure of the swap.
        let last = self.ids[self.ids.len() - 1].clone();
        self.playing(&last, 60.0)?;
        self.class("cover", true);
        let ids = self.ids.clone();
        for (n, way) in ["place", "move", "place", "move"].iter().enumerate() {
            let id = &ids[n % ids.len()];
            self.js("(window.__linea.pause(), document.documentElement.classList.add('linea-wait'), 1)");
            self.put(if *way == "place" { Place::Video } else { Place::Away });
            sleep(600);
            let name = format!("swap-{way}-{n}");
            let rec = self.recording(&name, 9.0);
            let from = now_ms() as u64;
            self.js(&format!("window.__linea.start({}, 60)", json!(id)));
            let fresh = self.until(8_000, 20, |g| g.js("window.__linea.fresh").is_object());
            if *way == "move" {
                self.put(Place::Video);
            }
            self.recorded(rec);
            let now = self.probe().snapshot();
            self.check(&name, fresh, json!({ "from": from, "fresh": self.js("window.__linea.fresh"), "ad": now["ad"], "rect": now["rect"], "window": now["window"], "events": self.js(&format!("window.__linea.events({from})")) }));
        }
        self.class("cover", false);
        Ok(())
    }

    /// The window goes from 712 to 1000 px wide and back in 60 steps a second, as a person's drag would.
    fn resize(&mut self) -> tauri::Result<()> {
        let plays = self.playing(&self.ids[0].clone(), 60.0)?;
        self.put(Place::Video);
        self.class("cover", true);
        self.window.set_size(LogicalSize::new(1000.0, 560.0))?;
        sleep(800);
        let rec = self.recording("resize", 6.5);
        for step in 0..240 {
            let part = f64::from(if step < 120 { 120 - step } else { step - 120 }) / 120.0;
            self.window.set_size(LogicalSize::new(WIDTH + 288.0 * part, HEIGHT + 164.0 * part))?;
            sleep(16);
        }
        self.recorded(rec);
        self.window.set_size(LogicalSize::new(WIDTH, HEIGHT))?;
        sleep(500);
        self.class("cover", false);
        let now = self.probe().snapshot();
        self.check("resize recorded", plays, json!({ "rect": now["rect"], "window": now["window"] }));
        Ok(())
    }

    /// Without a hand: the top strip is Linea's screen's (nothing of the page over it, natively), it is a
    /// drag region, and the drag command is allowed to it. The drag itself is `hand`.
    fn drag(&mut self) -> tauri::Result<()> {
        self.at_home()?;
        self.put(Place::Video);
        sleep(300);
        let under: Vec<Value> = [(100.0, 20.0), (356.0, 20.0), (600.0, 20.0), (236.0, 160.0)].iter().map(|at| json!({ "at": [at.0, at.1], "webview": native::under(&self.window, &self.shell, &self.probe().page, *at) })).collect();
        let (tx, rx) = mpsc::channel();
        self.shell.eval_with_callback("[100, 356, 600].map((x) => Boolean(document.elementFromPoint(x, 20).closest('[data-tauri-drag-region]')))", move |a| drop(tx.send(a)))?;
        let region = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default();
        self.record(json!({ "kind": "drag", "under": under, "region": region }));
        Ok(())
    }

    fn hand(&mut self) -> tauri::Result<()> {
        let _ = self.shell.eval("document.getElementById('top').textContent = 'Arraste a janela por aqui e depois puxe a borda direita (20 s)'");
        let rec = self.recording("hand", 20.0);
        self.recorded(rec);
        let _ = self.shell.eval("document.getElementById('top').textContent = 'Linea'");
        Ok(())
    }

    /// Google's page in Linea's sheet: our header first, the page under it once it is loaded.
    fn sheet(&mut self) -> tauri::Result<()> {
        self.put(Place::Away);
        self.window.set_size(LogicalSize::new(WIDTH, HOME_HEIGHT))?;
        sleep(500);
        let rec = self.recording("sheet", 14.0);
        self.class("sheet", true);
        let started = Instant::now();
        let mut sheet = WebviewBuilder::new("google", WebviewUrl::External(SHEET.parse().expect("a URL")));
        if let Some(dir) = &self.data {
            sheet = sheet.data_directory(dir.clone());
        }
        // On a person's Mac the store may be signed in, and Google would show who they are to a recording:
        // the sheet opens in a store of its own there, empty, never on disk.
        if cfg!(target_os = "macos") {
            sheet = sheet.incognito(true);
        }
        if let Some(agent) = agent() {
            sheet = sheet.user_agent(&agent);
        }
        let sheet = self.window.add_child(sheet, LogicalPosition::new(-4000.0, 72.0), LogicalSize::new(360.0, 372.0))?;
        native::round(&sheet, 20.0, true);
        #[cfg(target_os = "macos")]
        if unseen() && draws() {
            native::stage::draw_covered(&sheet);
        }
        let google = Probe { out: self.out.clone(), window: self.window.clone(), page: sheet.clone(), failed: false };
        // Only whether the form is there; nothing is typed and nothing else is read.
        let form = "({ host: location.host, ready: document.readyState, form: Boolean(document.querySelector('#identifierId, input[name=identifier], input[type=email]')), types: [...document.querySelectorAll('input')].map((i) => i.type).slice(0, 6), refused: /may not be secure|pode não ser seguro/i.test((document.body || {}).innerText || ''), fits: [document.documentElement.scrollWidth, innerWidth, innerHeight], next: ((b) => b && Math.round(b.getBoundingClientRect().bottom))(document.querySelector('#identifierNext')), tall: document.documentElement.scrollHeight })";
        let mut last = Value::Null;
        while started.elapsed() < Duration::from_secs(12) {
            last = google.ask(form);
            if last["form"] == json!(true) && last["ready"] == json!("complete") {
                break;
            }
            sleep(100);
        }
        let took = started.elapsed().as_millis() as u64;
        sheet.set_position(LogicalPosition::new(176.0, 72.0))?;
        self.recorded(rec);
        self.still("sheet-native");
        // The other way to the round corners: the page stops above a 20 px white foot of our own.
        native::round(&sheet, 0.0, true);
        sheet.set_size(LogicalSize::new(360.0, 352.0))?;
        self.still("sheet-foot");
        self.check("google's page in the sheet", last["form"] == json!(true), json!({ "afterMs": took, "page": last }));
        sheet.close()?;
        self.class("sheet", false);
        self.window.set_size(LogicalSize::new(WIDTH, HEIGHT))?;
        sleep(500);
        Ok(())
    }

    /// Five times: from the page being made to its home with shelves, and from a click to the song.
    fn times(&mut self) -> tauri::Result<()> {
        self.close();
        self.record(json!({ "kind": "memory", "when": "no page", "of": native::memory(None) }));
        let mut all = Vec::new();
        for n in 0..5 {
            let started = self.open()?;
            self.at_home()?;
            let home = started.elapsed().as_millis() as u64;
            if n == 4 {
                sleep(20_000);
                self.record(json!({ "kind": "memory", "when": "home, nothing playing", "of": native::memory(Some(&self.probe().page)) }));
            }
            let id = self.ids[n % self.ids.len()].clone();
            self.js("window.__linea.isolate(true)");
            let click = self.js(&format!("window.__linea.start({}, 0)", json!(id)));
            let sound = self.sounds(&id, 420_000);
            let one = json!({ "homeMs": home, "clickToSoundMs": sound.map(|s| s.0), "adFirst": sound.map(|s| s.1), "playerWasThere": click["had"], "fresh": self.js("window.__linea.fresh"), "clicked": click["at"], "again": self.js("window.__linea.events(0).filter((e) => e.kind === 'again')"), "silent": if sound.is_none() { self.probe().snapshot() } else { Value::Null } });
            self.record(json!({ "kind": "time", "n": n, "of": one }));
            all.push(sound.is_some());
            if n < 4 {
                self.close();
            }
        }
        // And with the page already warm, five songs in a row.
        for n in 0..5 {
            let id = self.ids[(n + 1) % self.ids.len()].clone();
            self.js(&format!("window.__linea.start({}, 0)", json!(id)));
            let sound = self.sounds(&id, 420_000);
            self.record(json!({ "kind": "time-warm", "n": n, "clickToSoundMs": sound.map(|s| s.0), "adFirst": sound.map(|s| s.1) }));
            all.push(sound.is_some());
        }
        sleep(20_000);
        self.record(json!({ "kind": "memory", "when": "playing", "of": native::memory(Some(&self.probe().page)) }));
        self.check("times", all.iter().all(|ok| *ok), json!(all));
        Ok(())
    }

    /// The page's own answers after `ask`, and whether the song went on meanwhile.
    fn asks(&mut self, name: &str, ask: &str, wait_ms: u64) -> Value {
        let before = self.probe().snapshot();
        let from = before["at"].as_u64().unwrap_or(0);
        self.js(ask);
        self.until(wait_ms, 100, |g| g.js(&format!("window.__linea.got({from}).length")).as_u64().unwrap_or(0) > 0);
        sleep(1500);
        let after = self.probe().snapshot();
        let got = self.js(&format!("window.__linea.got({from})"));
        let wall = (after["at"].as_f64().unwrap_or(0.0) - before["at"].as_f64().unwrap_or(0.0)) / 1000.0;
        let content = after["t"].as_f64().unwrap_or(0.0) - before["t"].as_f64().unwrap_or(0.0);
        let went_on = before["videoId"] == after["videoId"] && (content - wall).abs() < 0.7;
        let first = got[0]["at"].as_u64().map(|at| at.saturating_sub(from));
        self.check(name, got.as_array().is_some_and(|a| !a.is_empty()) && went_on, json!({ "answers": got, "firstMs": first, "wallS": wall, "contentS": content, "sameSong": before["videoId"] == after["videoId"], "path": after["path"], "over": self.js("window.__linea.over()")["over"], "rect": after["rect"] }));
        got
    }

    fn home(&mut self) -> tauri::Result<()> {
        self.at_home()?;
        self.record(json!({ "kind": "home-first", "signedIn": self.probe().snapshot()["signedIn"], "answers": self.js("window.__linea.got(0)"), "shelves": self.js("window.__linea.shelves()") }));
        self.playing(&self.ids[1].clone(), 30.0)?;
        self.put(Place::Video);
        let home = "window.__linea.visit({ browseEndpoint: { browseId: 'FEmusic_home' } })";
        // Signed in, one asked too soon after the page opened may go unanswered (measured once): asked for
        // again after 3 s, and how many it took is recorded.
        let was = self.failed;
        let turns = (1..=4).find(|_| self.asks("home asked again, playing", home, 3_000).as_array().is_some_and(|a| !a.is_empty()));
        self.failed = was;
        self.check("home answers when asked again", turns.is_some(), json!({ "turns": turns }));
        self.asks("home continuation", "window.__linea.down()", 10_000);
        self.asks("home continuation, the second", "window.__linea.down()", 10_000);
        self.asks("home asked a third time", home, 10_000);
        self.record(json!({ "kind": "samples", "of": self.js("window.__linea.samples()") }));
        Ok(())
    }

    fn lists(&mut self) -> tauri::Result<()> {
        self.playing(&self.ids[1].clone(), 30.0)?;
        self.put(Place::Video);
        for (name, id) in [("album", env("LINEA_PROBE_ALBUM", "MPREb_5HsqbBKw813")), ("playlist", env("LINEA_PROBE_PLAYLIST", "VLRDCLAK5uy_kNueKS0Wo4zrtTFdYSa571cAP4a6z8GcA")), ("mix as a list", env("LINEA_PROBE_MIX", ""))] {
            if !id.is_empty() {
                self.asks(name, &format!("window.__linea.visit({{ browseEndpoint: {{ browseId: {} }} }})", json!(id)), 10_000);
            }
        }
        // What a mix card with only `watchPlaylistEndpoint` does (the page starts its first song), and
        // the page's own request for the radio of the song that plays.
        for (name, endpoint) in [("mix as the page plays it", "{ watchPlaylistEndpoint: { playlistId: 'RDAMVMYQHsXMglC9A' } }".to_string()), ("radio of another song, as the page plays it", format!("{{ watchEndpoint: {{ videoId: {0}, playlistId: 'RDAMVM' + {0} }} }}", json!(self.ids[2])))] {
            let was = self.failed;
            self.asks(name, &format!("window.__linea.visit({endpoint})"), 10_000);
            // These change the song by nature: recorded, not judged.
            self.failed = was;
            self.until(15_000, 200, |g| g.probe().snapshot()["state"] == json!(1));
            let now = self.probe().snapshot();
            self.record(json!({ "kind": "after", "name": name, "videoId": now["videoId"], "state": now["state"], "t": now["t"] }));
        }
        Ok(())
    }

    fn atv(&mut self) -> tauri::Result<()> {
        for id in [env("LINEA_PROBE_ATV", "yjo_aXygRDI"), self.ids[1].clone()] {
            let plays = self.playing(&id, 0.0)?;
            self.put(Place::Video);
            sleep(1500);
            self.check(&format!("kind of {id}"), plays, json!({ "verdict": self.js("window.__linea.verdict()"), "frame": self.js("window.__linea.drawFrame()"), "fresh": self.js("window.__linea.fresh") }));
            self.still(&format!("kind-{}", if id == self.ids[1] { "clip" } else { "atv" }));
        }
        Ok(())
    }

    /// Each bad video after a good song, and the good song again after it.
    fn bad(&mut self) -> tauri::Result<()> {
        let good = self.ids[1].clone();
        for (name, id) in env("LINEA_PROBE_BAD", BAD).split(',').filter_map(|p| p.split_once('=')) {
            let before = self.playing(&good, 30.0)?;
            let from = now_ms() as u64;
            let started = Instant::now();
            self.js(&format!("window.__linea.start({}, 0)", json!(id)));
            let (mut seen, mut last) = (Vec::new(), Value::Null);
            while started.elapsed() < Duration::from_secs(8) {
                let now = self.js("window.__linea.verdict()");
                let short = json!([now["state"], now["errorCode"], now["dataId"], now["id"], now["status"], now["reason"], now["sub"], now["seen"]]);
                if short != last {
                    seen.push(json!({ "ms": started.elapsed().as_millis() as u64, "of": now }));
                    last = short;
                }
                sleep(60);
            }
            self.put(Place::Video);
            self.still(&format!("bad-{name}"));
            let events = self.js(&format!("window.__linea.events({from})"));
            let after = self.playing(&good, 30.0)?;
            self.check(&format!("bad: {name}"), before && after, json!({ "timeline": seen, "events": events, "from": from, "goodBefore": before, "goodAfter": after }));
        }
        Ok(())
    }

    /// Five songs in a row out of sight, each to its own end: the page stays still when one ends, Linea
    /// sends the next, and it plays with nobody touching anything. `LINEA_PROBE_TAIL` seconds of each.
    fn changes(&mut self, state: &str) -> tauri::Result<()> {
        let tail: f64 = env("LINEA_PROBE_TAIL", "112").parse().unwrap_or(112.0);
        let ids = self.ids.clone();
        let plays = self.playing(&ids[0], 0.0)?;
        self.put(Place::Video);
        self.record(json!({ "kind": "memory", "when": "playing, in sight", "of": native::memory(Some(&self.probe().page)) }));
        let mut cover = None;
        if unseen() {
            // Minimizing would put a picture of the window in the person's Dock: ordered out, the page is as
            // `hidden` as minimized (measured on this Mac). And `covered` runs `under`: the wallpaper covers it.
            if state == "minimized" {
                self.window.hide()?;
            }
        } else if state == "minimized" {
            self.window.minimize()?;
        } else {
            let at = self.window.outer_position()?;
            let size = self.window.outer_size()?;
            let over = WindowBuilder::new(&self.app, "over").title("Over Linea").decorations(false).always_on_top(true).inner_size(900.0, 600.0).build()?;
            over.add_child(WebviewBuilder::new("over", WebviewUrl::App("index.html".into())).auto_resize(), LogicalPosition::new(0.0, 0.0), LogicalSize::new(900.0, 600.0))?;
            over.set_position(PhysicalPosition::new(at.x - 30, at.y - 30))?;
            over.set_size(tauri::PhysicalSize::new(size.width + 60, size.height + 60))?;
            over.set_focus()?;
            sleep(1500);
            let _ = over.get_webview("over").map(|w| w.eval("document.body.classList.add('blind')"));
            cover = Some(over);
        }
        sleep(1500);
        self.still(state);
        self.record(json!({ "kind": "out-of-sight", "state": state, "minimized": self.window.is_minimized().ok(), "visible": self.window.is_visible().ok(), "system": self.system(), "page": self.probe().snapshot() }));
        let started = Instant::now();
        let mut changed = 0;
        for n in 0..=5 {
            let id = &ids[n % ids.len()];
            // The first one is already playing; every other is Linea's `load`, after an end.
            let took = if n == 0 {
                Some((0, false))
            } else {
                self.js(&format!("window.__linea.start({}, 0)", json!(id)));
                // Logged out, a pod of ads can take over four minutes (measured), and none is skipped.
                self.sounds(id, 420_000)
            };
            let now = self.probe().snapshot();
            self.record(json!({ "kind": "change", "state": state, "n": n, "atS": started.elapsed().as_secs(), "clickToSoundMs": took.map(|t| t.0), "adFirst": took.map(|t| t.1), "minimized": self.window.is_minimized().ok(), "system": self.system(), "hidden": now["hidden"], "song": now }));
            if took.is_none() {
                break;
            }
            changed += usize::from(n > 0);
            if n == 5 {
                self.advances(state);
                break;
            }
            let from = now_ms() as u64;
            self.until(10_000, 250, |g| g.js(&format!("window.__linea.tail({tail})")).is_object());
            let mut sampled = Instant::now();
            let mut out = self.out.clone();
            out.set_file_name("probe.jsonl");
            // Logged out, a song may end with ads (30 s and 15 s, measured): the state is still 1 in them, and
            // the 0 comes only after them.
            let ended = self.until((tail as u64 + 420) * 1000, 250, |g| {
                if sampled.elapsed() > Duration::from_secs(60) {
                    sampled = Instant::now();
                    g.record(json!({ "kind": "memory", "when": format!("{state}, {} s", started.elapsed().as_secs()), "of": native::memory(Some(&g.probe().page)) }));
                }
                g.js(&format!("window.__linea.events({from}).some((e) => e.kind === 'held')")) == json!(true)
            });
            // Two seconds still: does the page start something on its own?
            sleep(2000);
            let still = self.probe().snapshot();
            self.record(json!({ "kind": "end", "n": n, "ended": ended, "after2s": { "videoId": still["videoId"], "state": still["state"], "t": still["t"], "paused": still["paused"], "ad": still["ad"] }, "events": self.js(&format!("window.__linea.events({from})")) }));
            if !ended {
                break;
            }
        }
        self.record(json!({ "kind": "memory", "when": format!("{state}, end"), "of": native::memory(Some(&self.probe().page)) }));
        self.check(&format!("five songs in a row, {state}"), plays && changed == 5, json!({ "changes": changed, "seconds": started.elapsed().as_secs(), "minimized": self.window.is_minimized().ok() }));
        if let Some(cover) = cover {
            cover.close()?;
        } else {
            if unseen() {
                #[cfg(target_os = "macos")]
                native::stage::show(&self.window)?;
            } else {
                self.window.unminimize()?;
            }
            sleep(1500);
            self.still("restored");
        }
        Ok(())
    }

    fn advances(&mut self, state: &str) {
        let probe = self.probe.as_mut().expect("the page is open");
        probe.advances(&format!("goes on, {state}"), 15);
        self.failed |= probe.failed;
    }

    /// One command a line: `js`/`shell` an expression, or a window command.
    fn repl(&mut self) -> tauri::Result<()> {
        let path = env("LINEA_PROBE_CMDS", "cmds");
        self.open()?;
        let mut done = 0;
        loop {
            let lines: Vec<String> = std::fs::File::open(&path).map(|f| BufReader::new(f).lines().map_while(Result::ok).collect()).unwrap_or_default();
            for line in &lines[done.min(lines.len())..] {
                let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
                let answer = match verb {
                    "js" => self.js(rest),
                    "shell" => json!(self.shell.eval(rest).is_ok()),
                    "nav" => json!(self.probe().page.navigate(rest.parse().expect("a URL")).is_ok()),
                    "video" => json!(self.put(Place::Video)),
                    "away" => json!(self.put(Place::Away)),
                    "bounds" => {
                        let n: Vec<f64> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
                        json!(self.probe().page.set_bounds(Rect { position: LogicalPosition::new(n[0], n[1]).into(), size: LogicalSize::new(n[2], n[3]).into() }).is_ok())
                    }
                    "shot" => json!(self.still(rest)),
                    "sleep" => json!(sleep(rest.parse().unwrap_or(1000))),
                    "memory" => native::memory(Some(&self.probe().page)),
                    "min" => {
                        let asked = self.window.minimize().is_ok();
                        sleep(800);
                        json!([asked, self.window.is_minimized().ok()])
                    },
                    "unmin" => json!(self.window.unminimize().is_ok()),
                    "part" => json!(self.part(rest).is_ok()),
                    "quit" => return Ok(()),
                    _ => json!("?"),
                };
                self.record(json!({ "kind": "repl", "line": line.chars().take(90).collect::<String>(), "answer": answer }));
            }
            done = lines.len();
            sleep(150);
        }
    }
}
