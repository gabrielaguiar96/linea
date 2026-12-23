//! What each system's own API is needed for: round corners on a webview, who is under a point, and
//! the memory of the page's processes.
use serde_json::{json, Value};
use tauri::{Webview, Window};

/// Out of sight on a Mac someone is using (`LINEA_BACKGROUND=1`), after `src-tauri/src/control/background.rs`
/// of the redesign: the probe can never be the active app, takes no click, and its window is one of
/// - `Clear`: fully transparent (`LINEA_PROBE_STAGE=clear`, the default);
/// - `Under`: opaque, at a level below the wallpaper's own (`LINEA_PROBE_STAGE=under`): the screen never
///   shows it, whatever the person moves, and a recording of the window alone still sees it.
#[cfg(target_os = "macos")]
pub mod stage {
    use std::ptr::NonNull;

    use objc2::{msg_send, runtime::AnyObject, sel};
    use objc2_app_kit::{NSApplication, NSApplicationDidUpdateNotification, NSWindow, NSWindowOcclusionState};
    use objc2_foundation::{MainThreadMarker, NSNotification, NSNotificationCenter};
    use serde_json::{json, Value};
    use tauri::{App, Webview, Window};

    /// Under everything the system draws behind the windows: the lowest of those was at -2147483626.
    const UNDER: isize = -2_147_483_630;

    #[derive(Clone, Copy, PartialEq)]
    pub enum Stage {
        Clear,
        Under,
    }

    pub fn on() -> Option<Stage> {
        if std::env::var("LINEA_BACKGROUND").as_deref() != Ok("1") {
            return None;
        }
        match std::env::var("LINEA_PROBE_STAGE").as_deref() {
            Ok("under") => Some(Stage::Under),
            Err(_) | Ok("clear") => Some(Stage::Clear),
            Ok(other) => {
                eprintln!("LINEA_PROBE_STAGE is clear or under (got {other})");
                std::process::exit(2);
            }
        }
    }

    fn settle(window: &NSWindow, stage: Stage) {
        if !window.ignoresMouseEvents() {
            window.setIgnoresMouseEvents(true);
        }
        match stage {
            Stage::Clear if window.alphaValue() != 0.0 => window.setAlphaValue(0.0),
            Stage::Under if window.level() != UNDER => window.setLevel(UNDER),
            _ => {}
        }
    }

    /// Before AppKit finishes launching the app. Any window AppKit opens by itself is settled too.
    pub fn prepare(app: &mut App) {
        let Some(stage) = on() else { return };
        app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
        let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
            let Some(main_thread) = MainThreadMarker::new() else { return };
            for window in NSApplication::sharedApplication(main_thread).windows() {
                settle(&window, stage);
            }
        });
        // SAFETY: AppKit's own name, and the block takes the notification it is given; it lives as long as the app.
        let observer = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(NSApplicationDidUpdateNotification), None, None, &block) };
        std::mem::forget(observer);
    }

    /// The window settled first, and only then on screen. On the main thread.
    pub fn show(window: &Window) -> tauri::Result<()> {
        let Some(stage) = on() else { return Ok(()) };
        // SAFETY: `window`'s own NSWindow, alive as long as it; `setup` runs on the main thread.
        settle(unsafe { &*window.ns_window()?.cast::<NSWindow>() }, stage);
        window.show()
    }

    /// WebKit stops drawing a covered window. Only for the recordings: it draws as in one that is seen.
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

    /// What the system says of the window.
    pub fn state(window: &Window) -> Value {
        let (tx, rx) = std::sync::mpsc::channel();
        let own = window.clone();
        let _ = window.run_on_main_thread(move || {
            let Ok(pointer) = own.ns_window() else { return };
            // SAFETY: the window's own NSWindow, alive, on the main thread.
            let window = unsafe { &*pointer.cast::<NSWindow>() };
            let _ = tx.send(json!({ "onScreen": window.isVisible(), "seen": window.occlusionState().contains(NSWindowOcclusionState::Visible), "alpha": window.alphaValue(), "level": window.level(), "key": window.isKeyWindow() }));
        });
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(Value::Null)
    }
}

