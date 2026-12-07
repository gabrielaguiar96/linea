mod app_state;
mod media_commands;
#[cfg(feature = "control")]
mod control;

use app_state::{get_state, start_ticker, AppContext};
use media_commands::{artwork_data_url, control_media};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().manage(AppContext::new());
    #[cfg(feature = "control")]
    let builder = builder.invoke_handler(tauri::generate_handler![get_state, control_media, artwork_data_url, control::server::control_dom_reply]);
    #[cfg(not(feature = "control"))]
    let builder = builder.invoke_handler(tauri::generate_handler![get_state, control_media, artwork_data_url]);
    builder
        .setup(|app| {
            start_ticker(app.handle());
            #[cfg(feature = "control")]
            control::server::start(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
