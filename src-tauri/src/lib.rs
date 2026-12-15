mod app_state;
mod media_commands;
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
use player::commands::{hide_main, player_add, player_config, player_frame_ready, player_mode, player_queue, player_report, player_search, set_youtube_key, youtube_key_present};
use settings::{get_settings, set_settings};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(feature = "control")]
    control::log::init();
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(feature = "control")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_state,
        control_media,
        artwork_data_url,
        get_settings,
        set_settings,
        player_mode,
        hide_main,
        player_frame_ready,
        player_search,
        player_queue,
        player_add,
        player_report,
        player_config,
        youtube_key_present,
        set_youtube_key,
        control::server::control_dom_reply
    ]);
    #[cfg(not(feature = "control"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_state,
        control_media,
        artwork_data_url,
        get_settings,
        set_settings,
        player_mode,
        hide_main,
        player_frame_ready,
        player_search,
        player_queue,
        player_add,
        player_report,
        player_config,
        youtube_key_present,
        set_youtube_key
    ]);
    builder
        .on_window_event(window::hide_on_close)
        .setup(|app| {
            // The player's sink needs the handle, and everything after counts on the context and
            // on `main` (created here, not from the config, to have its `on_new_window`).
            let context = AppContext::new(app.handle()).inspect_err(|error| tracing::error!(%error, "Linea cannot start"))?;
            app.manage(context);
            player::window::build_main(app.handle())?;
            window::install_tray(app.handle());
            start_ticker(app.handle());
            #[cfg(feature = "control")]
            control::server::start(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
