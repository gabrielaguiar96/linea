//! One Linea at a time. A closed window only hides where there is a tray, so whoever opens the app again from the menu wants the window back: a
//! second one would share the queue and the settings with the first. On the Mac the system sees to it only for one copy of
//! the app: one still in its .dmg and another in Applications would both run. Only the installed app answers to this rule: the test builds run many, each on its own port, and an app given a
//! config of its own (`LINEA_CONFIG_DIR`) is opened to be beside another.
//!
//! "Restart now" opens the next app with this process still there: the plugin gives the place back before that, on the
//! three systems (`AppHandle::cleanup_before_exit`), or the next one would leave it to one that is ending. The update e2e
//! has it so, with `LINEA_ONE_INSTANCE=1` (control builds only).
fn one_instance(control: bool, dev: bool, own_config: bool) -> bool {
    !control && !dev && !own_config
}

fn asked_by_a_test() -> bool {
    #[cfg(feature = "control")]
    return std::env::var("LINEA_ONE_INSTANCE").as_deref() == Ok("1");
    #[cfg(not(feature = "control"))]
    false
}

/// The first plugin of all, as it asks: a second start ends inside it, before it opens or reads anything.
pub fn alone(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    if !asked_by_a_test() && !one_instance(cfg!(feature = "control"), tauri::is_dev(), crate::app_state::own_config().is_some()) {
        return builder;
    }
    builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        tracing::info!("a second start: this one's window comes to the front");
        crate::player::window::show_main(app)
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_installed_app_is_alone() {
        assert!(super::one_instance(false, false, false));
        for (control, dev, own_config) in [(true, false, false), (false, true, false), (false, false, true)] {
            assert!(!super::one_instance(control, dev, own_config), "{control} {dev} {own_config}");
        }
    }
}
