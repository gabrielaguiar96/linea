//! The way to the extension, for who does not have it: a line under "nothing playing" that opens its page in the store.
use tauri::{AppHandle, State};

use crate::app_state::AppContext;

/// The extension's page in the Chrome Web Store, where Edge takes it from too. `None` until it is there: with nowhere to go,
/// nobody is invited.
pub const EXTENSION_PAGE: Option<&str> = None;

/// Who has used the extension, once, knows of it.
pub(super) fn invited(page: Option<&str>, met: bool) -> bool {
    page.is_some() && !met
}

#[tauri::command]
pub fn extension_invited(context: State<'_, AppContext>) -> bool {
    invited(EXTENSION_PAGE, context.bridge.preferences.met())
}

#[tauri::command]
pub fn open_extension_page(app: AppHandle) {
    if let Some(page) = EXTENSION_PAGE {
        crate::player::window::open_in_browser(&app, page);
    }
}
