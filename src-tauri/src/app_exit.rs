//! How the app ends, whoever ends it: the player saves where it was, then a new version that waits takes the app's place
//! (`update`), then the process goes.
use tauri::{AppHandle, RunEvent};

use crate::player::window::before_exit;
use crate::update::{self, ExitReason};

/// The tray's "Quit" and "Restart now". On the main thread, whoever asks: the install waits for that one.
pub fn quit(app: &AppHandle, reason: ExitReason) {
    let ending = app.clone();
    let asked = app.run_on_main_thread(move || {
        prepare(|| before_exit(&ending), || update::end(&ending, reason));
        match reason {
            ExitReason::RestartNow => ending.request_restart(),
            ExitReason::Quit | ExitReason::SystemExit => ending.exit(0),
        }
    });
    if let Err(error) = asked {
        tracing::warn!(%error, "the app is already ending");
    }
}

/// The save first: on Windows the install ends the process itself.
fn prepare(save: impl FnOnce(), install: impl FnOnce()) {
    save();
    install();
}

/// Every way out passes here, [`quit`]'s too: both steps are done once, whoever comes first.
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    match event {
        RunEvent::ExitRequested { .. } => before_exit(app),
        RunEvent::Exit => prepare(|| before_exit(app), || update::end(app, ExitReason::SystemExit)),
        _ => {}
    }
}

/// `POST quit?as=system` (control builds): what Cmd-Q does. By the main queue, outside tao's callback: from inside it (where
/// `run_on_main_thread` runs what another thread asks) `terminate` would wait for the lock that callback holds.
#[cfg(all(feature = "control", target_os = "macos"))]
pub fn terminate() {
    dispatch2::DispatchQueue::main().exec_async(|| {
        if let Some(main) = objc2::MainThreadMarker::new() {
            objc2_app_kit::NSApplication::sharedApplication(main).terminate(None);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    #[test]
    fn quitting_with_a_pending_install_saves_the_player_first() {
        let order = RefCell::new(Vec::new());
        super::prepare(|| order.borrow_mut().push("save"), || order.borrow_mut().push("install"));
        assert_eq!(*order.borrow(), ["save", "install"]);
    }
}
