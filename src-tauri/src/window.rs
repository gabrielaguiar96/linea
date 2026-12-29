//! The floating window's life: closing hides it where a tray brings it back or quits, and quits Linea where there is none
//! ([`close_window`]). The menus of the app, the tray's and Home's, are here too. Hiding and showing go through the player's
//! window paths (`player::window`), so the player always knows.
use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent, Wry};

use crate::app_state::AppContext;
use crate::app_exit::quit;
use crate::aux_settings::{set_aux, AuxChange};
use crate::bridge::preference::Preferences;
use crate::player::window::{hide_main, toggle_main};
use crate::update::{self, ExitReason, Status, UpdateState};

/// A test run nobody sees, on a Mac someone is using (`control::background`): the window takes no focus, the
/// menu bar gets no icon. Never in a release.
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
    pub open: &'static str,
    pub strip: &'static str,
    pub romanize: &'static str,
    pub sign_out: &'static str,
    pub logs: &'static str,
    pub quit: &'static str,
    pub check_updates: &'static str,
    pub restart: &'static str,
    /// Around the version: ready, and only told.
    ready: (&'static str, &'static str),
    available: (&'static str, &'static str),
}

/// What the tray says of a new version.
#[derive(Debug, PartialEq, Eq)]
enum UpdateLine {
    /// It waits for the app to end; "Restart now" is under it.
    Ready(String),
    /// Its page opens by it.
    Available(String),
}

fn update_line(labels: &TrayLabels, status: &Status) -> Option<UpdateLine> {
    let around = |(before, after): (&str, &str), version: &str| format!("{before}{version}{after}");
    match status {
        Status::Ready { version } => Some(UpdateLine::Ready(around(labels.ready, version))),
        Status::Available { version, .. } => Some(UpdateLine::Available(around(labels.available, version))),
        _ => None,
    }
}

pub fn tray_labels(locale: Option<&str>) -> TrayLabels {
    if locale.is_some_and(|l| l.to_lowercase().starts_with("pt")) {
        TrayLabels { toggle: "Mostrar/Esconder letra", open: "Abrir o Linea", strip: "Letra no vídeo do navegador", romanize: "Pronúncia embaixo da letra", sign_out: "Desconectar do YouTube Music", logs: "Abrir a pasta do registro de erros", quit: "Sair do Linea",
            check_updates: "Procurar atualizações automaticamente",
            restart: "Reiniciar agora",
            ready: ("Linea ", " pronto: entra quando você sair"),
            available: ("Linea ", " disponível: ver novidades"),
        }
    } else {
        TrayLabels { toggle: "Show/Hide lyrics", open: "Open Linea", strip: "Lyrics on the browser's video", romanize: "Pronunciation under the lyrics", sign_out: "Disconnect from YouTube Music", logs: "Open the error log folder", quit: "Quit Linea",
            check_updates: "Check for updates automatically",
            restart: "Restart now",
            ready: ("Linea ", " is ready: it goes in when you quit"),
            available: ("Linea ", " is available: see what's new"),
        }
    }
}

/// The tray's "Open Linea": opens its own player. The player's `Show` reaches `show_main`, which tells the
/// ticker and the player the window is back (`note_reopened`).
fn open_linea(app: &AppHandle) {
    if let Some(context) = app.try_state::<AppContext>() {
        context.player.show();
    }
}

/// The tray's way out of the account, there to press while somebody is signed in.
struct SignOut(MenuItem<Wry>);

/// Whether somebody is signed in to YouTube Music, for the tray.
pub fn tray_account(app: &AppHandle, signed_in: bool) {
    if let Some(item) = app.try_state::<SignOut>() {
        let _ = item.0.set_enabled(signed_in);
    }
}

/// The tray's switch for the lyrics on the browser's video, which the extension's page changes too.
struct OnVideo(CheckMenuItem<Wry>);

/// What the person wants of it, for the tray.
pub fn tray_strip(app: &AppHandle, wanted: bool) {
    if let Some(item) = app.try_state::<OnVideo>() {
        let _ = item.0.set_checked(wanted);
    }
}

/// Pressed there: the app's own word goes over whatever the system made of the item's mark.
fn turn_strip(app: &AppHandle) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    let attach_to_video = !context.bridge.preferences.get().attach_to_video;
    context.bridge.prefer(Preferences { attach_to_video });
    tray_strip(app, attach_to_video);
}

/// The tray's switch for how the lyrics read, under them.
struct Romanize(CheckMenuItem<Wry>);

pub fn tray_romanize(app: &AppHandle, wanted: bool) {
    if let Some(item) = app.try_state::<Romanize>() {
        let _ = item.0.set_checked(wanted);
    }
}

