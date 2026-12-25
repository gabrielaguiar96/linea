//! The floating window's life: closing hides it (the tray brings it back or quits), so a lyric
//! window never vanishes for good without a way back. Hiding and showing go through the player's
//! window paths (`player::window`), so the player always knows.
use linea_core::lang::is_portuguese;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent, Wry};

use crate::app_state::AppContext;
use crate::app_exit::quit;
use crate::aux_settings::{set_aux, AuxChange, AuxSettings, TargetChoice};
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
    pub youtube: &'static str,
    pub strip: &'static str,
    pub romanize: &'static str,
    pub translate: &'static str,
    pub translate_to: &'static str,
    /// Under it: the system's language, Portuguese and English.
    pub targets: [&'static str; 3],
    pub sign_out: &'static str,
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
    if is_portuguese(locale) {
        TrayLabels { toggle: "Mostrar/Esconder letra", youtube: "YouTube", strip: "Letra no vídeo do navegador", romanize: "Romanização",
            translate: "Tradução", translate_to: "Traduzir para", targets: ["Idioma do sistema", "Português", "Inglês"],
            sign_out: "Sair do YouTube Music", quit: "Sair do Linea",
            check_updates: "Procurar atualizações automaticamente",
            restart: "Reiniciar agora",
            ready: ("Linea ", " pronto: entra quando você sair"),
            available: ("Linea ", " disponível: ver novidades"),
        }
    } else {
        TrayLabels { toggle: "Show/Hide lyrics", youtube: "YouTube", strip: "Lyrics on the browser's video", romanize: "Romanization",
            translate: "Translation", translate_to: "Translate to", targets: ["System language", "Portuguese", "English"],
            sign_out: "Sign out of YouTube Music", quit: "Quit Linea",
            check_updates: "Check for updates automatically",
            restart: "Restart now",
            ready: ("Linea ", " is ready: it goes in when you quit"),
            available: ("Linea ", " is available: see what's new"),
        }
    }
}

