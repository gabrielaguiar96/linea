//! The floating window's life: closing hides it (the tray brings it back or quits), so a lyric
//! window never vanishes for good without a way back. Hiding and showing go through the player's
//! window paths (`player::window`), so the player always knows.
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};

use crate::app_state::AppContext;
use crate::player::window::{hide_main, quit, toggle_main};

/// A test run nobody sees, on a Mac someone is using (`control::background`): the window takes no focus, the
/// menu bar gets no icon and the mouse is not read. Never in a release.
pub fn out_of_sight() -> bool {
    #[cfg(all(feature = "control", target_os = "macos"))]
    return crate::control::background::on();
    #[cfg(not(all(feature = "control", target_os = "macos")))]
    false
}

/// The tray's labels for a system locale: Portuguese of any region reads pt-BR, else English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLabels {
    pub toggle: &'static str,
    pub youtube: &'static str,
    pub quit: &'static str,
}

pub fn tray_labels(locale: Option<&str>) -> TrayLabels {
    if locale.is_some_and(|l| l.to_lowercase().starts_with("pt")) {
        TrayLabels { toggle: "Mostrar/Esconder letra", youtube: "YouTube", quit: "Sair do Linea" }
    } else {
        TrayLabels { toggle: "Show/Hide lyrics", youtube: "YouTube", quit: "Quit Linea" }
    }
}

/// The tray's "YouTube": opens the mode. The player's `Show` reaches `show_main`, which tells the
/// ticker and the player the window is back (`note_reopened`).
fn open_youtube(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        context.player.show();
    }
}

/// The tray icon. A desktop without a tray (a bare virtual display) just runs without one.
pub fn install_tray(app: &AppHandle) {
    if out_of_sight() {
        return;
    }
    let labels = tray_labels(sys_locale::get_locale().as_deref());
    let built = (|| -> tauri::Result<()> {
        let toggle_item = MenuItem::with_id(app, "toggle", labels.toggle, true, None::<&str>)?;
        let youtube_item = MenuItem::with_id(app, "youtube", labels.youtube, true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", labels.quit, true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&toggle_item, &youtube_item, &quit_item])?;
        let mut tray = TrayIconBuilder::with_id("linea").menu(&menu).tooltip("Linea").on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_main(app),
            "youtube" => open_youtube(app),
            "quit" => quit(app),
            _ => {}
        });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
        Ok(())
    })();
    if let Err(error) = built {
        tracing::warn!(%error, "no tray icon");
    }
}

/// Closing the window hides it, through the same path as the tray (the player stops first); the
/// tray (or the dock icon on the Mac) shows it again.
pub fn hide_on_close(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        if window.label() == "main" {
            hide_main(window.app_handle());
        } else {
            let _ = window.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_speaks_the_system_language() {
        assert_eq!(tray_labels(Some("pt-BR")).quit, "Sair do Linea");
        assert_eq!(tray_labels(Some("pt_PT")).quit, "Sair do Linea");
        assert_eq!(tray_labels(Some("pt-BR")).toggle, "Mostrar/Esconder letra");
        assert_eq!(tray_labels(Some("en-US")).quit, "Quit Linea");
        assert_eq!(tray_labels(Some("en-US")).toggle, "Show/Hide lyrics");
        assert_eq!(tray_labels(None).quit, "Quit Linea");
        assert_eq!((tray_labels(Some("pt-BR")).youtube, tray_labels(Some("en-US")).youtube), ("YouTube", "YouTube"));
    }
}
