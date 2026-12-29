//! Signing in to YouTube Music: Google's own page, in a sheet of ours over Linea's Home. It is a webview like the page's,
//! over the same store and with nothing of ours in it: Linea never reads a field, a page or a cookie of it. All it knows
//! is where the sheet goes. As Google sends it on to YouTube Music it is over, and never gets there: the page opens
//! anew, and it says whether there is an account now.
use std::time::Duration;

use tauri::webview::{Webview, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Position, Size, Url, WebviewUrl};

use super::forget::{forget, Theirs};
use super::place::{bounds, Bounds, Rect};
use super::{home, Order, Worker, AWAY_X};
use crate::app_state::AppContext;
use crate::player::window::Links;

/// Google's sign-in for YouTube, and from there on to YouTube Music, as it was measured in the sheet.
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
/// `"closed" | "opening" | "open" | "failed"`, only to `main`, at every change.
pub const SIGN_IN_EVENT: &str = "linea://music-sign-in";
/// The label of the webview that signs out, which shows nothing.
const LEAVING: &str = "music-sign-out";
/// The label of the sheet's webview, with its number: a prefix no capability names.
const LABEL: &str = "music-sign-in-";
/// What the one that signs out has out of sight: nobody sees it.
const SIZE_AWAY: PhysicalSize<u32> = PhysicalSize::new(480, 270);
/// What the sheet's page is born with, until its place is known (`Sheet::goes`): the most that ever is (`sheetBox` in `home.ts`). Google's page takes the keyboard to
/// its field as it loads, and in a lower one it scrolls to it: the logo and the title were then past the top of the sheet.
const SHEET_AWAY: LogicalSize<f64> = LogicalSize::new(400.0, 554.0);
/// Google's page takes 2.4 to 14.6 s to come (measured).
const COMES: Duration = Duration::from_secs(30);

/// Where the sheet is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum At {
    #[default]
    Closed,
    /// Google's page is on its way, out of sight.
    Opening,
    Open,
    /// The person is through Google: the page is asked whether there is an account.
    Checking,
    /// There is no page of Google's, or no account after it.
    Failed,
}

impl At {
    fn name(self) -> &'static str {
        match self {
            At::Closed => "closed",
            At::Opening | At::Checking => "opening",
            At::Open => "open",
            At::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happens {
    Asked,
    Cancelled,
    /// A page of the sheet came, or did not.
    Loaded(bool),
    /// Google's page had [`COMES`].
    Late,
    /// Google sent the sheet on to YouTube Music.
    Through,
    /// Whether the page has an account now.
    Checked(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Nothing,
    /// A new webview, out of sight.
    Open,
    /// It is seen, and hears the keyboard.
    Show,
    Close,
    /// It closes, and the page opens anew.
    Check,
}

fn next(at: At, happens: Happens) -> (At, Do) {
    match (happens, at) {
        (Happens::Asked, At::Closed | At::Failed) => (At::Opening, Do::Open),
        (Happens::Cancelled, _) => (At::Closed, Do::Close),
        (Happens::Loaded(true), At::Opening) => (At::Open, Do::Show),
        (Happens::Loaded(false), At::Opening | At::Open) | (Happens::Late, At::Opening) => (At::Failed, Do::Close),
        (Happens::Through, At::Opening | At::Open) => (At::Checking, Do::Check),
        (Happens::Checked(true), At::Checking) => (At::Closed, Do::Nothing),
        (Happens::Checked(false), At::Checking) => (At::Failed, Do::Nothing),
        (Happens::Asked | Happens::Loaded(_) | Happens::Late | Happens::Through | Happens::Checked(_), _) => (at, Do::Nothing),
    }
}

/// The sheet's first page, for YouTube Music at `origin`: the fake has its own, on another host as Google's is.
fn starts(origin: &str) -> String {
    #[cfg(feature = "control")]
    if origin.starts_with("http:") {
        return format!("{}/signin", origin.replace("127.0.0.1", "localhost"));
    }
    let _ = origin;
    SIGN_IN_URL.into()
}

/// Where the sheet wants to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goes {
    /// To a page it may show: Google's and YouTube's own, or an empty frame.
    There,
    /// To YouTube Music, the page of `origin`: it is through.
    Through,
    Nowhere,
}

fn goes(url: &Url, origin: &str) -> Goes {
    if url.origin().ascii_serialization() == origin {
        return Goes::Through;
    }
    let there = match url.scheme() {
        "https" => url.host_str().is_some_and(is_google_or_youtube),
        // The fake's pages.
        "http" => cfg!(feature = "control") && origin.starts_with("http:") && matches!(url.host_str(), Some("127.0.0.1" | "localhost")),
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        _ => false,
    };
    if there { Goes::There } else { Goes::Nowhere }
}

/// YouTube's sites (`youtube.com`, `youtube-nocookie.com`) and Google's (`google.com` and every `google.<country>`,
/// `google.co.<country>`, `google.com.<country>`, where its sign-in also goes, and `google.cat`, the only other one of
/// `google.com/supported_domains`), with any subdomain.
pub fn is_google_or_youtube(site: &str) -> bool {
    let site = site.trim().trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = site.split('.').collect();
    if labels.iter().any(|label| label.is_empty()) {
        return false;
    }
    if ["youtube.com", "youtube-nocookie.com"].iter().any(|youtube| site.strip_suffix(youtube).is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))) {
        return true;
    }
    let is_country = |label: &str| label.len() == 2 && label.bytes().all(|b| b.is_ascii_lowercase());
    // The last `google` label: `google.accounts.google.com` is Google's too.
    labels.iter().rposition(|label| *label == "google").is_some_and(|at| match &labels[at + 1..] {
        [tld] => matches!(*tld, "com" | "cat") || is_country(tld),
        [second, country] => matches!(*second, "co" | "com") && is_country(country),
        _ => false,
    })
}

