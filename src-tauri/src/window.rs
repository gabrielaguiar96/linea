//! The floating window's life: closing hides it (the tray brings it back or quits), so a lyric
//! window never vanishes for good without a way back. Hiding and showing go through the player's
//! window paths (`player::window`), so the player always knows.
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};

use crate::app_state::AppContext;
use crate::player::window::{hide_main, quit, toggle_main};
use crate::player::{account, premium};

/// The tray's labels for a system locale: Portuguese of any region reads pt-BR, else English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLabels {
    pub toggle: &'static str,
    pub youtube: &'static str,
    /// Opens the YouTube sign-in window (shown while not signed in through Linea).
    pub sign_in: &'static str,
    /// Removes the YouTube session from the webview (shown while signed in through Linea).
    pub sign_out: &'static str,
    pub quit: &'static str,
}

pub fn tray_labels(locale: Option<&str>) -> TrayLabels {
    if locale.is_some_and(|l| l.to_lowercase().starts_with("pt")) {
        TrayLabels { toggle: "Mostrar/Esconder letra", youtube: "YouTube", sign_in: "Entrar no YouTube…", sign_out: "Sair da conta do YouTube", quit: "Sair do Linea" }
    } else {
        TrayLabels { toggle: "Show/Hide lyrics", youtube: "YouTube", sign_in: "Sign in to YouTube…", sign_out: "Sign out of YouTube", quit: "Quit Linea" }
    }
}

/// The tray's items, in order, by id and label: the account item is the one that applies, signing in
/// while not signed in through Linea, signing out while signed in.
pub fn tray_items(labels: &TrayLabels, signed_in: bool) -> [(&'static str, &'static str); 4] {
    let account = if signed_in { ("sign-out", labels.sign_out) } else { ("sign-in", labels.sign_in) };
    [("toggle", labels.toggle), ("youtube", labels.youtube), account, ("quit", labels.quit)]
}

/// The tray's "YouTube": opens the mode. The player's `Show` reaches `show_main`, which tells the
/// ticker and the player the window is back (`note_reopened`).
fn open_youtube(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        context.player.show();
    }
}

/// The tray's menu for the account state the mark says.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let labels = tray_labels(sys_locale::get_locale().as_deref());
    let items = tray_items(&labels, account::is_marked(&account::mark_path()))
        .into_iter()
        .map(|(id, label)| MenuItem::with_id(app, id, label, true, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items.iter().map(|item| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
    Menu::with_items(app, &refs)
}

/// The tray's menu again, after signing in or out (the account item changes). No tray: nothing to do.
pub fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("linea") else { return };
    if let Err(error) = tray_menu(app).and_then(|menu| tray.set_menu(Some(menu))) {
        tracing::warn!(%error, "the tray's menu not refreshed");
    }
}

/// The tray's item `id` was chosen: what each does, on the main thread (the menu's event). The control
/// build's `tray` route runs this same function there too. Nothing here blocks the main thread or
/// builds a webview on it (WebView2 deadlocks building one from an event handler): the sign-in window
/// and the sign-out run on their own threads (`player::premium`).
pub fn on_tray_item(app: &AppHandle, id: &str) {
    match id {
        "toggle" => toggle_main(app),
        "youtube" => open_youtube(app),
        "sign-in" => premium::open_sign_in(app),
        "sign-out" => premium::sign_out(app),
        "quit" => quit(app),
        _ => {}
    }
}

/// The tray icon. A desktop without a tray (a bare virtual display) just runs without one.
pub fn install_tray(app: &AppHandle) {
    let built = (|| -> tauri::Result<()> {
        let menu = tray_menu(app)?;
        let mut tray = TrayIconBuilder::with_id("linea").menu(&menu).tooltip("Linea").on_menu_event(|app, event| on_tray_item(app, event.id.as_ref()));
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
/// tray (or the dock icon on the Mac) shows it again. The YouTube sign-in window closes for good: the
/// tray opens a new one.
pub fn hide_on_close(window: &tauri::Window, event: &WindowEvent) {
    if window.label() == premium::SIGN_IN_LABEL {
        return;
    }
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
        assert_eq!(tray_labels(Some("pt-BR")).sign_in, "Entrar no YouTube…");
        assert_eq!(tray_labels(Some("pt-BR")).sign_out, "Sair da conta do YouTube");
        assert_eq!(tray_labels(Some("en-US")).sign_in, "Sign in to YouTube…");
        assert_eq!(tray_labels(Some("en-US")).sign_out, "Sign out of YouTube");
    }

    #[test]
    fn the_tray_offers_the_account_item_that_applies() {
        let labels = tray_labels(Some("pt-BR"));
        let ids = |signed_in| tray_items(&labels, signed_in).map(|(id, _)| id);
        assert_eq!(ids(false), ["toggle", "youtube", "sign-in", "quit"]);
        assert_eq!(ids(true), ["toggle", "youtube", "sign-out", "quit"]);
        assert_eq!(tray_items(&labels, true)[2].1, "Sair da conta do YouTube");
        assert_eq!(tray_items(&tray_labels(Some("en")), false)[2].1, "Sign in to YouTube…");
    }
}
