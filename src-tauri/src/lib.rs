mod app_state;

use app_state::{get_state, start_ticker, AppContext};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppContext::new())
        .invoke_handler(tauri::generate_handler![get_state])
        .setup(|app| {
            start_ticker(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
