//! What each system's own API is needed for: which webview is over the other, which one a point of the window goes to,
//! how much of the processor the whole of it takes. The stage (macOS) is the one of the YouTube Music spike.
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{Webview, Window};

const WAIT: Duration = Duration::from_secs(5);

/// `does` on the main thread, and what came of it.
pub fn on_main<T: Send + 'static>(window: &Window, does: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    window.run_on_main_thread(move || drop(tx.send(does()))).ok()?;
    rx.recv_timeout(WAIT).ok()
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
pub mod stage {
    use std::ptr::NonNull;

    use objc2::{msg_send, runtime::AnyObject, sel};
    use objc2_app_kit::{NSApplication, NSApplicationDidUpdateNotification, NSWindow};
    use objc2_foundation::{MainThreadMarker, NSNotification, NSNotificationCenter};
    use tauri::{App, Webview, Window};

    /// Under everything the system draws behind the windows, the wallpaper too: nobody ever sees it, and a recording of
    /// the window alone still does.
    const UNDER: isize = -2_147_483_630;

    fn settle(window: &NSWindow) {
        if !window.ignoresMouseEvents() {
            window.setIgnoresMouseEvents(true);
        }
        if window.level() != UNDER {
            window.setLevel(UNDER);
        }
    }

    pub fn prepare(app: &mut App) {
        app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
        let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
            let Some(main_thread) = MainThreadMarker::new() else { return };
            for window in NSApplication::sharedApplication(main_thread).windows() {
                settle(&window);
            }
        });
        // SAFETY: AppKit's own name, and the block takes the notification it is given; it lives as long as the app.
        let observer = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(NSApplicationDidUpdateNotification), None, None, &block) };
        std::mem::forget(observer);
    }

    /// Settled first, and only then on the screen. On the main thread.
    pub fn show(window: &Window) -> tauri::Result<()> {
        // SAFETY: `window`'s own NSWindow, alive as long as it; `setup` runs on the main thread.
        settle(unsafe { &*window.ns_window()?.cast::<NSWindow>() });
        window.show()
    }

    /// WebKit stops drawing a covered window: here it draws as in one that is seen.
    pub fn draw_covered(webview: &Webview) {
        let _ = webview.with_webview(|webview| {
            let view = webview.inner().cast::<AnyObject>();
            // SAFETY: this webview's WKWebView, on the main thread; the private setter is called only if it has it.
            unsafe {
                let has: bool = msg_send![view, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
                if has {
                    let _: () = msg_send![view, _setWindowOcclusionDetectionEnabled: false];
                }
            }
        });
    }
}

#[cfg(target_os = "macos")]
fn view_of(webview: &Webview) -> usize {
    let (tx, rx) = mpsc::channel();
    let _ = webview.with_webview(move |webview| {
        let _ = tx.send(webview.inner() as usize);
    });
    rx.recv_timeout(WAIT).unwrap_or(0)
}

/// `webview` goes over all the others of its window.
#[cfg(target_os = "macos")]
pub fn raise(window: &Window, webview: &Webview) {
    use objc2::{msg_send, runtime::AnyObject};
    let view = view_of(webview);
    on_main(window, move || {
        // SAFETY: a live WKWebView in its superview, on the main thread; NSWindowAbove is 1, over all with no other view named.
        unsafe {
            let view = view as *mut AnyObject;
            let parent: *mut AnyObject = msg_send![view, superview];
            let _: () = msg_send![parent, addSubview: view, positioned: 1isize, relativeTo: std::ptr::null_mut::<AnyObject>()];
        }
    });
}