/// Pressed there, as [`turn_strip`].
fn turn_romanize(app: &AppHandle) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    set_aux(app, AuxChange { romanize: Some(!context.aux.get().romanize) });
}

/// The tray's "Check for updates automatically".
struct Checks(CheckMenuItem<Wry>);

/// Pressed there, as [`turn_strip`].
fn turn_checks(app: &AppHandle) {
    let wanted = !crate::settings::get_settings().check_updates;
    update::set_wanted(app, wanted);
    if let Some(item) = app.try_state::<Checks>() {
        let _ = item.0.set_checked(wanted);
    }
}

/// An item pressed, in the tray's menu or in Home's: the one place that says what each does.
fn press(app: &AppHandle, item: &str) {
    match item {
        "toggle" => toggle_main(app),
        "open" => open_linea(app),
        "strip" => turn_strip(app),
        "romanize" => turn_romanize(app),
        "sign-out" => crate::ytmusic::account::music_sign_out(app.clone()),
        "check-updates" => turn_checks(app),
        "logs" => crate::log_file::open_folder(app),
        "update-restart" => quit(app, ExitReason::RestartNow),
        "update-available" => update::update_open_release(app.clone()),
        "quit" => quit(app, ExitReason::Quit),
        _ => {}
    }
}

/// Whether the desktop shows Linea's tray icon. Asked anew each time, as on GNOME it is an extension that comes and goes; and
/// never on the main thread, as the answer may take half a second.
#[cfg(target_os = "linux")]
use linea_media::tray_shown;
#[cfg(not(target_os = "linux"))]
fn tray_shown() -> bool {
    true
}

/// What only the tray has, and Home's menu says where there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMenu {
    romanize: bool,
    /// `None`: this build looks for no version.
    check_updates: Option<bool>,
}

/// `None`: the tray has it all.
#[tauri::command]
pub async fn app_menu(app: AppHandle) -> Option<AppMenu> {
    let asked = tauri::async_runtime::spawn_blocking(move || {
        if tray_shown() {
            return None;
        }
        let romanize = app.try_state::<AppContext>()?.aux.get().romanize;
        Some(AppMenu { romanize, check_updates: update::looks(&app).then(|| crate::settings::get_settings().check_updates) })
    });
    asked.await.ok().flatten()
}

/// An item of Home's menu, by the tray's name for it.
#[tauri::command]
pub fn app_menu_press(app: AppHandle, item: String) {
    press(&app, &item);
}

/// The tray's lines of a new version, in the menu only while there is something to say.
struct UpdateItems {
    menu: Menu<Wry>,
    labels: TrayLabels,
    /// The one after them.
    before: MenuItem<Wry>,
    ready: MenuItem<Wry>,
    restart: MenuItem<Wry>,
    available: MenuItem<Wry>,
}

impl UpdateItems {
    fn show(&self, status: &Status) -> tauri::Result<()> {
        for item in [&self.ready, &self.restart, &self.available] {
            if self.menu.get(item.id()).is_some() {
                self.menu.remove(item)?;
            }
        }
        let (items, text): (&[&MenuItem<Wry>], _) = match update_line(&self.labels, status) {
            Some(UpdateLine::Ready(text)) => (&[&self.ready, &self.restart], text),
            Some(UpdateLine::Available(text)) => (&[&self.available], text),
            None => return Ok(()),
        };
        items[0].set_text(text)?;
        let at = self.menu.items()?.iter().position(|item| item.id() == self.before.id()).unwrap_or(0);
        items.iter().enumerate().try_for_each(|(i, item)| self.menu.insert(*item, at + i))
    }
}