/// Rounds a webview by `radius` px, all corners or only the two at the bottom; 0 undoes it.
#[cfg(target_os = "macos")]
pub fn round(webview: &Webview, radius: f64, bottom: bool) {
    use objc2::{msg_send, runtime::AnyObject};
    let _ = webview.with_webview(move |webview| {
        let view = webview.inner().cast::<AnyObject>();
        // SAFETY: `inner` is this webview's WKWebView, alive on the main thread, where this runs.
        unsafe {
            let _: () = msg_send![view, setWantsLayer: true];
            let layer: *mut AnyObject = msg_send![view, layer];
            let _: () = msg_send![layer, setCornerRadius: radius];
            // Bottom: the layer of a flipped view has y down, so its MaxY corners (4 | 8) are the bottom.
            let flipped: bool = msg_send![view, isFlipped];
            let corners: usize = if !bottom { 15 } else if flipped { 12 } else { 3 };
            let _: () = msg_send![layer, setMaskedCorners: corners];
            let _: () = msg_send![layer, setMasksToBounds: radius > 0.0];
        }
    });
}

/// Only this webview draws without acceleration: accelerated, WebKitGTK 2.52 shows a frame of the song
/// before when the page comes into the window, and draws the video up to 27 px low while the window
/// changes size (both measured).
#[cfg(target_os = "linux")]
pub fn soft(webview: &Webview) {
    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
    let _ = webview.with_webview(|webview| {
        if let Some(settings) = WebViewExt::settings(&webview.inner()) {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    });
}

/// WebKitGTK clears a transparent webview's place before it draws (an alpha of 0 in the window: the
/// desktop shows, not the webview under it), so it draws on a surface of its own, painted over what is
/// there (a cairo group is not enough: WebKit's accelerated path draws it 50 px off); the round corners
/// are a clip on the window's context. GTK restores the cairo context after every `draw` handler, so a clip set in one never reaches WebKit's
/// own: this handler clips, calls the widget class's `draw` itself, and stops there.
#[cfg(target_os = "linux")]
pub fn round(webview: &Webview, radius: f64, bottom: bool) {
    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;
    const KEY: &str = "linea-round";
    let _ = webview.with_webview(move |webview| {
        let view = webview.inner();
        // SAFETY: the key is only ever set here, with this type.
        let known = unsafe { view.data::<(f64, bool)>(KEY).is_some() };
        unsafe { view.set_data(KEY, (radius, bottom)) };
        if !known {
            view.connect_draw(|view, cr| {
                let Some((r, bottom)) = (unsafe { view.data::<(f64, bool)>(KEY).map(|p| *p.as_ref()) }) else { return gtk::glib::Propagation::Proceed };
                let (w, h) = (f64::from(view.allocated_width()), f64::from(view.allocated_height()));
                let quarter = std::f64::consts::FRAC_PI_2;
                let top = if bottom { 0.0 } else { r };
                if r > 0.0 {
                    cr.new_path();
                    cr.arc(w - top, top, top, -quarter, 0.0);
                    cr.arc(w - r, h - r, r, 0.0, quarter);
                    cr.arc(r, h - r, r, quarter, 2.0 * quarter);
                    cr.arc(top, top, top, 2.0 * quarter, 3.0 * quarter);
                    cr.close_path();
                    cr.clip();
                }
                let scale = view.scale_factor();
                let Ok(own) = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, view.allocated_width() * scale, view.allocated_height() * scale) else { return gtk::glib::Propagation::Proceed };
                own.set_device_scale(f64::from(scale), f64::from(scale));
                let Ok(inner) = gtk::cairo::Context::new(&own) else { return gtk::glib::Propagation::Proceed };
                let widget: &gtk::Widget = view.upcast_ref();
                let raw: *mut gtk::ffi::GtkWidget = widget.to_glib_none().0;
                // SAFETY: a live GtkWidget's class pointer is a GtkWidgetClass; its `draw` is what GTK
                // itself calls after the handlers.
                unsafe {
                    let class = (*raw.cast::<gtk::glib::gobject_ffi::GTypeInstance>()).g_class.cast::<gtk::ffi::GtkWidgetClass>();
                    if let Some(draw) = (*class).draw {
                        draw(raw, inner.to_raw_none());
                    }
                }
                drop(inner);
                own.flush();
                if cr.set_source_surface(&own, 0.0, 0.0).is_ok() {
                    let _ = cr.paint();
                }
                gtk::glib::Propagation::Stop
            });
        }
        view.queue_draw();
    });
}