/// The tray's "YouTube": opens the mode. The player's `Show` reaches `show_main`, which tells the
/// ticker and the player the window is back (`note_reopened`).
fn open_youtube(app: &AppHandle) {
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

/// The tray's switches for what goes under the lyrics.
struct Aux {
    romanize: CheckMenuItem<Wry>,
    translate: CheckMenuItem<Wry>,
    translate_to: Submenu<Wry>,
    targets: Vec<(TargetChoice, CheckMenuItem<Wry>)>,
}

/// The languages under "Translate to", by their item's id.
const TARGETS: [(&str, TargetChoice); 3] = [("translate-system", TargetChoice::System), ("translate-pt", TargetChoice::Pt), ("translate-en", TargetChoice::En)];

impl Aux {
    fn new(app: &AppHandle, labels: &TrayLabels, settings: AuxSettings) -> tauri::Result<Self> {
        let check = |id: &str, text: &str| CheckMenuItem::with_id(app, id, text, true, false, None::<&str>);
        let targets = TARGETS.iter().zip(labels.targets).map(|((id, choice), text)| Ok((*choice, check(id, text)?))).collect::<tauri::Result<Vec<_>>>()?;
        let translate_to = Submenu::with_id(app, "translate-to", labels.translate_to, true)?;
        for (_, item) in &targets {
            translate_to.append(item)?;
        }
        let aux = Self { romanize: check("romanize", labels.romanize)?, translate: check("translate", labels.translate)?, translate_to, targets };
        aux.show(settings)?;
        Ok(aux)
    }

    fn show(&self, settings: AuxSettings) -> tauri::Result<()> {
        self.romanize.set_checked(settings.romanize)?;
        self.translate.set_checked(settings.translate)?;
        self.translate_to.set_enabled(settings.translate)?;
        let chosen = TargetChoice::of(settings.translation_target);
        self.targets.iter().try_for_each(|(choice, item)| item.set_checked(*choice == chosen))
    }
}

/// The person's choices, for the tray: they go over whatever the system made of the marks.
pub fn tray_aux(app: &AppHandle, settings: AuxSettings) {
    if let Some(items) = app.try_state::<Aux>() {
        if let Err(error) = items.show(settings) {
            tracing::warn!(%error, "the tray does not show what goes under the lyrics");
        }
    }
}

/// The change that a press on the item `id` asks for; `None`, it is none of theirs.
fn aux_change(id: &str, now: AuxSettings) -> Option<AuxChange> {
    match id {
        "romanize" => Some(AuxChange { romanize: Some(!now.romanize), ..Default::default() }),
        "translate" => Some(AuxChange { translate: Some(!now.translate), ..Default::default() }),
        _ => TARGETS.iter().find(|(target, _)| *target == id).map(|(_, choice)| AuxChange { target: Some(*choice), ..Default::default() }),
    }
}

fn turn_aux(app: &AppHandle, id: &str) {
    let Some(context) = app.try_state::<AppContext>() else { return };
    if let Some(change) = aux_change(id, context.aux.get()) {
        set_aux(app, change);
    }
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
        let youtube_item = MenuItem::with_id(app, "youtube", labels.youtube, true, None::<&str>)?;
        let signed_in = app.try_state::<AppContext>().is_some_and(|context| context.home.state().signed_in);
        let sign_out_item = MenuItem::with_id(app, "sign-out", labels.sign_out, signed_in, None::<&str>)?;
        let wanted = app.try_state::<AppContext>().is_none_or(|context| context.bridge.preferences.get().attach_to_video);
        let strip_item = CheckMenuItem::with_id(app, "strip", labels.strip, true, wanted, None::<&str>)?;
        let aux = Aux::new(app, &labels, app.try_state::<AppContext>().map(|context| context.aux.get()).unwrap_or_default())?;
        let quit_item = MenuItem::with_id(app, "quit", labels.quit, true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&toggle_item, &youtube_item, &aux.romanize, &aux.translate, &aux.translate_to, &strip_item, &sign_out_item, &quit_item])?;
        app.manage(SignOut(sign_out_item));
        app.manage(OnVideo(strip_item));
        app.manage(aux);
        let checks_item = CheckMenuItem::with_id(app, "check-updates", labels.check_updates, true, crate::settings::get_settings().check_updates, None::<&str>)?;
        if update::looks(app) {
            menu.insert(&checks_item, menu.items()?.len() - 1)?; // over "Quit"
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
        let mut tray = TrayIconBuilder::with_id("linea").menu(&menu).tooltip("Linea").on_menu_event(move |app, event| match event.id.as_ref() {
            "toggle" => toggle_main(app),
            "youtube" => open_youtube(app),
            "strip" => turn_strip(app),
            "sign-out" => crate::ytmusic::account::music_sign_out(app.clone()),
            "check-updates" => update::set_wanted(app, checks_item.is_checked().unwrap_or(true)),
            "update-restart" => quit(app, ExitReason::RestartNow),
            "update-available" => update::update_open_release(app.clone()),
            "quit" => quit(app, ExitReason::Quit),
            id => turn_aux(app, id),
        });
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
        assert_eq!((tray_labels(Some("pt-BR")).sign_out, tray_labels(None).sign_out), ("Sair do YouTube Music", "Sign out of YouTube Music"));
        assert_eq!((tray_labels(Some("pt-BR")).strip, tray_labels(None).strip), ("Letra no vídeo do navegador", "Lyrics on the browser's video"));
        assert_eq!((tray_labels(Some("pt-BR")).romanize, tray_labels(None).romanize), ("Romanização", "Romanization"));
        assert_eq!((tray_labels(Some("pt-BR")).translate, tray_labels(None).translate), ("Tradução", "Translation"));
        assert_eq!((tray_labels(Some("pt-BR")).translate_to, tray_labels(None).translate_to), ("Traduzir para", "Translate to"));
        assert_eq!(tray_labels(Some("pt-BR")).targets, ["Idioma do sistema", "Português", "Inglês"]);
        assert_eq!(tray_labels(None).targets, ["System language", "Portuguese", "English"]);
        assert_eq!((tray_labels(Some("pt-BR")).youtube, tray_labels(Some("en-US")).youtube), ("YouTube", "YouTube"));
        assert_eq!((tray_labels(Some("pt-BR")).check_updates, tray_labels(None).check_updates), ("Procurar atualizações automaticamente", "Check for updates automatically"));
        assert_eq!((tray_labels(Some("pt-BR")).restart, tray_labels(None).restart), ("Reiniciar agora", "Restart now"));
    }

    #[test]
    fn a_press_turns_what_it_names_and_nothing_else() {
        let now = AuxSettings::default();
        assert_eq!(aux_change("romanize", now), Some(AuxChange { romanize: Some(false), ..Default::default() }));
        assert_eq!(aux_change("translate", now), Some(AuxChange { translate: Some(true), ..Default::default() }));
        assert_eq!(aux_change("translate", AuxSettings { translate: true, ..now }), Some(AuxChange { translate: Some(false), ..Default::default() }));
        for (id, choice) in TARGETS {
            assert_eq!(aux_change(id, now), Some(AuxChange { target: Some(choice), ..Default::default() }));
        }
        assert_eq!(aux_change("something else", now), None);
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
