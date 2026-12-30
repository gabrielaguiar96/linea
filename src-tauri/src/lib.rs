mod app_exit;
mod app_state;
mod attached;
mod aux_settings;
mod bridge;
mod captions;
#[cfg(target_os = "linux")]
mod desktop;
mod foot;
mod helpers;
mod instance;
mod log;
mod log_file;
mod media_commands;
mod opening;
#[cfg(target_os = "linux")]
mod outline;
mod pictures;
mod player;
mod pointer;
mod port;
mod settings;
mod update;
mod window;
mod window_size;
mod ytmusic;
#[cfg(feature = "control")]
mod control;

use app_state::{start_ticker, state_now, AppContext};
use attached::{strip_enter, strip_home, strip_leave};
use media_commands::{artwork_data_url, ask_volume, control_media, retry_lyrics, set_volume};
use bridge::invite::{extension_offer, open_extension_page};
use opening::{first_state, window_ready};
use player::commands::{music_open, player_add, player_autoplay, player_choose, player_covered, player_mode, player_place, player_placed, player_prepare, player_queue, player_rate, player_recording, player_search, player_video_seen};
use settings::{get_settings, set_settings};
use tauri::Manager;
use update::{update_notice, update_open_release, update_restart};
use window::{app_menu, app_menu_press, close_window};
use window_size::{ad_drawn, ad_lift, ad_room, outline_window, place_window, resize_window, stretch_window, window_now};
use ytmusic::account::{music_sign_in, music_sign_in_again, music_sign_in_cancel, music_sign_in_place, music_sign_out};
use ytmusic::home::{music_home, music_home_more};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    std::sync::LazyLock::force(&opening::STARTED);
    #[cfg(target_os = "linux")]
    {
        desktop::choose();
        ytmusic::native::ask_the_kernel_for_the_network();
    }
    log::init();
    #[cfg(all(feature = "control", target_os = "macos"))]
    control::background::init();
    #[cfg(feature = "control")]
    let server = control::server::listen().unwrap_or_else(|error| {
        log::startup_failed(&error);
        std::process::exit(1)
    });
    let builder = instance::alone(tauri::Builder::default()).plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|webview| {
        if let Some(engine) = &webview.state::<AppContext>().engine {
            engine.ended(webview);
        }
    });
    #[cfg(all(feature = "control", target_os = "macos"))]
    let builder = builder.activate_ignoring_other_apps(!window::out_of_sight());
    let builder = builder.invoke_handler(tauri::generate_handler![
        first_state,
        state_now,
        window_ready,
        control_media,
        set_volume,
        ask_volume,
        retry_lyrics,
        artwork_data_url,
        get_settings,
        set_settings,
        player_mode,
        close_window,
        resize_window,
        stretch_window,
        place_window,
        ad_drawn,
        ad_lift,
        ad_room,
        outline_window,
        window_now,
        strip_enter,
        strip_leave,
        strip_home,
        extension_offer,
        open_extension_page,
        player_prepare,
        player_search,
        player_queue,
        player_add,
        player_autoplay,
        player_choose,
        player_recording,
        player_rate,
        player_place,
        music_home,
        music_home_more,
        music_open,
        music_sign_in,
        music_sign_in_again,
        music_sign_in_cancel,
        music_sign_in_place,
        music_sign_out,
        player_video_seen,
        player_placed,
        player_covered,
        update_notice,
        update_restart,
        update_open_release,
        app_menu,
        app_menu_press,
        #[cfg(feature = "control")]
        control::server::control_dom_reply
    ]);
    let app = builder
        .on_window_event(|window, event| {
            pointer::note_resize(window, event);
            #[cfg(feature = "control")]
            if matches!(event, tauri::WindowEvent::Resized(_)) {
                control::seen::note(window);
            }
            #[cfg(feature = "control")]
            if matches!(event, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_)) {
                control::seen::note_frame(window);
            }
            window::hide_on_close(window, event);
            player::window::note_focus(window, event);
        })
        .setup(|app| {
            // The player's sink needs the handle, and everything after counts on the context and
            // on `main` (created here, not from the config, to have its `on_new_window`).
            let context = AppContext::new(app.handle()).inspect_err(log::startup_failed)?;
            settings::told_to_player(&context.player);
            app.manage(port::Open::default());
            let handle = app.handle().clone();
            bridge::server::start(bridge::security::BRIDGE_PORT, bridge::server::AGAIN, context.bridge.clone(), move |serving| {
                handle.state::<port::Open>().keep(serving);
            });
            app.manage(context);
            #[cfg(feature = "control")]
            control::server::start_playing(&app.state::<AppContext>());
            #[cfg(target_os = "linux")]
            desktop::a_page_pixel_is_a_window_pixel();
            player::window::build_main(app.handle())?;
            attached::follow(app.handle());
            opening::show_anyway(app.handle());
            update::start(app.handle())?;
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
    // Every way out saves the player's position first (`app_exit`). That save is
    // the player's last: `YouTubePlayer::quit` closes its outbox for good, so nothing is saved after
    // it. Nothing here may call `api.prevent_exit()` on `ExitRequested`: the app would go on running
    // with every later save silently dropped.
    app.run(|app, event| {
        app_exit::on_run_event(app, &event);
        // The Dock's icon, or the app opened again: the window comes back (`window::hide_on_close` only hid it).
        #[cfg(target_os = "macos")]
        if matches!(event, tauri::RunEvent::Reopen { .. }) {
            player::window::show_main(app);
        }
        if matches!(event, tauri::RunEvent::Exit) {
            #[cfg(feature = "control")]
            control::log::exit_reached();
            port::leave_all(app);
        }
    });
}