/// A window region on the webview's own child window (no smooth edge: a region is whole pixels).
#[cfg(windows)]
pub fn round(webview: &Webview, radius: f64, bottom: bool) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, SetWindowRgn, RGN_OR};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let _ = webview.with_webview(move |webview| unsafe {
        let mut hwnd = HWND::default();
        if webview.controller().ParentWindow(&mut hwnd).is_err() {
            return;
        }
        let mut size = RECT::default();
        let _ = GetClientRect(hwnd, &mut size);
        if radius <= 0.0 {
            let _ = SetWindowRgn(hwnd, None, true);
            return;
        }
        let d = (radius * 2.0) as i32;
        let region = CreateRoundRectRgn(0, 0, size.right + 1, size.bottom + 1, d, d);
        if bottom {
            let top = CreateRectRgn(0, 0, size.right, size.bottom - d);
            CombineRgn(Some(region), Some(region), Some(top), RGN_OR);
        }
        let _ = SetWindowRgn(hwnd, Some(region), true);
    });
}

/// Which webview the system gives a point of the window to: "linea", "page" or "other".
#[cfg(target_os = "macos")]
pub fn under(_window: &Window, shell: &Webview, page: &Webview, at: (f64, f64)) -> Value {
    use objc2::{msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    let (tx, rx) = std::sync::mpsc::channel();
    let (sent, other) = (std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)), std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let one = sent.clone();
    let _ = shell.with_webview(move |w| one.store(w.inner() as usize, std::sync::atomic::Ordering::SeqCst));
    let two = other.clone();
    let _ = page.with_webview(move |w| {
        let mine = w.inner() as usize;
        two.store(mine, std::sync::atomic::Ordering::SeqCst);
        // SAFETY: the views are alive on the main thread, where this runs; the walk stops at nil.
        let found = unsafe {
            let window: *mut AnyObject = msg_send![mine as *mut AnyObject, window];
            let content: *mut AnyObject = msg_send![window, contentView];
            let frame: NSRect = msg_send![content, frame];
            let mut view: *mut AnyObject = msg_send![content, hitTest: NSPoint::new(at.0, frame.size.height - at.1)];
            let shell = sent.load(std::sync::atomic::Ordering::SeqCst);
            loop {
                if view.is_null() {
                    break "other";
                }
                if view as usize == shell {
                    break "linea";
                }
                if view as usize == mine {
                    break "page";
                }
                view = msg_send![view, superview];
            }
        };
        let _ = tx.send(found);
    });
    drop(other);
    json!(rx.recv_timeout(std::time::Duration::from_secs(5)).ok())
}

#[cfg(windows)]
pub fn under(window: &Window, shell: &Webview, page: &Webview, at: (f64, f64)) -> Value {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::{IsChild, WindowFromPoint};
    let hwnd = |webview: &Webview| {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = webview.with_webview(move |w| unsafe {
            let mut hwnd = HWND::default();
            let _ = w.controller().ParentWindow(&mut hwnd);
            let _ = tx.send(hwnd.0 as isize);
        });
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(0)
    };
    let (shell, page) = (hwnd(shell), hwnd(page));
    let origin = window.inner_position().unwrap_or_default();
    let scale = window.scale_factor().unwrap_or(1.0);
    let found = unsafe { WindowFromPoint(POINT { x: origin.x + (at.0 * scale) as i32, y: origin.y + (at.1 * scale) as i32 }) };
    let within = |of: isize| found.0 as isize == of || unsafe { IsChild(HWND(of as _), found) }.as_bool();
    json!(if within(page) { "page" } else if within(shell) { "linea" } else { "other" })
}

/// GTK: the topmost child of the window's container whose place holds the point.
#[cfg(target_os = "linux")]
pub fn under(_window: &Window, shell: &Webview, page: &Webview, at: (f64, f64)) -> Value {
    use gtk::prelude::*;
    let place = |webview: &Webview| {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = webview.with_webview(move |w| {
            let a = w.inner().allocation();
            let _ = tx.send((f64::from(a.x()), f64::from(a.y()), f64::from(a.width()), f64::from(a.height())));
        });
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or_default()
    };
    let holds = |(x, y, w, h): (f64, f64, f64, f64)| at.0 >= x && at.1 >= y && at.0 < x + w && at.1 < y + h;
    json!(if holds(place(page)) { "page" } else if holds(place(shell)) { "linea" } else { "other" })
}

