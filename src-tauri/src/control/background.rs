//! `LINEA_BACKGROUND=1`: the app out of sight, for the tests on a Mac someone is using (AGENTS.md, rule 4).
//! The control CLI drives the app over HTTP, so it needs no focus, no mouse and no window anyone sees: it
//! never becomes the active app, its windows are fully transparent and let every click through, it puts
//! nothing in the menu bar or the Dock, and nobody drags its border but `window --drag` (`crate::pointer`).
//! WebKit draws a window at alpha 0 as any other: the page stays `visible`, with its animation frames and
//! timers at the pace they have at any other alpha. A window hidden, minimized or off every screen would stop them.
use std::ptr::NonNull;
use std::sync::OnceLock;

use objc2_app_kit::{NSApplication, NSApplicationDidUpdateNotification, NSWindow};
use objc2_foundation::{MainThreadMarker, NSNotification, NSNotificationCenter};
use tauri::{App, Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

static ON: OnceLock<bool> = OnceLock::new();

/// `None` for a value that is neither `1` nor unset.
fn asked(value: Option<&str>) -> Option<bool> {
    match value {
        None => Some(false),
        Some("1") => Some(true),
        Some(_) => None,
    }
}

/// Before anything of the app. A value it does not know ends it: the person's screen is not the place to guess.
pub fn init() {
    let value = std::env::var("LINEA_BACKGROUND").ok();
    let Some(on) = asked(value.as_deref()) else {
        eprintln!("LINEA_BACKGROUND must be 1 or unset (got {})", value.unwrap_or_default());
        std::process::exit(2);
    };
    let _ = ON.set(on);
}

pub fn on() -> bool {
    ON.get().copied().unwrap_or(false)
}

/// Before the app runs, so before AppKit finishes launching it: `Prohibited` can never be the active app
/// (`Accessory` can). Any window AppKit opens by itself (a menu, a panel) goes transparent too.
pub fn prepare(app: &mut App) {
    if !on() {
        return;
    }
    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
    let block = block2::RcBlock::new(|_: NonNull<NSNotification>| {
        // AppKit posts it on the main thread, at the end of each turn of the event loop.
        let Some(main_thread) = MainThreadMarker::new() else { return };
        for window in NSApplication::sharedApplication(main_thread).windows() {
            clear(&window);
        }
    });
    // SAFETY: the name is AppKit's own, and the block takes the notification it is given. The observer is
    // never removed: it lives as long as the app.
    let observer = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(NSApplicationDidUpdateNotification), None, None, &block) };
    std::mem::forget(observer);
}

fn clear(window: &NSWindow) {
    if window.alphaValue() != 0.0 {
        window.setAlphaValue(0.0);
    }
    if !window.ignoresMouseEvents() {
        window.setIgnoresMouseEvents(true);
    }
}

/// `main` is made off screen, with no way to the keyboard's focus nor to the Dock.
pub fn unseen<'a, R: Runtime, M: Manager<R>>(builder: WebviewWindowBuilder<'a, R, M>) -> WebviewWindowBuilder<'a, R, M> {
    if !on() {
        return builder;
    }
    builder.visible(false).focused(false).focusable(false).minimizable(false)
}

/// `main` made transparent, and only then on screen. An error here ends the app's start, with nothing shown.
pub fn show(main: &WebviewWindow) -> tauri::Result<()> {
    if !on() {
        return Ok(());
    }
    // SAFETY: the pointer is `main`'s own NSWindow, alive as long as `main`; `setup` runs on the main thread.
    clear(unsafe { &*main.ns_window()?.cast::<NSWindow>() });
    main.show()
}

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn only_one_asks_for_the_background() {
        assert_eq!(asked(None), Some(false));
        assert_eq!(asked(Some("1")), Some(true));
        assert_eq!(asked(Some("")), None);
        assert_eq!(asked(Some("true")), None);
    }
}
