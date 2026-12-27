//! The volume of the app that plays, as Windows' own mixer has it (the volume of its audio sessions, WASAPI). GSMTC has none,
//! and names an app by its app id: which process that is, by a fixed table. The rules are pure and build everywhere;
//! the talk with the mixer is `wasapi.rs`'s.

use super::app_id_for_source;

/// An app, as its processes are known, in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum App {
    /// An app that names no id of its own is named by its file (`Spotify.exe`).
    File(String),
    /// One from the Store, by its package's family (`SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify`, before the `!`): what it
    /// plays may come from another of its processes.
    Package(String),
}

/// The browsers: a tab has no volume of its own, and the mixer's is every tab's. Of files, whole; of packages, how the family
/// starts. (Installed the usual way they name an id of their own, which is no file and no package.)
const BROWSER_FILES: [&str; 14] = [
    "chrome.exe", "chromium.exe", "msedge.exe", "msedgewebview2.exe", "firefox.exe", "librewolf.exe", "waterfox.exe", "zen.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "duckduckgo.exe",
    "iexplore.exe",
];
const BROWSER_PACKAGES: [&str; 7] = ["mozilla.", "microsoft.microsoftedge", "thebrowsercompany.", "duckduckgo.", "bravesoftware.", "opera", "vivaldi"];

/// The app of `source`, of those that take a volume.
pub(crate) fn app_of(source: &str) -> Option<App> {
    let id = app_id_for_source(source)?.to_ascii_lowercase();
    if let Some((family, _)) = id.split_once('!') {
        return (!family.is_empty() && !BROWSER_PACKAGES.iter().any(|browser| family.starts_with(browser))).then(|| App::Package(family.into()));
    }
    (id.ends_with(".exe") && !id.contains(['\\', '/']) && !BROWSER_FILES.contains(&id.as_str())).then_some(App::File(id))
}

impl App {
    /// Whether a process is of this app, by its whole path and its package's family (`None`: of no package).
    pub(crate) fn has(&self, path: &str, family: Option<&str>) -> bool {
        match self {
            App::File(file) => path.rsplit(['\\', '/']).next().is_some_and(|name| name.eq_ignore_ascii_case(file)),
            App::Package(of) => family.is_some_and(|family| family.eq_ignore_ascii_case(of)),
        }
    }
}

/// Whether a session in this state (`AudioSessionState`) sounds now, or would. `None` of one that is over (2, expired), as
/// it may be by the time it is asked: Windows takes it off its list as its process ends. One whose sound an app let go is
/// a paused one for as long as that app is open.
pub(crate) fn sounds(state: i32) -> Option<bool> {
    match state {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// One audio session of the app, which is not over: an app may have several, on one device or more.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Session {
    /// It sounds now, or would.
    pub active: bool,
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
}

/// How loud the app is: its loudest session of those that sound, or of all when none does. `None`: it has no session, so
/// there is nothing to turn.
pub(crate) fn loudness(sessions: &[Session]) -> Option<u8> {
    let any = sessions.iter().any(|session| session.active);
    sessions
        .iter()
        .filter(|session| session.active || !any)
        .map(|session| if session.muted { 0 } else { (session.level.clamp(0.0, 1.0) * 100.0).round() as u8 })
        .max()
}

/// What each session is told so that the app is at `percent`: its level and whether it is muted. At 0 the level stays what it
/// was (`None`): unmuted in Windows' mixer, the app sounds as before.
pub(crate) fn told(percent: u8) -> (Option<f32>, bool) {
    match percent {
        0 => (None, true),
        percent => (Some(f32::from(percent.min(100)) / 100.0), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_known_by_its_file_or_its_package() {
        let file = |name: &str| Some(App::File(name.into()));
        let package = |name: &str| Some(App::Package(name.into()));
        assert_eq!(app_of("gsmtc:Spotify.exe"), file("spotify.exe"));
        assert_eq!(app_of("gsmtc:foobar2000.exe"), file("foobar2000.exe"));
        assert_eq!(app_of("gsmtc:SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), package("spotifyab.spotifymusic_zpdnekdrzrea0"));
        assert_eq!(app_of("gsmtc:AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), package("appleinc.applemusicwin_nzyj5cx40ttqa"));
        for none in ["gsmtc:", "gsmtc:!App", "gsmtc:com.squirrel.Something", "gsmtc:C:\\x\\y.exe", "mpris:spotify", "linea:youtube"] {
            assert_eq!(app_of(none), None, "{none}");
        }
    }

    #[test]
    fn a_browser_takes_none_under_any_of_its_names() {
        for id in [
            "Chrome", "chrome.exe", "MSEdge", "msedge.exe", "308046B0AF4A39CB", "firefox.exe", "Brave", "Brave.exe", "msedgewebview2.exe",
            "Mozilla.Firefox_n80bbvh6b1yt2!App", "TheBrowserCompany.Arc_ttt1ap7aakyb4!Arc", "Microsoft.MicrosoftEdge.Stable_8wekyb3d8bbwe!App",
        ] {
            assert_eq!(app_of(&format!("gsmtc:{id}")), None, "{id}");
        }
    }

    #[test]
    fn a_process_is_of_the_app_by_its_whole_name() {
        let spotify = app_of("gsmtc:Spotify.exe").unwrap();
        assert!(spotify.has("C:\\Users\\a\\AppData\\Roaming\\Spotify\\SPOTIFY.EXE", None));
        assert!(!spotify.has("C:\\Spotify.exe\\other.exe", None) && !spotify.has("C:\\NotSpotify.exe", None) && !spotify.has("", None));
        let music = app_of("gsmtc:AppleInc.AppleMusicWin_nzyj5cx40ttqa!App").unwrap();
        assert!(music.has("C:\\Program Files\\WindowsApps\\x\\AMPLibraryAgent.exe", Some("AppleInc.AppleMusicWin_nzyj5cx40ttqa")));
        assert!(!music.has("C:\\AppleMusic.exe", None) && !music.has("C:\\AppleMusic.exe", Some("AppleInc.iCloud_nzyj5cx40ttqa")));
    }

    #[test]
    fn of_several_sessions_the_loudest_that_sounds_is_the_app_s() {
        let session = |active, level, muted| Session { active, level, muted };
        assert_eq!(loudness(&[]), None);
        assert_eq!(loudness(&[session(true, 0.304, false)]), Some(30));
        assert_eq!(loudness(&[session(true, 0.8, true)]), Some(0));
        assert_eq!(loudness(&[session(true, 0.2, false), session(false, 1.0, false), session(true, 0.5, false), session(true, 0.9, true)]), Some(50));
        assert_eq!(loudness(&[session(false, 0.7, false), session(false, 0.6, false)]), Some(70), "paused");
    }

    #[test]
    fn a_session_that_is_over_is_none() {
        assert_eq!([0, 1, 2, 3].map(sounds), [Some(false), Some(true), None, None]);
    }

    #[test]
    fn silence_is_a_mute_that_keeps_the_level() {
        assert_eq!([0, 1, 50, 100, 200].map(told), [(None, true), (Some(0.01), false), (Some(0.5), false), (Some(1.0), false), (Some(1.0), false)]);
    }
}
