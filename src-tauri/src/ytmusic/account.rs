//! Signing in to YouTube Music: Google's own page, in a sheet of ours over Linea's Home. It is a webview like the page's,
//! over the same store and with nothing of ours in it: Linea never reads a field, a page or a cookie of it. All it knows
//! is where the sheet goes. As Google sends it on to YouTube Music it is over, and never gets there: the page opens
//! anew, and it says whether there is an account now.
//!
//! The same sheet has YouTube's question of consent, which who has no account is asked in the European Union before any page
//! is given (`driver.rs` finds it). The person answers it, one way or the other, and nobody for them.
use std::time::Duration;

use tauri::webview::{Webview, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Position, Size, Url, WebviewUrl};

use super::forget::{forget, Theirs};
use super::place::{bounds, Bounds, Rect};
use super::{home, Order, Waits, Worker, AWAY_X};
use crate::app_state::AppContext;
use crate::player::window::Links;

/// Google's sign-in for YouTube, and from there on to YouTube Music, as it was measured in the sheet.
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
/// `{ at: "closed" | "opening" | "open" | "failed" | "company", of: "account" | "consent" }`, only to `main`, at every change.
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
    /// The account signs in on a page of its company's or school's, which the sheet does not open.
    Company,
}

/// What the sheet is for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Of {
    #[default]
    Account,
    /// YouTube's question, on this page.
    Consent(Url),
}

impl Of {
    fn name(&self) -> &'static str {
        match self {
            Of::Account => "account",
            Of::Consent(_) => "consent",
        }
    }
}

impl At {
    fn name(self) -> &'static str {
        match self {
            At::Closed => "closed",
            At::Opening | At::Checking => "opening",
            At::Open => "open",
            At::Failed => "failed",
            At::Company => "company",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happens {
    /// The person wants to sign in.
    Asked,
    /// YouTube's question is to be put to the person.
    Consent,
    /// The same once more, after it did not go through.
    Again,
    Cancelled,
    /// A page of the sheet came, or did not.
    Loaded(bool),
    /// Google's page had [`COMES`].
    Late,
    /// Google sent the sheet on to YouTube Music.
    Through,
    /// Its page, and no frame of it, went to a site that is neither Google's nor YouTube's. From YouTube's question too, which
    /// has a way to sign in.
    Elsewhere,
    /// Whether the page is as the sheet was to leave it: with an account, or only there at all, after the question.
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
        (Happens::Asked, At::Closed | At::Failed | At::Company) | (Happens::Again, At::Failed | At::Company) => (At::Opening, Do::Open),
        // Also of who was let in just now. A sheet that shows something else stays: they are at it.
        (Happens::Consent, At::Closed | At::Failed | At::Checking) => (At::Opening, Do::Open),
        (Happens::Cancelled, _) => (At::Closed, Do::Close),
        (Happens::Loaded(true), At::Opening) => (At::Open, Do::Show),
        (Happens::Loaded(false), At::Opening | At::Open) | (Happens::Late, At::Opening) => (At::Failed, Do::Close),
        (Happens::Through, At::Opening | At::Open) => (At::Checking, Do::Check),
        (Happens::Elsewhere, At::Opening | At::Open) => (At::Company, Do::Close),
        (Happens::Checked(true), At::Checking) => (At::Closed, Do::Nothing),
        (Happens::Checked(false), At::Checking) => (At::Failed, Do::Nothing),
        (Happens::Asked | Happens::Consent | Happens::Again | Happens::Loaded(_) | Happens::Late | Happens::Through | Happens::Elsewhere | Happens::Checked(_), _) => (at, Do::Nothing),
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
    /// To the page of another site: where a company's or a school's account signs in (Okta, Azure).
    Elsewhere,
    Nowhere,
}

fn goes(url: &Url, origin: &str) -> Goes {
    if url.origin().ascii_serialization() == origin {
        return Goes::Through;
    }
    let is_fake = cfg!(feature = "control") && origin.starts_with("http:");
    let there = match url.scheme() {
        "https" => url.host_str().is_some_and(is_google_or_youtube),
        // The fake's pages.
        "http" => is_fake && matches!(url.host_str(), Some("127.0.0.1" | "localhost")),
        "about" => matches!(url.path(), "blank" | "srcdoc"),
        _ => false,
    };
    if there {
        Goes::There
    } else if url.scheme() == "https" || is_fake && url.scheme() == "http" {
        Goes::Elsewhere
    } else {
        Goes::Nowhere
    }
}

/// Whether the sheet lets it go there, and what that says of the sheet. Only where its page goes says anything: a frame in it is
/// the page's own business, whatever site it is of. `is_page`: whether the page itself goes, `None` where the system does not
/// say. There the page is let go to another site, and told by its own address once the system vouches for it
/// (`linux::watch_loads`): of one refused there would be no telling whose it was.
fn answer(goes: Goes, is_page: Option<bool>) -> (bool, Option<Happens>) {
    match (goes, is_page) {
        (Goes::There, _) | (Goes::Through | Goes::Elsewhere, Some(false)) | (Goes::Elsewhere, None) => (true, None),
        (Goes::Through, Some(true) | None) => (false, Some(Happens::Through)),
        (Goes::Elsewhere, Some(true)) => (false, Some(Happens::Elsewhere)),
        (Goes::Nowhere, _) => (false, None),
    }
}

/// Whether it is the page itself that asks to go somewhere now, in `on_navigation`. WebView2 asks for nothing else there.
#[cfg(windows)]
fn is_page() -> Option<bool> {
    Some(true)
}
#[cfg(target_os = "macos")]
use macos::is_page;
/// WebKitGTK asks for a frame as for the page, with nothing that tells them apart.
#[cfg(target_os = "linux")]
fn is_page() -> Option<bool> {
    None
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

/// What the sheet was for, from its first page: it did not go through.
#[tauri::command]
pub fn music_sign_in_again(app: AppHandle) {
    told(&app, Happens::Again);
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
    of: Of,
    /// Who waits for the page itself by what the person pressed, while its question is theirs to answer.
    waiting: Vec<Waits>,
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
            At::Closed | At::Checking | At::Failed | At::Company => None,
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
        if (happens, act) == (Happens::Asked, Do::Open) {
            self.sheet.of = Of::Account;
        }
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
                self.waiting.append(&mut self.sheet.waiting);
                self.checks();
            }
        }
        if at == At::Closed {
            unanswered(self.sheet.waiting.drain(..));
        }
        if at != was {
            let (at, of) = (at.name(), self.sheet.of.name());
            tracing::info!(at, of, "the sheet of Google's pages");
            let _ = self.app.emit_to("main", SIGN_IN_EVENT, serde_json::json!({ "at": at, "of": of }));
        }
    }