/// Which webview the system gives this point of the window to.
#[cfg(target_os = "macos")]
pub fn under(window: &Window, linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> Value {
    use objc2::{msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    let (linea, page) = (view_of(linea), page.map_or(0, view_of));
    json!(on_main(window, move || {
        // SAFETY: the views are alive on the main thread, where this runs; the walk stops at nil.
        unsafe {
            let window: *mut AnyObject = msg_send![linea as *mut AnyObject, window];
            let content: *mut AnyObject = msg_send![window, contentView];
            let frame: NSRect = msg_send![content, frame];
            let mut view: *mut AnyObject = msg_send![content, hitTest: NSPoint::new(at.0, frame.size.height - at.1)];
            while !view.is_null() {
                if view as usize == linea {
                    return "linea";
                }
                if view as usize == page {
                    return "page";
                }
                view = msg_send![view, superview];
            }
            "other"
        }
    }))
}

/// Which webview has the window's keyboard.
#[cfg(target_os = "macos")]
pub fn keyboard(window: &Window, linea: &Webview, page: &Webview) -> Value {
    use objc2::{msg_send, runtime::{AnyObject, Bool}, sel};
    let (linea, page) = (view_of(linea), view_of(page));
    json!(on_main(window, move || {
        // SAFETY: as in `under`; a first responder that is no view has no superview.
        unsafe {
            let window: *mut AnyObject = msg_send![linea as *mut AnyObject, window];
            let mut view: *mut AnyObject = msg_send![window, firstResponder];
            while !view.is_null() {
                if view as usize == linea {
                    return "linea";
                }
                if view as usize == page {
                    return "page";
                }
                let has: Bool = msg_send![view, respondsToSelector: sel!(superview)];
                view = if has.as_bool() { msg_send![view, superview] } else { std::ptr::null_mut() };
            }
            "other"
        }
    }))
}

/// Seconds of processor so far, by process: the app, each page, WebKit's graphics, and the system's own window server.
#[cfg(target_os = "macos")]
pub fn processor(window: &Window, linea: &Webview, page: &Webview) -> Value {
    use objc2::{msg_send, runtime::AnyObject, sel};
    let views = [view_of(linea), view_of(page)];
    let pids = on_main(window, move || {
        // SAFETY: live views on the main thread; the private getters are asked for only if they are there.
        unsafe {
            let pid = |view: usize, which: objc2::runtime::Sel| -> i32 {
                let view = view as *mut AnyObject;
                let has: bool = msg_send![view, respondsToSelector: which];
                if !has { 0 } else if which == sel!(_webProcessIdentifier) { msg_send![view, _webProcessIdentifier] } else { msg_send![view, _gpuProcessIdentifier] }
            };
            [("linea", pid(views[0], sel!(_webProcessIdentifier))), ("page", pid(views[1], sel!(_webProcessIdentifier))), ("gpu", pid(views[1], sel!(_gpuProcessIdentifier)))]
        }
    });
    let mut all: Vec<(String, i32)> = pids.into_iter().flatten().map(|(name, pid)| (name.to_string(), pid)).collect();
    all.push(("app".into(), std::process::id() as i32));
    let server = std::process::Command::new("pgrep").args(["-x", "WindowServer"]).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok());
    all.extend(server.map(|pid| ("windowServer".to_string(), pid)));
    let mut said = serde_json::Map::new();
    for (name, pid) in all {
        let out = std::process::Command::new("ps").args(["-o", "time=", "-p", &pid.to_string()]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        // [hh:]mm:ss.cc
        let s = out.split(':').fold(0.0, |sum, part| sum * 60.0 + part.parse::<f64>().unwrap_or(0.0));
        said.insert(name, json!(s));
    }
    Value::Object(said)
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
fn window_of(webview: &Webview) -> isize {
    use windows::Win32::Foundation::HWND;
    let (tx, rx) = mpsc::channel();
    let _ = webview.with_webview(move |webview| {
        let mut own = HWND::default();
        // SAFETY: the webview's own controller, on its thread.
        let _ = unsafe { webview.controller().ParentWindow(&mut own) };
        let _ = tx.send(own.0 as isize);
    });
    rx.recv_timeout(WAIT).unwrap_or(0)
}

/// Tauri's border, a window of its own.
#[cfg(windows)]
fn border(window: &Window) -> isize {
    use windows::{core::w, Win32::UI::WindowsAndMessaging::FindWindowExW};
    let Ok(main) = window.hwnd() else { return 0 };
    // SAFETY: a live handle and a name that lives as long as the app.
    unsafe { FindWindowExW(Some(main), None, w!("TAURI_DRAG_RESIZE_BORDERS"), None) }.map_or(0, |found| found.0 as isize)
}

/// `webview` goes over all the others of its window, and the border over it.
#[cfg(windows)]
pub fn raise(window: &Window, webview: &Webview) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE}};
    let (own, border) = (window_of(webview), border(window));
    on_main(window, move || {
        for one in [own, border].into_iter().filter(|one| *one != 0) {
            // SAFETY: handles of this thread's own windows.
            let _ = unsafe { SetWindowPos(HWND(one as _), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
        }
    });
}

#[cfg(windows)]
pub fn under(window: &Window, linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> Value {
    use windows::Win32::{Foundation::{HWND, POINT}, UI::WindowsAndMessaging::{IsChild, WindowFromPoint}};
    let (linea, page, border) = (window_of(linea), page.map_or(0, window_of), border(window));
    let origin = window.inner_position().unwrap_or_default();
    let scale = window.scale_factor().unwrap_or(1.0);
    // SAFETY: only asks.
    let found = unsafe { WindowFromPoint(POINT { x: origin.x + (at.0 * scale) as i32, y: origin.y + (at.1 * scale) as i32 }) };
    let within = |of: isize| of != 0 && (found.0 as isize == of || unsafe { IsChild(HWND(of as _), found) }.as_bool());
    json!(if within(border) { "border" } else if within(page) { "page" } else if within(linea) { "linea" } else { "other" })
}

/// Which page the system gives the keys to: the one whose window has the focus of its thread.
#[cfg(windows)]
pub fn keyboard(_window: &Window, linea: &Webview, page: &Webview) -> Value {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild, GUITHREADINFO}};
    let (linea, page) = (window_of(linea), window_of(page));
    // SAFETY: only asks.
    unsafe {
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let _ = GetGUIThreadInfo(thread, &mut info);
        let within = |of: isize| info.hwndFocus.0 as isize == of || IsChild(HWND(of as _), info.hwndFocus).as_bool();
        json!(if within(linea) { "linea" } else if within(page) { "page" } else { "other" })
    }
}

/// By the cycles each process used: the times Windows keeps count whole ticks of its clock, and these pages, which wake at each
/// tick and are done before the next one, had none (measured on a virtual machine: 0 % with a video on).
#[cfg(windows)]
pub fn processor(_window: &Window, _linea: &Webview, _page: &Webview) -> Value {
    let script = r#"
Add-Type -Namespace W -Name C -MemberDefinition '[DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint a, bool b, uint c); [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h); [DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(IntPtr h, out ulong c);'
$hz = [double](Get-ItemProperty 'HKLM:/HARDWARE/DESCRIPTION/System/CentralProcessor/0').'~MHz' * 1e6
$all = Get-CimInstance Win32_Process; $own = @(OWN)
for ($i = 0; $i -lt $own.Count; $i++) { $own += @($all | Where-Object { $_.ParentProcessId -eq $own[$i] -and $_.Name -ne 'powershell.exe' -and $_.Name -ne 'ffmpeg.exe' -and $_.ProcessId -notin $own } | ForEach-Object { $_.ProcessId }) }
$o = [ordered]@{}
foreach ($p in $all) { if ($p.ProcessId -in $own -or $p.Name -eq 'dwm.exe') {
  $n = $p.Name; if ($p.CommandLine -match '--type=([a-z-]+)') { $n = $Matches[1] }
  $h = [W.C]::OpenProcess(0x1000, $false, $p.ProcessId); $c = [uint64]0; $null = [W.C]::QueryProcessCycleTime($h, [ref]$c); $null = [W.C]::CloseHandle($h)
  $o[$n] = [double]$o[$n] + $c / $hz } }
$o | ConvertTo-Json -Compress"#
        .replace("OWN", &std::process::id().to_string());
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    serde_json::from_str(out.trim()).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------- Linux

/// `webview` goes over all the others: its GDK window, by which the pointer goes. What is drawn over what is another matter:
/// GTK draws a container's children in the order they were put there, whatever their windows' (seen: the pointer was Linea's
/// and the video hid its controls). [`draws_in_order`] makes it one order.
#[cfg(target_os = "linux")]
pub fn raise(_window: &Window, webview: &Webview) {
    use gtk::prelude::WidgetExt;
    let (tx, rx) = mpsc::channel();
    let _ = webview.with_webview(move |webview| {
        let view = webview.inner();
        if let Some(own) = view.window() {
            own.raise();
        }
        // All of the window: what is over what changed.
        view.toplevel().map(|top| top.queue_draw());
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(WAIT);
}

/// The container of the webviews draws them in their windows' own order, from the lowest up. Once, at the start.
#[cfg(target_os = "linux")]
pub fn draws_in_order(webview: &Webview) {
    use gtk::prelude::*;
    let _ = webview.with_webview(|webview| {
        let linea = webview.inner();
        let Some(container) = linea.parent().and_then(|parent| parent.downcast::<gtk::Container>().ok()) else { return eprintln!("no container") };
        // OV_BANDS=TOP,FOOT: of Linea over the video only its two bands are blended, since between them it is empty.
        let bands = std::env::var("OV_BANDS").ok().and_then(|both| both.split_once(',').and_then(|(top, foot)| Some((top.parse::<f64>().ok()?, foot.parse::<f64>().ok()?))));
        container.connect_draw(move |container, context| {
            let children = container.children();
            let Some(first) = children.first().and_then(|child| child.window()).and_then(|own| own.parent()) else { return gtk::glib::Propagation::Proceed };
            let order = first.children();
            for (place, own) in order.iter().enumerate().rev() {
                let Some(child) = children.iter().find(|child| child.window().as_ref() == Some(own)) else { continue };
                let (width, height) = (f64::from(child.allocated_width()), f64::from(child.allocated_height()));
                let parts = match bands {
                    Some((top, foot)) if place == 0 && child == linea.upcast_ref::<gtk::Widget>() => vec![(0.0, top), ((height - foot).max(top), foot)],
                    _ => vec![(0.0, height)],
                };
                // Each by itself: a clip of the two would have the whole window for its bounds.
                for (from, tall) in parts {
                    let _ = context.save();
                    context.rectangle(0.0, from, width, tall);
                    context.clip();
                    if context.clip_extents().is_ok_and(|(left, top, right, bottom)| right > left && bottom > top) {
                        container.propagate_draw(child, context);
                    }
                    let _ = context.restore();
                }
            }
            gtk::glib::Propagation::Stop
        });
    });
}

/// The GDK window that holds the point, from the one on top down: the order X11 gives the pointer by.
#[cfg(target_os = "linux")]
pub fn under(_window: &Window, linea: &Webview, page: Option<&Webview>, at: (f64, f64)) -> Value {
    use gtk::prelude::*;
    let order = |webview: &Webview| {
        let (tx, rx) = mpsc::channel();
        let _ = webview.with_webview(move |webview| {
            let view = webview.inner();
            let Some(own) = view.window() else { return };
            let (x, y, width, height) = (own.position().0, own.position().1, own.width(), own.height());
            let holds = at.0 >= f64::from(x) && at.1 >= f64::from(y) && at.0 < f64::from(x + width) && at.1 < f64::from(y + height);
            // `gdk_window_get_children`: from the top one down.
            let place = own.parent().map(|parent| parent.children().iter().position(|one| one == &own));
            let _ = tx.send(if holds { place.flatten() } else { None });
        });
        rx.recv_timeout(WAIT).ok().flatten()
    };
    let (linea, page) = (order(linea), page.and_then(order));
    json!(match (linea, page) {
        (Some(one), Some(other)) => if one < other { "linea" } else { "page" },
        (Some(_), None) => "linea",
        (None, Some(_)) => "page",
        (None, None) => "other",
    })
}

#[cfg(target_os = "linux")]
pub fn keyboard(_window: &Window, linea: &Webview, page: &Webview) -> Value {
    use gtk::prelude::WidgetExt;
    let focused = |webview: &Webview| {
        let (tx, rx) = mpsc::channel();
        let _ = webview.with_webview(move |webview| drop(tx.send(webview.inner().is_focus())));
        rx.recv_timeout(WAIT).unwrap_or(false)
    };
    json!(if focused(linea) { "linea" } else if focused(page) { "page" } else { "other" })
}

/// Seconds of processor so far of all this process started, and of the display's server and compositor.
#[cfg(target_os = "linux")]
pub fn processor(_window: &Window, _linea: &Webview, _page: &Webview) -> Value {
    let read = |path: String| std::fs::read_to_string(path).unwrap_or_default();
    let mut all = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let stat = read(format!("/proc/{pid}/stat"));
        let rest: Vec<String> = stat.rsplit(')').next().unwrap_or("").split_whitespace().map(str::to_string).collect();
        let field = |n: usize| rest.get(n).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        all.push((pid, field(1) as u32, (field(11) + field(12)) as f64 / 100.0, read(format!("/proc/{pid}/comm")).trim().to_string()));
    }
    let mut own = vec![std::process::id()];
    let mut n = 0;
    while n < own.len() {
        own.extend(all.iter().filter(|(_, parent, _, name)| *parent == own[n] && name != "ffmpeg").map(|(pid, ..)| *pid).collect::<Vec<_>>());
        n += 1;
    }
    let mut said = serde_json::Map::new();
    for (pid, _, s, name) in all.iter().filter(|(pid, _, _, name)| own.contains(pid) || ["Xvfb", "picom"].contains(&name.as_str())) {
        // The two pages' processes have one name.
        let mut key = name.clone();
        while said.contains_key(&key) {
            key = format!("{key}'");
        }
        let _ = pid;
        said.insert(key, json!(s));
    }
    Value::Object(said)
}

/// GTK's own frames: how many it drew, and for how long the app's thread was at them.
#[cfg(target_os = "linux")]
pub mod frames {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Instant;

    use gtk::prelude::WidgetExt;

    pub static COUNT: AtomicU64 = AtomicU64::new(0);
    pub static MICROS: AtomicU64 = AtomicU64::new(0);

    pub fn watch(window: &tauri::Window) {
        let Some(clock) = window.gtk_window().ok().and_then(|window| window.frame_clock()) else { return eprintln!("no frame clock") };
        let began = Rc::new(Cell::new(Instant::now()));
        let start = began.clone();
        clock.connect_before_paint(move |_| start.set(Instant::now()));
        clock.connect_after_paint(move |_| {
            COUNT.fetch_add(1, Ordering::Relaxed);
            MICROS.fetch_add(began.get().elapsed().as_micros() as u64, Ordering::Relaxed);
        });
    }
}