/// Opens the sheet, unless it is open.
#[tauri::command]
pub fn music_sign_in(app: AppHandle) {
    told(&app, Happens::Asked);
}

#[tauri::command]
pub fn music_sign_in_cancel(app: AppHandle) {
    told(&app, Happens::Cancelled);
}

/// The music stops where it is, and what Google's and YouTube's sites left on the computer goes, with the Home that was
/// the person's. A Home of nobody's comes after it.
#[tauri::command]
pub fn music_sign_out(app: AppHandle) {
    let context = app.state::<AppContext>();
    let Some(engine) = &context.engine else { return };
    context.player.leave();
    home::forget(&app);
    let _ = engine.orders.send(Order::SignOut);
}

/// Whose data goes with the account, by its site: the fake's too, where the page is the fake's.
fn theirs(origin: &str) -> Theirs {
    #[cfg(feature = "control")]
    if origin.starts_with("http:") {
        return |site| matches!(site, "127.0.0.1" | "localhost");
    }
    let _ = origin;
    is_google_or_youtube
}

/// Where the sheet has its room for Google's page, in the pixels of `main`'s page.
#[tauri::command]
pub fn music_sign_in_place(app: AppHandle, rect: Rect) {
    if let Some(engine) = &app.state::<AppContext>().engine {
        let _ = engine.orders.send(Order::SheetPlace(rect));
    }
}

fn told(app: &AppHandle, happens: Happens) {
    if let Some(engine) = &app.state::<AppContext>().engine {
        let _ = engine.orders.send(Order::Sheet(None, happens));
    }
}

/// The sheet, as the engine's worker keeps it.
#[derive(Default)]
pub struct Sheet {
    at: At,
    /// How many there were: what one before this says is not heard.
    number: u64,
    webview: Option<Webview>,
    rect: Option<Rect>,
    /// It is seen and has no place yet: the keyboard is its own once it has.
    owes_focus: bool,
}

impl Sheet {
    /// Where it goes, on a monitor of this `scale`, and whether it takes the keyboard there: once, as it is first seen.
    /// Google's page loads out of sight with the size it is seen at: one that got it as it came in would be seen for some
    /// frames as it was drawn before, small, in a corner of its place.
    fn goes(&mut self, scale: f64) -> Option<(Bounds, bool)> {
        let at = bounds(self.rect?, scale)?;
        match self.at {
            At::Open => Some((at, std::mem::take(&mut self.owes_focus))),
            At::Opening => Some((Bounds { x: (AWAY_X * scale) as i32, ..at }, false)),
            At::Closed | At::Checking | At::Failed => None,
        }
    }
}

