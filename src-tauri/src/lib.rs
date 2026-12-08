mod app_state;
mod media_commands;
// Nothing in the app starts the frame server yet: the player mode (plan 5, Task 5) does, and drops this allow.
#[cfg_attr(not(feature = "embed-gate"), allow(dead_code))]
mod player;
mod settings;
mod window;
#[cfg(feature = "control")]
mod control;

/// The frame server, for the embed gate example only (plan 5, Task 1).
#[cfg(feature = "embed-gate")]
pub use player::frame;

use app_state::{get_state, start_ticker, AppContext};
use media_commands::{artwork_data_url, control_media};
use settings::{get_settings, set_settings};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().manage(AppContext::new());
    #[cfg(feature = "control")]
    let builder = builder.invoke_handler(tauri::generate_handler![get_state, control_media, artwork_data_url, get_settings, set_settings, control::server::control_dom_reply]);
    #[cfg(not(feature = "control"))]
    let builder = builder.invoke_handler(tauri::generate_handler![get_state, control_media, artwork_data_url, get_settings, set_settings]);
    builder
        .on_window_event(window::hide_on_close)
        .setup(|app| {
            window::install_tray(app.handle());
            start_ticker(app.handle());
            #[cfg(feature = "control")]
            control::server::start(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
