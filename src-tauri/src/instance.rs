//! One Linea at a time. A closed window only hides, so whoever opens the app again from the menu wants the window back: a
//! second one would share the queue and the settings with the first. On the Mac the system sees to it only for one copy of
//! the app: one still in its .dmg and another in Applications would both run. Only the installed app answers to this rule: the test builds run many, each on its own port, and an app given a
//! config of its own (`LINEA_CONFIG_DIR`) is opened to be beside another.
fn one_instance(control: bool, dev: bool, own_config: bool) -> bool {
    !control && !dev && !own_config
}

/// The first plugin of all, as it asks: a second start ends inside it, before it opens or reads anything.
pub fn alone(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    if !one_instance(cfg!(feature = "control"), tauri::is_dev(), crate::app_state::own_config().is_some()) {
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