    /// YouTube asks for the person's consent first, on `page` ([`super::driver::Effect::Consent`]). The sheet puts it to them
    /// when they asked for what only YouTube Music gives (`opens`), and never because a screen of Linea's opened: a song, or a
    /// press on Home, leads to it again. Whoever waits by that press waits for the answer too.
    pub(super) fn consent(&mut self, page: Url, opens: bool) {
        tracing::info!(opens, "YouTube asks for the person's consent first");
        let happens = match (self.sheet.at, &self.sheet.of) {
            // Answered just now: the answer did not stay, and asking on and on would lead nowhere.
            (At::Checking, Of::Consent(_)) => Some(Happens::Checked(false)),
            (At::Checking, Of::Account) => Some(Happens::Consent),
            _ => opens.then_some(Happens::Consent),
        };
        if let Some(happens) = happens {
            if happens == Happens::Consent && next(self.sheet.at, happens).1 == Do::Open {
                self.sheet.of = Of::Consent(page);
            }
            self.sheet_happens(None, happens);
        }
        let is_there = self.sheet.at != At::Closed && self.sheet.of != Of::Account;
        let (stay, go): (Vec<_>, Vec<_>) = self.waiting.drain(..).partition(|who| is_there && who.pressed);
        self.sheet.waiting.extend(stay);
        unanswered(go);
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
        let start = match &self.sheet.of {
            Of::Account => Url::parse(&starts(&self.site.origin)).map_err(tauri::Error::InvalidUrl)?,
            Of::Consent(page) => page.clone(),
        };
        let says = {
            let orders = self.engine.orders.clone();
            move |happens| drop(orders.send(Order::Sheet(Some(number), happens)))
        };
        let lets = {
            let (went, origin) = (says.clone(), self.site.origin.clone());
            move |url: &Url, is_page: Option<bool>| {
                let to = goes(url, &origin);
                let (lets, happens) = answer(to, is_page);
                match (to, happens) {
                    (_, Some(Happens::Elsewhere)) => tracing::warn!("the sign-in went to a page that is not Google's: refused"),
                    (Goes::Nowhere, _) => tracing::warn!(scheme = url.scheme(), "the sheet was sent to what is no page: refused"),
                    _ => {}
                }
                if let Some(happens) = happens {
                    went(happens);
                }
                lets
            }
        };
        #[cfg(target_os = "linux")]
        let page_goes = lets.clone();
        let builder = WebviewBuilder::new(format!("{LABEL}{number}"), WebviewUrl::External(start))
            .focused(false)
            .on_new_window(Links::hook(&self.app))
            // Asked for every server redirect too, before anything of it is loaded, and for frames.
            .on_navigation(move |url| lets(url, is_page()));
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
                linux::watch_loads(&webview, hears, move |url| page_goes(url, Some(true)))?;
            }
            #[cfg(windows)]
            windows::watch_loads(&webview, hears)?;
            #[cfg(target_os = "macos")]
            macos::tell_frames(&webview)?;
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

