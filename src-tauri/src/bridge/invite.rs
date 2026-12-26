//! The way to the extension, for who does not have it: a line under "nothing playing", and a card in the first opening, that
//! open its page in the store.
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::app_state::AppContext;

/// The extension's page in the Chrome Web Store, where Edge takes it from too. `None` until it is there: with nowhere to go,
/// nobody is invited.
pub const EXTENSION_PAGE: Option<&str> = None;

/// What there is to say of the extension (`src/onboarding/onboarding.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Offer {
    /// Nothing: it has no page yet.
    None,
    /// It waits to be installed.
    New,
    /// It was here, once: who has used it knows of it.
    Met,
}

pub(super) fn offer(page: Option<&str>, met: bool) -> Offer {
    match (met, page) {
        (true, _) => Offer::Met,
        (false, Some(_)) => Offer::New,
        (false, None) => Offer::None,
    }
}

#[tauri::command]
pub fn extension_offer(context: State<'_, AppContext>) -> Offer {
    offer(EXTENSION_PAGE, context.bridge.preferences.met())
}

#[tauri::command]
pub fn open_extension_page(app: AppHandle) {
    if let Some(page) = EXTENSION_PAGE {
        crate::player::window::open_in_browser(&app, page);
    }
}