impl Worker {
    /// Something happened to sheet `of`, or to the one there is.
    pub(super) fn sheet_happens(&mut self, of: Option<u64>, happens: Happens) {
        if of.is_some_and(|number| number != self.sheet.number) {
            return;
        }
        let was = self.sheet.at;
        let (at, act) = next(was, happens);
        self.sheet.at = at;
        match act {
            Do::Nothing => {}
            Do::Open => {
                if let Err(error) = self.sheet_opens() {
                    tracing::warn!(%error, "Google's sign-in did not open");
                    return self.sheet_happens(None, Happens::Loaded(false));
                }
                // The place may have come before the webview.
                self.sheet_moves();
            }
            Do::Show => {
                self.sheet.owes_focus = true;
                self.sheet_moves();
            }
            Do::Close => self.sheet_closes(),
            Do::Check => {
                self.sheet_closes();
                self.checks();
            }
        }
        if at != was {
            tracing::info!(at = at.name(), "the sign-in");
            let _ = self.app.emit_to("main", SIGN_IN_EVENT, at.name());
        }
    }

    pub(super) fn sheet_place(&mut self, rect: Rect) {
        self.sheet.rect = Some(rect);
        self.sheet_moves();
    }

    /// To its place, or to that size out of sight until it is seen: also as the window goes to a monitor of another scale.
    pub(super) fn sheet_moves(&mut self) {
        let scale = self.window_scale();
        let Some((at, focus)) = self.sheet.goes(scale) else { return };
        let Some(webview) = &self.sheet.webview else { return };
        let to = tauri::Rect { position: Position::from(PhysicalPosition::new(at.x, at.y)), size: Size::from(PhysicalSize::new(at.width, at.height)) };
        if let Err(error) = webview.set_bounds(to) {
            tracing::warn!(%error, "Google's sign-in did not move");
        }
        if focus {
            let _ = webview.set_focus();
        }
    }

    fn sheet_closes(&mut self) {
        self.sheet.number += 1;
        self.sheet.owes_focus = false;
        if let Some(Err(error)) = self.sheet.webview.take().map(|webview| webview.close()) {
            tracing::warn!(%error, "Google's sign-in did not close");
        }
    }

