//! The floating window's life: closing hides it (the tray brings it back or quits), so a lyric
//! window never vanishes for good without a way back.
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};

/// The tray labels for a system locale: Portuguese of any region reads pt-BR, else English.
pub fn tray_labels(locale: Option<&str>) -> (&'static str, &'static str) {
    if locale.is_some_and(|l| l.to_lowercase().starts_with("pt")) {
        ("Mostrar/Esconder letra", "Sair do Linea")
    } else {
        ("Show/Hide lyrics", "Quit Linea")
    }
}

fn toggle(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

/// The tray icon. A desktop without a tray (a bare virtual display) just runs without one.
pub fn install_tray(app: &AppHandle) {
    let (toggle_label, quit_label) = tray_labels(sys_locale::get_locale().as_deref());
    let built = (|| -> tauri::Result<()> {
        let toggle_item = MenuItem::with_id(app, "toggle", toggle_label, true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;
        let mut tray = TrayIconBuilder::with_id("linea").menu(&menu).tooltip("Linea").on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle(app),
            "quit" => app.exit(0),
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

/// Closing the window hides it; the tray (or the dock icon on the Mac) shows it again.
pub fn hide_on_close(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let _ = window.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_speaks_the_system_language() {
        assert_eq!(tray_labels(Some("pt-BR")).1, "Sair do Linea");
        assert_eq!(tray_labels(Some("pt_PT")).1, "Sair do Linea");
        assert_eq!(tray_labels(Some("en-US")).1, "Quit Linea");
        assert_eq!(tray_labels(None).1, "Quit Linea");
    }
}
