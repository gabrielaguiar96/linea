mod app_state;
mod attached;
mod bridge;
mod captions;
mod media_commands;
mod opening;
mod player;
mod pointer;
mod settings;
mod window;
mod window_size;
mod ytmusic;
#[cfg(feature = "control")]
mod control;

use app_state::{start_ticker, AppContext};
use attached::{strip_enter, strip_home, strip_leave};
use media_commands::{artwork_data_url, control_media, retry_lyrics};
use bridge::invite::{extension_invited, open_extension_page};
use opening::{first_state, window_ready};
use player::commands::{hide_main, music_open, player_add, player_choose, player_mode, player_place, player_prepare, player_queue, player_recording, player_search, player_video_seen};
use settings::{get_settings, set_settings};
use tauri::Manager;
use window_size::{place_window, resize_window, stretch_window, window_now};
use ytmusic::account::{music_sign_in, music_sign_in_cancel, music_sign_in_place, music_sign_out};
use ytmusic::home::{music_home, music_home_more};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    std::sync::LazyLock::force(&opening::STARTED);
    #[cfg(target_os = "linux")]
    ytmusic::native::ask_the_kernel_for_the_network();
    #[cfg(feature = "control")]
    control::log::init();
    #[cfg(all(feature = "control", target_os = "macos"))]
    control::background::init();
    #[cfg(feature = "control")]
    let server = control::server::listen().unwrap_or_else(|error| {
        startup_failed(&mut std::io::stderr(), &error);
        std::process::exit(1)
    });
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|webview| {
        if let Some(engine) = &webview.state::<AppContext>().engine {
            engine.ended(webview);
        }
    });
    #[cfg(all(feature = "control", target_os = "macos"))]
    let builder = builder.activate_ignoring_other_apps(!window::out_of_sight());
    #[cfg(feature = "control")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        first_state,
        window_ready,
        control_media,
        retry_lyrics,
        artwork_data_url,
        get_settings,
        set_settings,
        player_mode,
        hide_main,
        resize_window,
        stretch_window,
        place_window,
        window_now,
        strip_enter,
        strip_leave,
        strip_home,
        extension_invited,
        open_extension_page,
        player_prepare,
        player_search,
        player_queue,
        player_add,
        player_choose,
        player_recording,
        player_place,
        music_home,
        music_home_more,
        music_open,
        music_sign_in,
        music_sign_in_cancel,
        music_sign_in_place,
        music_sign_out,
        player_video_seen,
        control::server::control_dom_reply
    ]);
    #[cfg(not(feature = "control"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        first_state,
        window_ready,
        control_media,
        retry_lyrics,
        artwork_data_url,
        get_settings,
        set_settings,
        player_mode,
        hide_main,
        resize_window,
        stretch_window,
        place_window,
        window_now,
        strip_enter,
        strip_leave,
        strip_home,
        extension_invited,
        open_extension_page,
        player_prepare,
        player_search,
        player_queue,
        player_add,
        player_choose,
        player_recording,
        player_place,
        music_home,
        music_home_more,
        music_open,
        music_sign_in,
        music_sign_in_cancel,
        music_sign_in_place,
        music_sign_out,
        player_video_seen
    ]);
    let app = builder
        .on_window_event(|window, event| {
            pointer::note_resize(window, event);
            #[cfg(feature = "control")]
            if matches!(event, tauri::WindowEvent::Resized(_)) {
                control::seen::note(window);
            }
            window::hide_on_close(window, event);
            player::window::note_focus(window, event);
        })
        .setup(|app| {
            // The player's sink needs the handle, and everything after counts on the context and
            // on `main` (created here, not from the config, to have its `on_new_window`).
            let context = AppContext::new(app.handle()).inspect_err(|error| startup_failed(&mut std::io::stderr(), error))?;
            settings::told_to_player(&context.player);
            app.manage(bridge::server::start(bridge::security::BRIDGE_PORT, context.bridge.clone()));
            app.manage(context);
            #[cfg(feature = "control")]
            control::server::start_playing(&app.state::<AppContext>());
            player::window::build_main(app.handle())?;
            attached::follow(app.handle());
            opening::show_anyway(app.handle());
            window::install_tray(app.handle());
            start_ticker(app.handle());
            #[cfg(unix)]
            player::window::save_on_sigterm(app.handle());
            #[cfg(feature = "control")]
            control::server::start(app.handle().clone(), server);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");
    #[cfg(all(feature = "control", target_os = "macos"))]
    let app = {
        let mut app = app;
        control::background::prepare(&mut app);
        app
    };
    // Every way out saves the player's position first (`player::window::before_exit`). That save is
    // the player's last: `YouTubePlayer::quit` closes its outbox for good, so nothing is saved after
    // it. Nothing here may call `api.prevent_exit()` on `ExitRequested`: the app would go on running
    // with every later save silently dropped.
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit) {
            player::window::before_exit(app);
        }
        #[cfg(feature = "control")]
        if matches!(event, tauri::RunEvent::Exit) {
            control::log::exit_reached();
        }
    });
}

/// Why the app could not start, on stderr in every build: release builds have no log subscriber yet
/// (plan 8 adds one), so a `tracing` event would go nowhere. Tauri's own panic message follows it.
fn startup_failed(out: &mut impl std::io::Write, error: &std::io::Error) {
    let _ = writeln!(out, "Linea cannot start: {error}");
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_startup_failure_reaches_stderr() {
        let mut out = Vec::new();
        super::startup_failed(&mut out, &std::io::Error::other("the control server could not listen on 127.0.0.1: denied"));
        assert_eq!(String::from_utf8(out).unwrap(), "Linea cannot start: the control server could not listen on 127.0.0.1: denied\n");
    }
}