/// The memory of the webviews' processes, in MB: each one, and the sum. Linux: PSS of every process
/// this one started. Windows: private working set of the same. macOS: the footprint of the page's own
/// WebContent and of the shared GPU process, whose ids WebKit gives (they are not our children).
#[cfg(target_os = "linux")]
pub fn memory(_page: Option<&Webview>) -> Value {
    let read = |path: String| std::fs::read_to_string(path).unwrap_or_default();
    let mut parents = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let stat = read(format!("/proc/{pid}/stat"));
        let parent = stat.rsplit(')').next().and_then(|rest| rest.split_whitespace().nth(1)).and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
        parents.push((pid, parent));
    }
    let mut own = vec![std::process::id()];
    let mut n = 0;
    while n < own.len() {
        own.extend(parents.iter().filter(|(_, parent)| *parent == own[n]).map(|(pid, _)| *pid).collect::<Vec<_>>());
        n += 1;
    }
    let each: Vec<Value> = own
        .iter()
        .map(|pid| {
            let pss = read(format!("/proc/{pid}/smaps_rollup")).lines().find(|l| l.starts_with("Pss:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) / 1024;
            json!({ "name": read(format!("/proc/{pid}/comm")).trim(), "mb": pss })
        })
        .collect();
    let load = read("/proc/loadavg".into());
    json!({ "sumMb": each.iter().filter_map(|e| e["mb"].as_u64()).sum::<u64>(), "each": each, "load": load.split_whitespace().next() })
}

#[cfg(windows)]
pub fn memory(_page: Option<&Webview>) -> Value {
    let script = format!(
        "$all = Get-CimInstance Win32_Process; $own = @({}); for ($i = 0; $i -lt $own.Count; $i++) {{ $own += @($all | Where-Object {{ $_.ParentProcessId -eq $own[$i] -and $_.Name -ne 'powershell.exe' -and $_.ProcessId -notin $own }} | ForEach-Object {{ $_.ProcessId }}) }}; $m = @{{}}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object {{ $m[[int]$_.IDProcess] = $_.WorkingSetPrivate }}; ConvertTo-Json -Compress @($all | Where-Object {{ $_.ProcessId -in $own }} | ForEach-Object {{ @{{ name = $_.Name + ' ' + [regex]::Match($_.CommandLine, '--type=[a-z-]+').Value; mb = [math]::Round($m[[int]$_.ProcessId] / 1MB) }} }})",
        std::process::id()
    );
    let answer = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let each: Value = serde_json::from_str(answer.trim()).unwrap_or(json!([]));
    let sum: f64 = each.as_array().into_iter().flatten().filter_map(|e| e["mb"].as_f64()).sum();
    json!({ "sumMb": sum, "each": each })
}

#[cfg(target_os = "macos")]
pub fn memory(page: Option<&Webview>) -> Value {
    use objc2::{msg_send, runtime::AnyObject, sel};
    let mut pids = vec![("app", std::process::id() as i32)];
    if let Some(page) = page {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = page.with_webview(move |webview| {
            let view = webview.inner().cast::<AnyObject>();
            // SAFETY: the view is alive on the main thread, where this runs; each private getter is
            // asked for only when the view has it, and answers a pid_t.
            let (web, gpu): (i32, i32) = unsafe {
                let has: bool = msg_send![view, respondsToSelector: sel!(_webProcessIdentifier)];
                let web = if has { msg_send![view, _webProcessIdentifier] } else { 0 };
                let has: bool = msg_send![view, respondsToSelector: sel!(_gpuProcessIdentifier)];
                let gpu = if has { msg_send![view, _gpuProcessIdentifier] } else { 0 };
                (web, gpu)
            };
            let _ = tx.send((web, gpu));
        });
        let (web, gpu) = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or((0, 0));
        pids.extend([("page", web), ("gpu", gpu)]);
    }
    let each: Vec<Value> = pids.iter().filter(|(_, pid)| *pid > 0).map(|(name, pid)| json!({ "name": name, "mb": footprint(*pid) })).collect();
    json!({ "sumMb": each.iter().filter_map(|e| e["mb"].as_u64()).sum::<u64>(), "each": each })
}

/// `ri_phys_footprint` of a process of the same person: what Activity Monitor calls its memory.
#[cfg(target_os = "macos")]
fn footprint(pid: i32) -> u64 {
    extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    // rusage_info_v0: a 16-byte uuid, then u64 fields; ri_phys_footprint is the 8th of them.
    let mut info = [0u64; 64];
    // SAFETY: the buffer is larger than rusage_info_v0 (96 bytes), which flavor 0 fills.
    if unsafe { proc_pid_rusage(pid, 0, info.as_mut_ptr()) } != 0 {
        return 0;
    }
    info[2 + 7] / 1024 / 1024
}