    fn sheet_opens(&mut self) -> tauri::Result<()> {
        self.sheet_closes();
        let number = self.sheet.number;
        let window = self.app.get_window("main").ok_or(tauri::Error::WindowNotFound)?;
        let start = Url::parse(&starts(&self.site.origin)).map_err(tauri::Error::InvalidUrl)?;
        let says = {
            let orders = self.engine.orders.clone();
            move |happens| drop(orders.send(Order::Sheet(Some(number), happens)))
        };
        let (through, origin) = (says.clone(), self.site.origin.clone());
        let builder = WebviewBuilder::new(format!("{LABEL}{number}"), WebviewUrl::External(start))
            .focused(false)
            .on_new_window(Links::hook(&self.app))
            // Asked for every server redirect too, before anything of it is loaded, and for frames.
            .on_navigation(move |url| match goes(url, &origin) {
                Goes::There => true,
                Goes::Through => {
                    through(Happens::Through);
                    false
                }
                Goes::Nowhere => {
                    tracing::warn!(scheme = url.scheme(), "the sign-in went to a page that is not Google's: refused");
                    false
                }
            });
        // It says only a load that is over: not one that failed, nor, on Linux, one that failed as the first. The others'
        // own webviews say both (`watch_loads`).
        #[cfg(target_os = "macos")]
        let builder = {
            let says = says.clone();
            builder.on_page_load(move |_, load| {
                if load.event() == tauri::webview::PageLoadEvent::Finished {
                    says(Happens::Loaded(true));
                }
            })
        };
        #[cfg(target_os = "macos")]
        let builder = match super::safari_agent() {
            Some(agent) => builder.user_agent(&agent),
            None => builder,
        };
        let builder = self.site.storage.give(builder);
        let into = window.clone();
        #[cfg(not(target_os = "macos"))]
        let hears = says.clone();
        // Its first page loads from the moment it is made, and what comes of that is heard in a later turn of the window's
        // thread: whoever listens is there by the end of this one.
        let webview = super::on_main(&window, move || {
            #[cfg(target_os = "linux")]
            let webview = super::native::add_soft(&into, builder, LogicalPosition::new(AWAY_X, 0.0), SHEET_AWAY)?;
            #[cfg(not(target_os = "linux"))]
            let webview = into.add_child(builder, LogicalPosition::new(AWAY_X, 0.0), SHEET_AWAY)?;
            #[cfg(target_os = "linux")]
            {
                super::native::draw_apart(&webview, super::native::Corners::default())?;
                linux::watch_loads(&webview, hears)?;
            }
            #[cfg(windows)]
            windows::watch_loads(&webview, hears)?;
            Ok(webview)
        })?;
        #[cfg(not(target_os = "macos"))]
        self.app.state::<Links>().watch(&webview);
        self.sheet.webview = Some(webview);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(COMES).await;
            says(Happens::Late);
        });
        Ok(())
    }

    /// The page opens anew, with what the sheet left in their store, and the Home with it.
    fn checks(&self) {
        let (app, engine, number) = (self.app.clone(), self.engine.clone(), self.sheet.number);
        engine.event(super::Event::Renewed);
        tauri::async_runtime::spawn(async move {
            let signed_in = engine.up().await == Some(true);
            tracing::info!(signed_in, "after Google's sign-in");
            let _ = engine.orders.send(Order::Sheet(Some(number), Happens::Checked(signed_in)));
            home::renew(&app);
        });
    }

    /// The page is closed: nothing writes anew what goes here.
    pub(super) async fn signs_out(&mut self) {
        self.sheet_happens(None, Happens::Cancelled);
        let went = async {
            let window = self.app.get_window("main").ok_or("no window")?;
            let nothing = Url::parse("about:blank").map_err(|error| error.to_string())?;
            let builder = self.site.storage.give(WebviewBuilder::new(LEAVING, WebviewUrl::External(nothing)).focused(false));
            let webview = window.add_child(builder, LogicalPosition::new(AWAY_X, 0.0), SIZE_AWAY).map_err(|error| error.to_string())?;
            let went = forget(&webview, theirs(&self.site.origin)).await;
            let _ = webview.close();
            went
        };
        match went.await {
            Ok(sites) => tracing::info!(sites, "signed out of YouTube Music"),
            Err(error) => {
                tracing::warn!(error, "what YouTube Music keeps did not go");
                home::stays(&self.app);
            }
        }
        home::asks(&self.app);
    }

    fn window_scale(&self) -> f64 {
        self.app.get_window("main").and_then(|window| window.scale_factor().ok()).unwrap_or(self.scale)
    }
}

