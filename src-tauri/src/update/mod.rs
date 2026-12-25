//! New versions: found and downloaded by themselves, installed as the app ends. Never while the person uses it, and with
//! no window of any kind. `rules` says what may be done, `agenda` does it, `plugin` is where versions come from.
mod agenda;
mod notice;
mod plugin;
mod rules;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use agenda::Updates;
pub use agenda::{Status, UpdateState};
use notice::Notice;
pub use rules::ExitReason;
use rules::{policy, replaceable, Os, UpdatePolicy};

const EVENT: &str = "linea://update";

/// Whether this app can be put in another's place where it is, asked anew each time.
fn can_replace(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    let appimage = app.env().appimage;
    #[cfg(not(target_os = "linux"))]
    let appimage: Option<std::ffi::OsString> = None;
    #[cfg(not(target_os = "linux"))]
    let _ = app;
    tauri::utils::platform::current_exe().is_ok_and(|exe| replaceable(&exe, appimage.as_deref().map(std::path::Path::new)))
}

/// What the kind of package allows. A control build is of no package: its test says which (`LINEA_UPDATER_POLICY`), and
/// where versions come from (`LINEA_UPDATER_URL`); without both it asks nobody.
fn policy_of(app: &AppHandle) -> UpdatePolicy {
    #[cfg(feature = "control")]
    match (plugin::test_endpoint(), std::env::var("LINEA_UPDATER_POLICY").as_deref()) {
        (Some(_), Ok("self")) => policy(Some(tauri::utils::config::BundleType::Nsis), std::path::Path::new(""), false, can_replace(app)),
        (Some(_), Ok("notify")) => policy(Some(tauri::utils::config::BundleType::Deb), std::path::Path::new(""), false, can_replace(app)),
        _ => UpdatePolicy::Off,
    }
    #[cfg(not(feature = "control"))]
    match tauri::utils::platform::current_exe() {
        Ok(exe) => policy(tauri::utils::platform::bundle_type(), &exe, tauri::is_dev(), can_replace(app)),
        Err(_) => UpdatePolicy::Off,
    }
}

/// Once, before the tray, which shows it. A build whose configuration has no updater (no key to trust) looks for nothing.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let source = if app.config().plugins.0.contains_key("updater") {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
        Some(Box::new(plugin::Published(app.clone())) as Box<dyn agenda::Source>)
    } else {
        None
    };
    let teller = app.clone();
    let updates = Arc::new(Updates::new(
        app.package_info().version.to_string(),
        policy_of(app),
        linea_core::cache_root().join("updates"),
        source,
        || crate::settings::get_settings().check_updates,
        move |state| {
            crate::window::tray_update(&teller, state);
            // Linea's page alone: the window has other webviews, of third parties.
            let _ = teller.emit_to(tauri::EventTarget::webview("main"), EVENT, state);
        },
    ));
    app.manage(updates.clone());
    tauri::async_runtime::spawn(async move { updates.keep_looking().await });
    Ok(())
}

fn updates(app: &AppHandle) -> Option<Arc<Updates>> {
    app.try_state::<Arc<Updates>>().map(|updates| updates.inner().clone())
}

/// Whether this build looks for versions at all: without it the tray says nothing of them.
pub fn looks(app: &AppHandle) -> bool {
    updates(app).is_some_and(|updates| updates.state().policy != UpdatePolicy::Off)
}

/// The tray's "Check for updates automatically".
pub fn set_wanted(app: &AppHandle, wanted: bool) {
    crate::settings::set_check_updates(wanted);
    let Some(updates) = updates(app) else { return };
    if wanted {
        tauri::async_runtime::spawn(async move { updates.look().await });
    } else {
        updates.turned_off();
    }
}

/// The app ends (`crate::app_exit`), on the main thread.
pub fn end(app: &AppHandle, reason: ExitReason) {
    if let Some(updates) = updates(app) {
        updates.end(Os::current(), reason, || can_replace(app));
    }
}

/// `GET update`.
#[cfg(feature = "control")]
pub fn update_state(app: AppHandle) -> Option<UpdateState> {
    updates(&app).map(|updates| updates.state())
}

/// What the page's Home says of a new version, asked again at each [`EVENT`].
#[tauri::command]
pub async fn update_notice(app: AppHandle) -> Option<Notice> {
    let status = updates(&app)?.state().status;
    // (The desktop is asked, and may take its time.)
    tauri::async_runtime::spawn_blocking(move || notice::notice(Os::current(), status, tray_shown)).await.ok().flatten()
}

#[cfg(target_os = "linux")]
use linea_media::tray_shown;
#[cfg(not(target_os = "linux"))]
fn tray_shown() -> bool {
    true
}

/// The notice's "Restart now", as the tray's.
#[tauri::command]
pub fn update_restart(app: AppHandle) {
    crate::app_exit::quit(&app, ExitReason::RestartNow);
}

/// The page of the version that is only told: the notice's button and the tray's item.
#[tauri::command]
pub fn update_open_release(app: AppHandle) {
    if let Some(url) = updates(&app).and_then(|updates| updates.page()) {
        crate::player::window::open_in_browser(&app, &url);
    }
}

/// `POST update/check`: a look now, which the test waits for by the state.
#[cfg(feature = "control")]
pub fn look_now(app: &AppHandle) {
    if let Some(updates) = updates(app) {
        tauri::async_runtime::spawn(async move { updates.look().await });
    }
}
