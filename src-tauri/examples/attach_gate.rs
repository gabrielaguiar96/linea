//! The attach gate (docs/plans/2026-12-14-fase1-extensao.md, Task 1, Step 4): does a window like the app's `main` go where
//! it is told over a browser's video, let the clicks through and leave the browser's focus alone?
//!
//! It is driven by its stdin, one order per line, and answers each with one JSON line on stdout. Sizes and places are
//! physical pixels. tests/extension/attach.e2e.test.ts gives the orders and looks at the screen.
//!
//!   place <x> <y> <width> <height>    -> {"kind":"placed","x","y","width","height","scale","clickThrough"}
//!   passive <true|false>              -> {"kind":"passive"} (as the app's window on its way to the video, and back)
//!   foreground                        -> {"kind":"foreground","window":{"class","title","pid"}} (Windows: who has the focus)
//!   over-fullscreen                   -> {"kind":"over-fullscreen","asked"} (macOS: joins other apps' full screen spaces)
//!
//! `clickThrough` is the system's own word where Rust reaches it (`ignoresMouseEvents`, `WS_EX_TRANSPARENT`), `null` on
//! Linux, where the test asks the X server. The window ends with its stdin. `attach-gate-record` goes to stderr at start.
//!
//! It opens a window, so it runs only in CI (`CI=true`), when asked (`LINEA_ALLOW_WINDOWS=1`), or on the display a headless
//! runner started (`LINEA_HEADLESS=1` with `XVFB_DISPLAY` equal to `DISPLAY`): AGENTS.md, rule 4.
//!
//!   cargo build -p linea --example attach_gate --features attach-gate,tauri/custom-protocol
//!
//! Always with `tauri/custom-protocol`: without it this context and the library's would both emit the macOS Info.plist symbol.
use std::io::BufRead;
use std::time::Duration;

use serde_json::json;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder};

/// The window system answers a move in its own time: what is read back is read after this.
const SETTLES: Duration = Duration::from_millis(400);

fn allowed() -> bool {
    let is = |name: &str, value: &str| std::env::var(name).as_deref() == Ok(value);
    let display = std::env::var("DISPLAY").ok().filter(|display| !display.is_empty());
    let headless = cfg!(target_os = "linux") && is("LINEA_HEADLESS", "1") && display.is_some() && std::env::var("XVFB_DISPLAY").ok() == display;
    is("CI", "true") || is("LINEA_ALLOW_WINDOWS", "1") || headless
}

fn main() {
    if !allowed() {
        eprintln!("attach_gate: it opens a window: it runs in CI (CI=true), under a headless runner, or with LINEA_ALLOW_WINDOWS=1");
        std::process::exit(2);
    }
    eprintln!("attach-gate-record: orders on stdin");
    tauri::Builder::default()
        .setup(|app| {
            let config = app.config().app.windows.iter().find(|w| w.label == "gate").cloned().ok_or("the config has no `gate` window")?;
            let window = WebviewWindowBuilder::from_config(app.handle(), &config)?.build()?;
            window.set_ignore_cursor_events(true)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                    println!("{}", obey(&window, &line).unwrap_or_else(|error| json!({ "kind": "error", "order": line, "error": error.to_string() })));
                }
                handle.exit(0);
            });
            Ok(())
        })
        .run(tauri::generate_context!("examples/attach_gate/tauri.conf.json"))
        .expect("error while running the attach gate");
}

fn obey(window: &WebviewWindow, line: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["place", x, y, width, height] => {
            window.set_size(PhysicalSize::new(width.parse::<u32>()?, height.parse::<u32>()?))?;
            window.set_position(PhysicalPosition::new(x.parse::<i32>()?, y.parse::<i32>()?))?;
            std::thread::sleep(SETTLES);
            let (at, size) = (window.outer_position()?, window.outer_size()?);
            Ok(json!({
                "kind": "placed", "x": at.x, "y": at.y, "width": size.width, "height": size.height,
                "scale": window.scale_factor()?, "clickThrough": on_main(window, click_through)?,
            }))
        }
        ["passive", on] => {
            let on: bool = on.parse()?;
            window.set_ignore_cursor_events(on)?;
            window.set_focusable(!on)?;
            Ok(json!({ "kind": "passive" }))
        }
        ["foreground"] => Ok(json!({ "kind": "foreground", "window": foreground() })),
        ["over-fullscreen"] => Ok(json!({ "kind": "over-fullscreen", "asked": on_main(window, over_fullscreen)? })),
        _ => Err("no such order".into()),
    }
}

/// The systems' windows are asked on the main thread.
fn on_main<T: Send + 'static>(window: &WebviewWindow, ask: fn(&WebviewWindow) -> T) -> Result<T, Box<dyn std::error::Error>> {
    let (tell, told) = std::sync::mpsc::channel();
    let asked = window.clone();
    window.run_on_main_thread(move || {
        let _ = tell.send(ask(&asked));
    })?;
    Ok(told.recv_timeout(Duration::from_secs(5))?)
}

#[cfg(target_os = "macos")]
fn ns_window(window: &WebviewWindow) -> Option<&objc2_app_kit::NSWindow> {
    // SAFETY: on the main thread (`on_main`), and the window lives as long as the app.
    window.ns_window().ok().map(|ns| unsafe { &*ns.cast() })
}

#[cfg(target_os = "macos")]
fn click_through(window: &WebviewWindow) -> Option<bool> {
    ns_window(window).map(|ns| ns.ignoresMouseEvents())
}

#[cfg(target_os = "macos")]
fn over_fullscreen(window: &WebviewWindow) -> bool {
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;
    ns_window(window).is_some_and(|ns| {
        ns.setCollectionBehavior(ns.collectionBehavior() | Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary);
        true
    })
}

#[cfg(windows)]
fn click_through(window: &WebviewWindow) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TRANSPARENT};
    // SAFETY: the handle is the live window's own.
    window.hwnd().ok().map(|hwnd| unsafe { GetWindowLongPtrW(hwnd.0, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT != 0)
}

/// The window the person's keys go to, whoever's it is.
#[cfg(windows)]
fn foreground() -> Option<serde_json::Value> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
    let (mut class, mut title, mut pid) = ([0u16; 256], [0u16; 256], 0u32);
    // SAFETY: a window that is gone meanwhile answers nothing, and each buffer goes with its own length.
    let (class_len, title_len) = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        GetWindowThreadProcessId(hwnd, &mut pid);
        (GetClassNameW(hwnd, class.as_mut_ptr(), 256), GetWindowTextW(hwnd, title.as_mut_ptr(), 256))
    };
    let said = |text: &[u16], len: i32| String::from_utf16_lossy(&text[..len.max(0) as usize]);
    Some(json!({ "class": said(&class, class_len), "title": said(&title, title_len), "pid": pid }))
}

#[cfg(not(windows))]
fn foreground() -> Option<serde_json::Value> {
    None
}

#[cfg(target_os = "linux")]
fn click_through(_window: &WebviewWindow) -> Option<bool> {
    None
}

#[cfg(not(target_os = "macos"))]
fn over_fullscreen(_window: &WebviewWindow) -> bool {
    false
}