/// The sheet's webview, for the tests.
#[cfg(feature = "control")]
pub fn sheet(app: &AppHandle) -> Option<Webview> {
    app.webviews().into_iter().filter_map(|(label, page)| Some((label.strip_prefix(LABEL)?.parse::<u64>().ok()?, page))).max_by_key(|(number, _)| *number).map(|(_, page)| page)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::cell::Cell;
    use std::rc::Rc;

    use gtk::glib::Error;
    use tauri::webview::Webview;
    use webkit2gtk::{LoadEvent, NetworkError, PolicyError, WebViewExt};

    use super::Happens;

    /// Refused by `goes`, or stopped: the page there was stays.
    fn was_cut(error: &Error) -> bool {
        error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) || error.matches(NetworkError::Cancelled)
    }

    /// WebKitGTK says a load failed right before it says it is over. One cut short by the next never says it is over, so
    /// a load that starts forgets it.
    pub fn watch_loads(sheet: &Webview, says: impl Fn(Happens) + Clone + Send + 'static) -> tauri::Result<()> {
        sheet.with_webview(move |webview| {
            let view = webview.inner();
            let failed = Rc::new(Cell::new(false));
            let (fails, came) = (failed.clone(), says.clone());
            view.connect_load_changed(move |_, event| match event {
                LoadEvent::Started => failed.set(false),
                LoadEvent::Finished if !failed.get() => came(Happens::Loaded(true)),
                _ => {}
            });
            view.connect_load_failed(move |_, _, _, error| {
                fails.set(true);
                if !was_cut(error) {
                    says(Happens::Loaded(false));
                }
                // WebKit's own page of the error is not for the person.
                true
            });
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_a_load_refused_or_stopped_was_cut() {
            assert!(was_cut(&Error::new(PolicyError::FrameLoadInterruptedByPolicyChange, "")));
            assert!(was_cut(&Error::new(NetworkError::Cancelled, "")));
            assert!(!was_cut(&Error::new(NetworkError::Failed, "")));
            assert!(!was_cut(&Error::new(PolicyError::CannotShowUri, "")));
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::cell::Cell;
    use std::rc::Rc;

    use tauri::webview::Webview;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContentLoadingEventArgs;
    use webview2_com::{ContentLoadingEventHandler, NavigationCompletedEventHandler};
    use windows_core::BOOL;

    use super::Happens;

    /// WebView2 puts a page of its own in the place of one that failed, and shows one that came with an error of its
    /// server's (a 403), which it does not call a success. A load refused by `goes`, or stopped, has none of them: the page
    /// there was stays. (Its status does not tell them apart: a stopped one's is a connection's that was lost.)
    pub fn watch_loads(sheet: &Webview, says: impl Fn(Happens) + Send + 'static) -> tauri::Result<()> {
        sheet.with_webview(move |webview| {
            // Whether the page now on its way is the one of an error, once there is one.
            let shown = Rc::new(Cell::new(None));
            let shows = shown.clone();
            let loading = ContentLoadingEventHandler::create(Box::new(move |_, args: Option<ICoreWebView2ContentLoadingEventArgs>| {
                let Some(args) = args else { return Ok(()) };
                let mut is_error = BOOL::default();
                // SAFETY: WebView2's own arguments, on the webview's thread.
                unsafe { args.IsErrorPage(&mut is_error)? };
                shows.set(Some(is_error.as_bool()));
                Ok(())
            }));
            let over = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                if let Some(is_error) = shown.take() {
                    says(Happens::Loaded(!is_error));
                }
                Ok(())
            }));
            let (mut loading_token, mut over_token) = (0i64, 0i64);
            // SAFETY: the WebView2 calls run on the webview's thread, where `with_webview` runs this.
            let added = unsafe {
                webview.controller().CoreWebView2().and_then(|core| {
                    core.add_ContentLoading(&loading, &mut loading_token)?;
                    core.add_NavigationCompleted(&over, &mut over_token)
                })
            };
            if let Err(error) = added {
                tracing::warn!(%error, "the sign-in's loads are not watched: it shows as one that does not come");
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_table() {
        use At::{Checking, Closed, Failed, Open, Opening};
        let table = [
            (Happens::Asked, [(Opening, Do::Open), (Opening, Do::Nothing), (Open, Do::Nothing), (Checking, Do::Nothing), (Opening, Do::Open)]),
            (Happens::Cancelled, [(Closed, Do::Close); 5]),
            (Happens::Loaded(true), [(Closed, Do::Nothing), (Open, Do::Show), (Open, Do::Nothing), (Checking, Do::Nothing), (Failed, Do::Nothing)]),
            (Happens::Loaded(false), [(Closed, Do::Nothing), (Failed, Do::Close), (Failed, Do::Close), (Checking, Do::Nothing), (Failed, Do::Nothing)]),
            (Happens::Late, [(Closed, Do::Nothing), (Failed, Do::Close), (Open, Do::Nothing), (Checking, Do::Nothing), (Failed, Do::Nothing)]),
            (Happens::Through, [(Closed, Do::Nothing), (Checking, Do::Check), (Checking, Do::Check), (Checking, Do::Nothing), (Failed, Do::Nothing)]),
            (Happens::Checked(true), [(Closed, Do::Nothing), (Opening, Do::Nothing), (Open, Do::Nothing), (Closed, Do::Nothing), (Failed, Do::Nothing)]),
            (Happens::Checked(false), [(Closed, Do::Nothing), (Opening, Do::Nothing), (Open, Do::Nothing), (Failed, Do::Nothing), (Failed, Do::Nothing)]),
        ];
        for (happens, row) in table {
            for (at, expected) in [Closed, Opening, Open, Checking, Failed].into_iter().zip(row) {
                assert_eq!(next(at, happens), expected, "{happens:?} to a sheet that is {at:?}");
            }
        }
    }

    #[test]
    fn it_shows_googles_and_youtubes_pages_and_stops_at_youtube_music() {
        let to = |url: &str| goes(&Url::parse(url).unwrap(), "https://music.youtube.com");
        for url in [SIGN_IN_URL, "https://accounts.google.com/v3/signin/challenge/pwd?x=1", "https://accounts.google.com.br/accounts/SetSID", "https://accounts.youtube.com/accounts/SetSID", "https://www.youtube.com/signin?next=https%3A%2F%2Fmusic.youtube.com%2F", "about:blank", "about:srcdoc"] {
            assert_eq!(to(url), Goes::There, "{url}");
        }
        for url in ["https://music.youtube.com/", "https://music.youtube.com/?cbrd=1"] {
            assert_eq!(to(url), Goes::Through, "{url}");
        }
        for url in ["http://accounts.google.com/", "https://google.com.evil.example/", "https://tauri.localhost/", "http://127.0.0.1:17915/", "tauri://localhost/", "file:///etc/hosts", "data:text/html,x", "https://127.0.0.1/"] {
            assert_eq!(to(url), Goes::Nowhere, "{url}");
        }
        // The fake's, only where the page is the fake's too.
        let fake = goes(&Url::parse("http://localhost:17915/signin").unwrap(), "http://127.0.0.1:17915");
        assert_eq!(fake, if cfg!(feature = "control") { Goes::There } else { Goes::Nowhere });
        assert_eq!(goes(&Url::parse("http://127.0.0.1:17915/").unwrap(), "http://127.0.0.1:17915"), Goes::Through);
    }

    #[test]
    fn whose_sites_are_googles() {
        for site in ["google.com", ".google.com", "accounts.google.com", "google.com.br", "www.google.co.jp", "google.de", "google.cat", "google.accounts.google.com", "youtube.com", "www.youtube.com", "youtube-nocookie.com", "YouTube.com."] {
            assert!(is_google_or_youtube(site), "{site}");
        }
        for site in ["", "google", "notgoogle.com", "notyoutube.com", "google.evil.example", "google.dev", "accounts.google.xyz", "google.com.evil.example", "googlevideo.com", "google..com", "accounts.google.evil.example", "youtube.com.evil.example"] {
            assert!(!is_google_or_youtube(site), "{site}");
        }
    }

    #[test]
    fn signing_out_takes_only_googles_and_youtubes() {
        let real = theirs("https://music.youtube.com");
        assert!(real("youtube.com") && real("google.com.br") && !real("127.0.0.1") && !real("example.com"));
        assert_eq!(theirs("http://127.0.0.1:17915")("127.0.0.1"), cfg!(feature = "control"));
    }

    #[test]
    fn it_takes_the_keyboard_once_it_has_a_place_and_moves_with_the_scale() {
        let rect = Rect { x: 10.0, y: 20.0, width: 400.0, height: 500.0 };
        let at = |scale: f64| bounds(rect, scale).unwrap();
        let shown = || Sheet { at: At::Open, owes_focus: true, ..Sheet::default() };
        // Google's page came before its place was known.
        let mut sheet = shown();
        assert_eq!(sheet.goes(1.0), None);
        sheet.rect = Some(rect);
        assert_eq!(sheet.goes(1.0), Some((at(1.0), true)));
        assert_eq!(sheet.goes(2.0), Some((at(2.0), false)), "another monitor");
        // Or after it.
        let mut sheet = Sheet { rect: Some(rect), ..shown() };
        assert_eq!(sheet.goes(1.0), Some((at(1.0), true)));
        // While it loads it has that size already, out of sight, and the keyboard is not its own.
        let mut sheet = Sheet { at: At::Opening, rect: Some(rect), owes_focus: true, ..Sheet::default() };
        assert_eq!(sheet.goes(2.0), Some((Bounds { x: -8000, ..at(2.0) }, false)));
        sheet.at = At::Open;
        assert_eq!(sheet.goes(2.0), Some((at(2.0), true)));
        for at in [At::Closed, At::Checking, At::Failed] {
            assert_eq!(Sheet { at, rect: Some(rect), ..Sheet::default() }.goes(1.0), None, "{at:?}");
        }
    }
}
