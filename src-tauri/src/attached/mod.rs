//! The lyrics on the browser's video: `main` itself, for a while a strip over the video's foot that takes no press and no
//! focus. [`policy`] says whether it should be there and [`geometry`] where; here the window goes and comes back.
//!
//! The page of `main` is the only one that sizes the window (`src/App.svelte`), so it hands the window over: told that the
//! strip is wanted ([`STRIP_EVENT`]), it ends what it was doing with the window and asks for it ([`strip_enter`]); told that
//! it is not any more, it gives it back ([`strip_leave`]). In between nothing else sizes it.
pub mod geometry;
pub mod policy;
pub mod screens;
#[cfg(test)]
mod tests;

use std::sync::{Mutex, MutexGuard};

use linea_core::browser::{BrowserCell, BrowserReport};
use linea_core::playback::{now_ms, AppState};
use tauri::{AppHandle, Emitter, Manager, Window};

use crate::app_state::AppContext;
use crate::window_size::{self, Frame, Size};
use policy::{decide, Attach, Input};

/// To the page: whether the strip is wanted.
pub const STRIP_EVENT: &str = "linea://strip";
/// A page that does not give the window back within this much (its process died, or the system froze it out of sight) leaves
/// nobody with a strip that takes no press.
const GIVES_BACK_WITHIN_MS: u64 = 1_000;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Stage {
    #[default]
    Away,
    /// On the video; where the window was before.
    On(Frame),
    /// The page was told to give it back, then.
    Leaving(Frame, u64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    Tell(bool),
    /// Where the video is now.
    Place,
    TakeBack,
}

#[derive(Default)]
struct Held {
    attach: Attach,
    /// Where the strip goes now, on the desktop.
    frame: Option<Frame>,
    /// The tab it is on.
    tab: Option<u32>,
    stage: Stage,
    /// The page's last word from here.
    told: bool,
    at_home: bool,
    supported: bool,
    /// What the tray's item shows.
    shown_wanted: Option<bool>,
}

impl Held {
    fn decided(&mut self, attach: Attach, report: Option<&BrowserReport>, frame: Option<Frame>, now_ms: u64) -> Option<Act> {
        self.attach = attach;
        self.tab = if attach.on { report.map(|report| report.tab_id).or(self.tab) } else { None };
        // A glitch: it stays where it was.
        self.frame = if attach.on { frame.or(self.frame) } else { None };
        match self.stage {
            Stage::Away if self.told != attach.on => {
                self.told = attach.on;
                Some(Act::Tell(attach.on))
            }
            Stage::Away => None,
            Stage::On(_) if attach.on => Some(Act::Place),
            Stage::On(back) => {
                self.stage = Stage::Leaving(back, now_ms);
                self.told = false;
                Some(Act::Tell(false))
            }
            Stage::Leaving(_, since) => (now_ms.saturating_sub(since) >= GIVES_BACK_WITHIN_MS).then_some(Act::TakeBack),
        }
    }

    /// The page hands the window, now at `back`: where it goes, if it is still wanted there.
    fn enter(&mut self, back: Frame) -> Option<Frame> {
        let frame = self.frame.filter(|_| self.attach.on && self.stage == Stage::Away)?;
        self.stage = Stage::On(back);
        Some(frame)
    }

    /// Where the window goes back to; `None` when it is back already.
    fn leave(&mut self) -> Option<Frame> {
        match std::mem::take(&mut self.stage) {
            Stage::Away => None,
            Stage::On(back) | Stage::Leaving(back, _) => {
                self.told = false;
                Some(back)
            }
        }
    }

    /// The page says where the person is. What it was told before it could hear is told again.
    fn heard(&mut self, at_home: bool) {
        self.at_home = at_home;
        if self.stage == Stage::Away {
            self.told = false;
        }
    }

    fn is_on(&self) -> bool {
        matches!(self.stage, Stage::On(_))
    }
}

/// The strip, for the app's whole life.
#[derive(Default)]
pub struct Strip(Mutex<Held>);

impl Strip {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// At the start, on the main thread, with `main` built: from here on the window follows what the extension says.
pub fn follow(app: &AppHandle) {
    let context = app.state::<AppContext>();
    context.strip.held().supported = places_windows();
    let told = app.clone();
    context.bridge.followed_by(move || refresh(&told));
}

/// The system lets a window say where it goes, in the space the browser's window is in: a Wayland session does neither, though
/// Linea's own window is in XWayland there.
#[cfg(target_os = "linux")]
fn places_windows() -> bool {
    let desktop = crate::desktop::desktop();
    desktop.x11 && !desktop.wayland
}

#[cfg(not(target_os = "linux"))]
fn places_windows() -> bool {
    true
}

/// Reads everything again, at each report and change of preference.
pub fn refresh(app: &AppHandle) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    // Reading the track is what says which report is its own.
    refresh_with(app, &context.hub.state(now_ms()));
}

/// As [`refresh`], at the ticker's pace, for a report that got old: with the state it has just read.
pub fn refresh_with(app: &AppHandle, state: &AppState) {
    let (Some(context), Some(window)) = (app.try_state::<AppContext>(), app.get_window("main")) else { return };
    let now_ms = now_ms();
    let cell: &BrowserCell = &context.bridge.cell;
    let matched = cell.matched().filter(|_| state.now_playing.is_some());
    let wanted = context.bridge.preferences.get().attach_to_video;
    let timed = state.lyrics.document.as_ref().is_some_and(|document| document.synced);
    let window_hidden = !crate::player::window::is_open() || !context.window_watch.on_screen();
    let tab = context.strip.held().tab;
    let own = tab.and_then(|tab| cell.tab(tab, now_ms));
    let report = matched.as_ref().or(own.as_ref());
    let place = report.and_then(|report| report.geometry.as_ref());
    // Asked of the main thread, which may be waiting for the strip: before it is held, and only for a video with a place.
    let own_scale = place.map_or(1.0, |_| window.scale_factor().unwrap_or(1.0));
    let screens = if cfg!(windows) && place.is_some() { window_size::screens(&window) } else { vec![] };
    let mut held = context.strip.held();
    let frame = place.and_then(|g| {
        let scale = geometry::screen_scale(g);
        let (x, y) = if cfg!(windows) { screens::shift(g.screen.as_ref(), scale, &screens)? } else { (0.0, 0.0) };
        geometry::strip_frame(g, unit(own_scale, scale)).map(|frame| Frame { x: frame.x + x, y: frame.y + y, ..frame })
    });
    let input = Input {
        matched: matched.as_ref(),
        own: own.as_ref(),
        placed: frame.is_some(),
        lyrics: state.lyrics.status,
        timed,
        players: state.now_playing.as_ref().is_some_and(|np| np.is_lineas()),
        window_hidden,
        at_home: held.at_home,
        wanted,
        supported: held.supported,
    };
    let attach = decide(input, held.attach, now_ms);
    let act = held.decided(attach, report, frame, now_ms);
    cell.set_attach(held.is_on(), attach.blocked, timed);
    let shows = (held.shown_wanted != Some(wanted)).then_some(wanted);
    held.shown_wanted = Some(wanted);
    drop(held);
    if let Some(wanted) = shows {
        crate::window::tray_strip(app, wanted);
    }
    match act {
        None => {}
        Some(Act::Tell(on)) => drop(app.emit_to("main", STRIP_EVENT, on)),
        Some(Act::Place) => on_main(app, |window| {
            // As it is by the time the main thread gets here.
            let context = window.state::<AppContext>();
            let held = context.strip.held();
            let frame = held.frame.filter(|_| held.is_on());
            drop(held);
            if let Some(frame) = frame {
                say(window_size::keep(window, frame));
            }
        }),
        Some(Act::TakeBack) => {
            tracing::warn!("the page did not give the window back: taken from the video without it");
            on_main(app, take_back);
        }
    }
}

/// How many of the desktop's units one of the browser's is (`Frame`'s space): the Mac has points for both, Windows real
/// pixels (and [`screens`] says from where), and GTK pixels over its own whole scale (`own_scale`).
fn unit(own_scale: f64, screen_scale: f64) -> f64 {
    if cfg!(target_os = "macos") {
        1.0
    } else if cfg!(windows) {
        screen_scale
    } else {
        screen_scale / own_scale
    }
}

fn on_main(app: &AppHandle, act: impl FnOnce(&Window) + Send + 'static) {
    let Some(window) = app.get_window("main") else { return };
    let main = window.clone();
    if let Err(error) = window.run_on_main_thread(move || act(&main)) {
        tracing::warn!(%error, "the strip was not moved");
    }
}

fn say(put: tauri::Result<()>) {
    if let Err(error) = put {
        tracing::warn!(%error, "the window was not put in its place");
    }
}

/// No press lands on it and it never has the keyboard, or as any window. A run out of sight is always so.
fn passive(window: &Window, on: bool) {
    if crate::window::out_of_sight() {
        return;
    }
    if let Err(error) = window.set_ignore_cursor_events(on).and_then(|()| window.set_focusable(!on)) {
        tracing::warn!(%error, on, "the window's presses and focus were not changed");
    }
}

fn take_back(window: &Window) {
    let Some(back) = window.state::<AppContext>().strip.held().leave() else { return };
    say(window_size::put(window, window_size::in_reach(window, back)));
    passive(window, false);
}

/// The page hands the window over, at rest and with nothing drawn in it. It answers with the size the page has there; with
/// `None` when it is not wanted on the video any more, and the window stays the page's.
#[tauri::command]
pub async fn strip_enter(window: Window) -> Option<Size> {
    let back = window_size::window_frame(&window).ok()?;
    let frame = window.state::<AppContext>().strip.held().enter(back)?;
    passive(&window, true);
    window_size::put_there(&window, frame).await.inspect_err(|error| tracing::warn!(%error, "the window did not go to the video")).ok()
}

/// The page takes the window back, where it was and as it was, and has its size; `None` when it has it already.
#[tauri::command]
pub async fn strip_leave(window: Window) -> Option<Size> {
    let back = window.state::<AppContext>().strip.held().leave()?;
    passive(&window, false);
    let back = window_size::in_reach(&window, back);
    window_size::put_there(&window, back).await.inspect_err(|error| tracing::warn!(%error, "the window did not come back")).ok()
}

/// The person is at Linea's Home, or left it: there the window stays theirs. The page's first one says that it hears from
/// here on.
#[tauri::command]
pub fn strip_home(app: AppHandle, at_home: bool) {
    let context = app.state::<AppContext>();
    context.strip.held().heard(at_home);
    refresh(&app);
}