pub fn tray_update(app: &AppHandle, state: &UpdateState) {
    if let Some(items) = app.try_state::<UpdateItems>() {
        if let Err(error) = items.show(&state.status) {
            tracing::warn!(%error, "the tray does not say of the new version");
        }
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
        let open_item = MenuItem::with_id(app, "open", labels.open, true, None::<&str>)?;
        let signed_in = app.try_state::<AppContext>().is_some_and(|context| context.home.state().signed_in);
        let sign_out_item = MenuItem::with_id(app, "sign-out", labels.sign_out, signed_in, None::<&str>)?;
        let wanted = app.try_state::<AppContext>().is_none_or(|context| context.bridge.preferences.get().attach_to_video);
        let strip_item = CheckMenuItem::with_id(app, "strip", labels.strip, true, wanted, None::<&str>)?;
        let romanize = app.try_state::<AppContext>().is_none_or(|context| context.aux.get().romanize);
        let romanize_item = CheckMenuItem::with_id(app, "romanize", labels.romanize, true, romanize, None::<&str>)?;
        let logs_item = MenuItem::with_id(app, "logs", labels.logs, true, None::<&str>)?;
        let quit_item = MenuItem::with_id(app, "quit", labels.quit, true, None::<&str>)?;
        // What opens it, its settings, the account, and the app itself.
        let line = || PredefinedMenuItem::separator(app);
        let menu = Menu::with_items(app, &[&toggle_item, &open_item, &line()?, &romanize_item, &strip_item, &line()?, &sign_out_item, &line()?, &logs_item, &quit_item])?;
        app.manage(SignOut(sign_out_item));
        app.manage(OnVideo(strip_item));
        app.manage(Romanize(romanize_item));
        let checks_item = CheckMenuItem::with_id(app, "check-updates", labels.check_updates, true, crate::settings::get_settings().check_updates, None::<&str>)?;
        if update::looks(app) {
            menu.insert(&checks_item, 5)?; // the last of the settings
            app.manage(Checks(checks_item));
            let line = |id: &str, text: &str, enabled| MenuItem::with_id(app, id, text, enabled, None::<&str>);
            app.manage(UpdateItems {
                menu: menu.clone(),
                labels,
                before: quit_item,
                ready: line("update-ready", "", false)?,
                restart: line("update-restart", labels.restart, true)?,
                available: line("update-available", "", true)?,
            });
        }
        let mut tray = TrayIconBuilder::with_id("linea").menu(&menu).tooltip("Linea").on_menu_event(|app, event| press(app, event.id.as_ref()));
        // The menu bar paints a shape in its own color; the other systems' trays show the app's icon.
        #[cfg(target_os = "macos")]
        {
            tray = tray.icon_templated(tauri::include_image!("icons/menu-bar.png"));
        }
        #[cfg(not(target_os = "macos"))]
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

/// The window's X, the page's button and the system's own way to close it. It hides, by the same path as the tray (the
/// player stops first), and the tray, or the Dock's icon on the Mac, shows it again. With no tray it quits: hidden, Linea
/// plays nothing and shows nothing, and would stay there with no way to end it, nor to put in a version that waits for that.
#[tauri::command]
pub fn close_window(app: AppHandle) {
    hide_main(&app);
    if cfg!(target_os = "linux") {
        tauri::async_runtime::spawn_blocking(move || {
            if !tray_shown() {
                quit(&app, ExitReason::Quit);
            }
        });
    }
}

pub fn hide_on_close(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        if window.label() == "main" {
            close_window(window.app_handle().clone());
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
        assert_eq!((tray_labels(Some("pt-BR")).sign_out, tray_labels(None).sign_out), ("Desconectar do YouTube Music", "Disconnect from YouTube Music"));
        assert_eq!((tray_labels(Some("pt-BR")).strip, tray_labels(None).strip), ("Letra no vídeo do navegador", "Lyrics on the browser's video"));
        assert_eq!((tray_labels(Some("pt-BR")).romanize, tray_labels(None).romanize), ("Pronúncia embaixo da letra", "Pronunciation under the lyrics"));
        assert_eq!((tray_labels(Some("pt-BR")).open, tray_labels(Some("en-US")).open), ("Abrir o Linea", "Open Linea"));
        assert_eq!((tray_labels(Some("pt-BR")).check_updates, tray_labels(None).check_updates), ("Procurar atualizações automaticamente", "Check for updates automatically"));
        assert_eq!((tray_labels(Some("pt-BR")).logs, tray_labels(None).logs), ("Abrir a pasta do registro de erros", "Open the error log folder"));
        assert_eq!((tray_labels(Some("pt-BR")).restart, tray_labels(None).restart), ("Reiniciar agora", "Restart now"));
    }

    #[test]
    fn tray_says_only_a_version_that_is_there() {
        let line = |locale, status: Status| update_line(&tray_labels(locale), &status);
        let version = || "0.0.2".to_string();
        assert_eq!(line(Some("pt-BR"), Status::Ready { version: version() }), Some(UpdateLine::Ready("Linea 0.0.2 pronto: entra quando você sair".into())));
        assert_eq!(line(None, Status::Ready { version: version() }), Some(UpdateLine::Ready("Linea 0.0.2 is ready: it goes in when you quit".into())));
        let available = || Status::Available { version: version(), notes: None, url: String::new() };
        assert_eq!(line(Some("pt-BR"), available()), Some(UpdateLine::Available("Linea 0.0.2 disponível: ver novidades".into())));
        assert_eq!(line(None, available()), Some(UpdateLine::Available("Linea 0.0.2 is available: see what's new".into())));
        for quiet in [Status::Idle, Status::Checking, Status::UpToDate, Status::Downloading { version: version(), percent: Some(3) }] {
            assert_eq!(line(None, quiet), None);
        }
    }
}