    /// The page opens anew, with what the sheet left in their store, and the Home with it. A song that waited for it plays.
    fn checks(&self) {
        let (app, engine, number, signs_in) = (self.app.clone(), self.engine.clone(), self.sheet.number, self.sheet.of == Of::Account);
        engine.event(super::Event::Renewed);
        app.state::<AppContext>().player.go_on();
        tauri::async_runtime::spawn(async move {
            let came = engine.up(false).await;
            tracing::info!(?came, "after Google's page");
            if came == Err("consent") {
                return; // the sheet knows ([`Worker::consent`])
            }
            let _ = engine.orders.send(Order::Sheet(Some(number), Happens::Checked(if signs_in { came == Ok(true) } else { came.is_ok() })));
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
        home::asks(&self.app, false);
    }

    fn window_scale(&self) -> f64 {
        self.app.get_window("main").and_then(|window| window.scale_factor().ok()).unwrap_or(self.scale)
    }
}

/// They are told that YouTube's question has no answer.
fn unanswered(who: impl IntoIterator<Item = Waits>) {
    for who in who {
        let _ = who.tells.send(Err("consent")); // who no longer waits is not told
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
    use tauri::Url;
    use webkit2gtk::{LoadEvent, NetworkError, PolicyError, WebViewExt};

    use super::Happens;

    /// Refused by `goes`, or stopped: the page there was stays.
    fn was_cut(error: &Error) -> bool {
        error.matches(PolicyError::FrameLoadInterruptedByPolicyChange) || error.matches(NetworkError::Cancelled)
    }

    /// WebKitGTK says a load failed right before it says it is over. One cut short by the next never says it is over, so
    /// a load that starts forgets it. All of this is of the page itself, never of a frame.
    ///
    /// `lets` is asked for the page's own address wherever WebKitGTK vouches for it: where its server sends it on to, where it
    /// came, and where it failed. Not as it starts: of a load the page began by itself, `uri` is still the address before it
    /// (`isActiveURIChangeBlocked` in WebKitWebView.cpp).
    pub fn watch_loads(sheet: &Webview, says: impl Fn(Happens) + Clone + Send + 'static, lets: impl Fn(&Url) -> bool + Send + 'static) -> tauri::Result<()> {
        sheet.with_webview(move |webview| {
            let view = webview.inner();
            let failed = Rc::new(Cell::new(false));
            let (fails, came) = (failed.clone(), says.clone());
            let lets = Rc::new(lets);
            let lets_fail = lets.clone();
            view.connect_load_changed(move |view, event| {
                if event == LoadEvent::Finished {
                    if !failed.get() {
                        came(Happens::Loaded(true));
                    }
                    return;
                }
                if event == LoadEvent::Started {
                    failed.set(false);
                    return;
                }
                let address = view.uri().and_then(|address| Url::parse(&address).ok());
                if address.is_some_and(|address| !lets(&address)) {
                    failed.set(true);
                    view.stop_loading();
                }
            });
            view.connect_load_failed(move |_, _, address, error| {
                fails.set(true);
                // A company's site that does not answer, as inside its own network alone, is a company's all the same.
                if !was_cut(error) && Url::parse(address).ok().is_none_or(|address| lets_fail(&address)) {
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

/// WebKit says whose navigation it asks for, and wry does not pass it on: its delegate is heard first, in the sheet alone.
#[cfg(target_os = "macos")]
mod macos {
    use std::cell::Cell;

    use block2::Block;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
    use objc2::{msg_send, sel};
    use objc2_web_kit::WKNavigationActionPolicy;
    use tauri::webview::Webview;

    const NAME: &std::ffi::CStr = c"LineaSheetNavigationDelegate";

    thread_local! {
        /// Whether the navigation asked for now is the page's. WebKit asks on the main thread alone, one at a time.
        static ASKS: Cell<Option<bool>> = const { Cell::new(None) };
    }

    pub fn is_page() -> Option<bool> {
        ASKS.get()
    }

    type Decide = Block<dyn Fn(WKNavigationActionPolicy)>;

    /// `webView:decidePolicyForNavigationAction:decisionHandler:`, with wry's own inside it.
    unsafe extern "C-unwind" fn asked(this: *mut AnyObject, _: Sel, page: *mut AnyObject, action: *mut AnyObject, decide: *mut Decide) {
        // SAFETY: WebKit's own arguments, live for the call and given on as they came; `this` is of the class made in
        // `tell_frames`, whose superclass is wry's.
        unsafe {
            // None is a new window's, which is no page of the sheet's: `on_new_window` is asked for it.
            let frame: Option<Retained<AnyObject>> = msg_send![action, targetFrame];
            ASKS.set(Some(frame.is_some_and(|frame| msg_send![&*frame, isMainFrame])));
            let ours = AnyClass::get(NAME).expect("the class of this very object");
            let wrys = ours.superclass().expect("made with one");
            let () = msg_send![super(this, wrys), webView: page, decidePolicyForNavigationAction: action, decisionHandler: decide];
        }
        ASKS.set(None);
    }

    pub fn tell_frames(sheet: &Webview) -> tauri::Result<()> {
        sheet.with_webview(|webview| {
            // SAFETY: a live WKWebView, on the main thread. The class adds no variable to wry's, and its one method has the
            // very types of the one it takes the place of.
            unsafe {
                let page: *mut AnyObject = webview.inner().cast();
                let delegate: Option<Retained<AnyObject>> = msg_send![page, navigationDelegate];
                let Some(delegate) = delegate else {
                    return tracing::warn!("the sheet has no delegate: a company's account is not told");
                };
                let ours = AnyClass::get(NAME).or_else(|| {
                    let mut class = ClassBuilder::new(NAME, delegate.class())?;
                    class.add_method(sel!(webView:decidePolicyForNavigationAction:decisionHandler:), asked as unsafe extern "C-unwind" fn(_, _, _, _, _));
                    Some(class.register())
                });
                if let Some(ours) = ours {
                    AnyObject::set_class(&delegate, ours);
                }
            }
        })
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
        use At::{Checking, Closed, Company, Failed, Open, Opening};
        const NO: Do = Do::Nothing;
        let states = [Closed, Opening, Open, Checking, Failed, Company];
        let opens = (Opening, Do::Open);
        let table = [
            (Happens::Asked, [opens, (Opening, NO), (Open, NO), (Checking, NO), opens, opens]),
            (Happens::Consent, [opens, (Opening, NO), (Open, NO), opens, opens, (Company, NO)]),
            (Happens::Again, [(Closed, NO), (Opening, NO), (Open, NO), (Checking, NO), opens, opens]),
            (Happens::Cancelled, [(Closed, Do::Close); 6]),
            (Happens::Loaded(true), [(Closed, NO), (Open, Do::Show), (Open, NO), (Checking, NO), (Failed, NO), (Company, NO)]),
            (Happens::Loaded(false), [(Closed, NO), (Failed, Do::Close), (Failed, Do::Close), (Checking, NO), (Failed, NO), (Company, NO)]),
            (Happens::Late, [(Closed, NO), (Failed, Do::Close), (Open, NO), (Checking, NO), (Failed, NO), (Company, NO)]),
            (Happens::Through, [(Closed, NO), (Checking, Do::Check), (Checking, Do::Check), (Checking, NO), (Failed, NO), (Company, NO)]),
            (Happens::Elsewhere, [(Closed, NO), (Company, Do::Close), (Company, Do::Close), (Checking, NO), (Failed, NO), (Company, NO)]),
            (Happens::Checked(true), [(Closed, NO), (Opening, NO), (Open, NO), (Closed, NO), (Failed, NO), (Company, NO)]),
            (Happens::Checked(false), [(Closed, NO), (Opening, NO), (Open, NO), (Failed, NO), (Failed, NO), (Company, NO)]),
        ];
        for (happens, row) in table {
            for (at, expected) in states.into_iter().zip(row) {
                assert_eq!(next(at, happens), expected, "{happens:?} to a sheet that is {at:?}");
            }
        }
    }

    #[test]
    fn it_shows_googles_and_youtubes_pages_and_stops_at_youtube_music() {
        let to = |url: &str| goes(&Url::parse(url).unwrap(), "https://music.youtube.com");
        for url in [SIGN_IN_URL, "https://consent.youtube.com/save?continue=https%3A%2F%2Fmusic.youtube.com%2F", "https://accounts.google.com/v3/signin/challenge/pwd?x=1", "https://accounts.google.com.br/accounts/SetSID", "https://accounts.youtube.com/accounts/SetSID", "https://www.youtube.com/signin?next=https%3A%2F%2Fmusic.youtube.com%2F", "about:blank", "about:srcdoc"] {
            assert_eq!(to(url), Goes::There, "{url}");
        }
        for url in ["https://music.youtube.com/", "https://music.youtube.com/?cbrd=1"] {
            assert_eq!(to(url), Goes::Through, "{url}");
        }
        for url in ["https://company.okta.example/app/google/sso/saml?SAMLRequest=x", "https://login.microsoftonline.com/x/saml2", "https://google.com.evil.example/", "https://notgstatic.com/", "https://tauri.localhost/", "https://127.0.0.1/", "https://www.gstatic.com/x"] {
            assert_eq!(to(url), Goes::Elsewhere, "{url}");
        }
        for url in ["http://accounts.google.com/", "http://127.0.0.1:17915/", "tauri://localhost/", "file:///etc/hosts", "data:text/html,x"] {
            assert_eq!(to(url), Goes::Nowhere, "{url}");
        }
        // The fake's, only where the page is the fake's too.
        let fake = goes(&Url::parse("http://localhost:17915/signin").unwrap(), "http://127.0.0.1:17915");
        assert_eq!(fake, if cfg!(feature = "control") { Goes::There } else { Goes::Nowhere });
        assert_eq!(goes(&Url::parse("http://127.0.0.1:17915/").unwrap(), "http://127.0.0.1:17915"), Goes::Through);
    }

    #[test]
    fn only_where_the_page_itself_goes_says_anything_of_the_sheet() {
        let [page, frame, unsaid] = [Some(true), Some(false), None];
        let table = [
            (Goes::There, [(true, None), (true, None), (true, None)]),
            (Goes::Through, [(false, Some(Happens::Through)), (true, None), (false, Some(Happens::Through))]),
            // Unsaid, it goes, and the page's own address says it as the page (`linux::watch_loads`).
            (Goes::Elsewhere, [(false, Some(Happens::Elsewhere)), (true, None), (true, None)]),
            (Goes::Nowhere, [(false, None), (false, None), (false, None)]),
        ];
        for (goes, row) in table {
            for (is_page, expected) in [page, frame, unsaid].into_iter().zip(row) {
                assert_eq!(answer(goes, is_page), expected, "{goes:?}, the page: {is_page:?}");
            }
        }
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
        for at in [At::Closed, At::Checking, At::Failed, At::Company] {
            assert_eq!(Sheet { at, rect: Some(rect), ..Sheet::default() }.goes(1.0), None, "{at:?}");
        }
    }
}
