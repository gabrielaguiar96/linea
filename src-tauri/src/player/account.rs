//! Signing in to YouTube inside Linea (docs/plans/2026-12-17-youtube-premium-login.md): the rules,
//! pure, and the mark. The window and the data removal live in `player::premium`.
//!
//! The app never reads a field, a page, a password or a cookie of the sign-in: it only watches the
//! window's top-level URL, and the session lives only in the webview's data store. The mark says only
//! that the person signed in through Linea, nothing about the account.
use std::io;
use std::path::{Path, PathBuf};

use tauri::Url;

use crate::settings::config_dir;

/// YouTube's own sign-in, as the owner's test on 2026-12-17 used it (Google accepted it with the
/// webview's own user agent): Google's sign-in for the `youtube` service, back to YouTube's home.
pub const SIGNIN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fwww.youtube.com%252F";

/// Where YouTube lands once signed in.
pub const YOUTUBE_HOME: &str = "https://www.youtube.com/";

/// The page the sign-in window opens, and the page that ends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInEnds {
    /// The window opens it; a top-level load of its origin (the account pages) must come before the end.
    pub start: Url,
    /// The end: a finished top-level load of its origin at exactly the path `/`.
    pub home: Url,
}

impl SignInEnds {
    /// YouTube's: Google's account pages, then YouTube's home.
    pub fn youtube() -> Self {
        Self { start: Url::parse(SIGNIN_URL).expect("a valid URL"), home: Url::parse(YOUTUBE_HOME).expect("a valid URL") }
    }
}

/// The one rule for "the sign-in is over", from what the window reports of its own loads (never a
/// page, a field or a cookie): a navigation through the account pages' origin, then a top-level load
/// of the home's origin at exactly `/` that loaded. Not `/signin` (YouTube's step that sets its
/// cookies and sends on), not another host, not before the account pages, not a load that failed.
/// It ends once: after that, nothing ends it again.
///
/// Its inputs, per webview (wry 0.58.2):
/// - [`SignInWatch::navigation`]: `on_navigation`, which every webview asks for the window's first
///   load and for each server redirect (macOS `decidePolicyForNavigationAction`, Linux `decide-policy`,
///   Windows `NavigationStarting`), so a sign-in that Google answers with redirects only (a Google
///   session already in the store: `ServiceLogin` → `youtube.com/signin` → `/`) still passes the
///   account pages. macOS and Linux also ask it for subframes: a subframe can only mark the account
///   pages seen, which the window's first load already did.
/// - [`SignInWatch::loaded`]: the end of a top-level load and whether it loaded. wry's `on_page_load`
///   reports `Finished` for a failed load too on Linux (`load-changed` after `load-failed`) and
///   Windows (`NavigationCompleted`), so the window adds what wry leaves out (`player::premium`).
#[derive(Debug, Clone)]
pub struct SignInWatch {
    ends: SignInEnds,
    accounts_seen: bool,
    done: bool,
}

impl SignInWatch {
    pub fn new(ends: SignInEnds) -> Self {
        Self { ends, accounts_seen: false, done: false }
    }

    /// The window navigates to `url` (its first load, a redirect, a link; a subframe on macOS and Linux).
    pub fn navigation(&mut self, url: &Url) {
        if url.origin() == self.ends.start.origin() {
            self.accounts_seen = true;
        }
    }

    /// A top-level load of `url` ended, `ok` when it loaded: `true` exactly once, when it ends the
    /// sign-in.
    pub fn loaded(&mut self, url: &Url, ok: bool) -> bool {
        if self.done || !ok {
            return false;
        }
        if self.accounts_seen && url.origin() == self.ends.home.origin() && url.path() == "/" {
            self.done = true;
            return true;
        }
        self.navigation(url);
        false
    }
}

/// A site whose data signing out removes: YouTube's (`youtube.com`, `youtube-nocookie.com`) and
/// Google's (`google.com` and every `google.<country>`, `google.co.<country>`, `google.com.<country>`,
/// where Google's sign-in also sets its cookies), with any subdomain. `site` is a registrable domain or
/// a host, as a data record names it (`youtube.com`), or a cookie's domain (`.google.com.br`).
pub fn is_google_or_youtube(site: &str) -> bool {
    let site = site.trim().trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = site.split('.').collect();
    if labels.iter().any(|label| label.is_empty()) {
        return false;
    }
    for youtube in ["youtube.com", "youtube-nocookie.com"] {
        if site == youtube || site.ends_with(&format!(".{youtube}")) {
            return true;
        }
    }
    // `google` followed by a public suffix of Google's: one label (`com`, `de`), or `co`/`com` and a
    // two-letter country (`co.uk`, `com.br`).
    // The last `google` label: `google.accounts.google.com` is Google's (`accounts.google.com`).
    labels.iter().rposition(|label| *label == "google").is_some_and(|at| match &labels[at + 1..] {
        [tld] => is_tld(tld),
        [second, country] => matches!(*second, "co" | "com") && country.len() == 2 && is_tld(country),
        _ => false,
    })
}

fn is_tld(label: &str) -> bool {
    (2..=3).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_lowercase())
}

/// Whether signing out removes `site`'s data: Google's and YouTube's, plus the `extra` hosts a control
/// build's test signs in to (its local fakes; none in a release build).
pub fn signed_in_data(site: &str, extra: &[String]) -> bool {
    let bare = site.trim().trim_start_matches('.');
    is_google_or_youtube(site) || extra.iter().any(|host| host.eq_ignore_ascii_case(bare))
}

/// Google's and YouTube's origins whose storage (local storage, IndexedDB, cache storage, service
/// workers) signing out clears on Windows, where WebView2 clears storage by origin, not by site:
/// the ones the embed and the sign-in use, each cookie domain signing out removed (`google.com.br` →
/// `https://google.com.br`, `https://www.google.com.br`), and `extra`'s (a control build's fakes).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn storage_origins(cookie_domains: &[String], extra: &[Url]) -> Vec<String> {
    const KNOWN: [&str; 13] = [
        "https://www.youtube.com",
        "https://youtube.com",
        "https://m.youtube.com",
        "https://music.youtube.com",
        "https://accounts.youtube.com",
        "https://consent.youtube.com",
        "https://www.youtube-nocookie.com",
        "https://accounts.google.com",
        "https://www.google.com",
        "https://google.com",
        "https://consent.google.com",
        "https://myaccount.google.com",
        "https://ogs.google.com",
    ];
    let mut origins: std::collections::BTreeSet<String> = KNOWN.iter().map(|origin| origin.to_string()).collect();
    for domain in cookie_domains {
        let domain = domain.trim().trim_start_matches('.').to_ascii_lowercase();
        if !is_google_or_youtube(&domain) {
            continue;
        }
        origins.insert(format!("https://{domain}"));
        if !domain.starts_with("www.") {
            origins.insert(format!("https://www.{domain}"));
        }
    }
    origins.extend(extra.iter().map(|url| url.origin().ascii_serialization()));
    origins.into_iter().collect()
}

/// The mark: the person signed in to YouTube through Linea. Only the fact, in the config dir.
pub fn mark_path() -> PathBuf {
    config_dir().join("youtube-signed-in")
}

pub fn is_marked(path: &Path) -> bool {
    path.is_file()
}

pub fn mark(path: &Path) -> io::Result<()> {
    crate::settings::write_atomic(path, b"")
}

/// No mark is nothing to do.
pub fn unmark(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    /// A watch fed as the window feeds it: each URL first navigated to, then loaded.
    fn visit(watch: &mut SignInWatch, url: &str) -> bool {
        let url = Url::parse(url).unwrap();
        watch.navigation(&url);
        watch.loaded(&url, true)
    }

    /// The sign-in as the owner's test saw it: identifier, password, two-step, then YouTube.
    #[test]
    fn the_sign_in_ends_on_youtubes_home_after_the_account_pages() {
        let mut watch = SignInWatch::new(SignInEnds::youtube());
        assert!(!visit(&mut watch, SIGNIN_URL));
        for step in ["https://accounts.google.com/v3/signin/identifier?x=1", "https://accounts.google.com/v3/signin/challenge/pwd", "https://accounts.google.com/v3/signin/challenge/dp"] {
            assert!(!visit(&mut watch, step), "{step}");
        }
        watch.navigation(&url("https://www.youtube.com/signin?action_handle_signin=true&app=desktop"));
        assert!(!watch.loaded(&url("https://www.youtube.com/signin?action_handle_signin=true"), true), "YouTube's step that sets its cookies");
        watch.navigation(&url(YOUTUBE_HOME));
        assert!(watch.loaded(&url("https://www.youtube.com/?app=desktop"), true));
    }

    /// A Google session already in the store: Google answers `ServiceLogin` with a redirect, YouTube
    /// its `/signin` with another, and the only loads the window reports are YouTube's home.
    #[test]
    fn already_signed_in_to_google_the_redirects_alone_end_it() {
        let mut watch = SignInWatch::new(SignInEnds::youtube());
        for hop in [SIGNIN_URL, "https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next=https%3A%2F%2Fwww.youtube.com%2F", YOUTUBE_HOME] {
            watch.navigation(&url(hop));
        }
        assert!(watch.loaded(&url(YOUTUBE_HOME), true));
    }

    #[test]
    fn it_ends_once() {
        let mut watch = SignInWatch::new(SignInEnds::youtube());
        visit(&mut watch, SIGNIN_URL);
        assert!(visit(&mut watch, YOUTUBE_HOME));
        assert!(!visit(&mut watch, YOUTUBE_HOME), "a reload of the home");
        visit(&mut watch, SIGNIN_URL);
        assert!(!visit(&mut watch, YOUTUBE_HOME), "a second pass through Google");
    }

    /// WebView2 and WebKitGTK report the end of a load that failed: that is never the end.
    #[test]
    fn a_failed_load_of_the_home_does_not_end_it() {
        let mut watch = SignInWatch::new(SignInEnds::youtube());
        visit(&mut watch, SIGNIN_URL);
        watch.navigation(&url(YOUTUBE_HOME));
        assert!(!watch.loaded(&url(YOUTUBE_HOME), false));
        assert!(watch.loaded(&url(YOUTUBE_HOME), true), "the reload that loads");
    }

    #[test]
    fn only_youtubes_home_after_google_ends_it() {
        let ends = SignInEnds::youtube();
        assert!(!SignInWatch::new(ends.clone()).loaded(&url(YOUTUBE_HOME), true), "never through the account pages");
        let after_google = |end: &str| {
            let mut watch = SignInWatch::new(ends.clone());
            visit(&mut watch, "https://accounts.google.com/v3/signin/identifier");
            visit(&mut watch, end)
        };
        assert!(after_google(YOUTUBE_HOME));
        for not_the_end in [
            "https://www.youtube.com/signin",
            "https://www.youtube.com/watch?v=x",
            "https://m.youtube.com/",
            "https://music.youtube.com/",
            "http://www.youtube.com/",
            "https://www.youtube.com:8443/",
            "https://accounts.google.com/",
            "https://www.google.com/",
            "https://evil.example/",
        ] {
            assert!(!after_google(not_the_end), "{not_the_end}");
        }
    }

    /// The control build's test runs the same rule on its local fakes.
    #[test]
    fn the_rule_follows_its_ends() {
        let ends = SignInEnds { start: url("http://localhost:47915/ServiceLogin?continue=x"), home: url("http://127.0.0.1:47915/") };
        let mut watch = SignInWatch::new(ends);
        assert!(!visit(&mut watch, "http://127.0.0.1:47915/"), "the home before the account page");
        assert!(!visit(&mut watch, "http://localhost:47915/ServiceLogin?continue=x"));
        assert!(!visit(&mut watch, "http://127.0.0.1:47915/signin"));
        assert!(visit(&mut watch, "http://127.0.0.1:47915/"));
    }

    #[test]
    fn the_rule_holds_when_both_ends_share_an_origin() {
        let ends = SignInEnds { start: url("http://127.0.0.1:47915/ServiceLogin"), home: url("http://127.0.0.1:47915/") };
        let mut watch = SignInWatch::new(ends);
        assert!(!watch.loaded(&url("http://127.0.0.1:47915/"), true), "the home before the account page");
        assert!(!visit(&mut watch, "http://127.0.0.1:47915/ServiceLogin"));
        assert!(!visit(&mut watch, "http://127.0.0.1:47915/signin"));
        assert!(visit(&mut watch, "http://127.0.0.1:47915/"));
    }

    #[test]
    fn signing_out_removes_googles_and_youtubes_sites_only() {
        for site in [
            "youtube.com",
            ".youtube.com",
            "www.youtube.com",
            "accounts.youtube.com",
            "youtube-nocookie.com",
            "google.com",
            ".google.com",
            "accounts.google.com",
            "google.com.br",
            ".google.com.br",
            "google.co.uk",
            "google.de",
            "Google.COM",
            "google.accounts.google.com",
            "www.google.co.jp",
        ] {
            assert!(is_google_or_youtube(site), "{site}");
        }
        for site in [
            "notgoogle.com",
            "google.evil.example",
            "google.com.evil.example",
            "evilyoutube.com",
            "youtube.com.evil.example",
            "ytimg.com",
            "i.ytimg.com",
            "googlevideo.com",
            "gstatic.com",
            "localhost",
            "127.0.0.1",
            "",
            "google",
            "google..com",
            "google.com.evil.google.example",
            "accounts.google.evil.example",
        ] {
            assert!(!is_google_or_youtube(site), "{site}");
        }
        let extra = ["localhost".to_string(), "127.0.0.1".to_string()];
        assert!(signed_in_data("127.0.0.1", &extra) && signed_in_data(".localhost", &extra) && signed_in_data("google.com.br", &extra));
        assert!(!signed_in_data("127.0.0.1", &[]) && !signed_in_data("example.com", &extra));
    }

    #[test]
    fn windows_clears_the_storage_of_googles_and_youtubes_origins_only() {
        let origins = storage_origins(&[".google.com.br".into(), "youtube.com".into(), "www.google.de".into(), "example.com".into()], &[url("http://127.0.0.1:47915/echo")]);
        for origin in ["https://www.youtube.com", "https://youtube.com", "https://accounts.google.com", "https://google.com.br", "https://www.google.com.br", "https://www.google.de", "http://127.0.0.1:47915"] {
            assert!(origins.iter().any(|o| o == origin), "{origin} in {origins:?}");
        }
        assert!(!origins.iter().any(|o| o.contains("example.com") || o == "https://www.www.google.de"), "{origins:?}");
        let known = storage_origins(&[], &[]);
        assert!(known.iter().all(|o| o.starts_with("https://") && is_google_or_youtube(o.trim_start_matches("https://"))), "{known:?}");
    }

    #[test]
    fn the_mark_is_only_the_fact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("youtube-signed-in");
        assert!(!is_marked(&path));
        unmark(&path).expect("no mark is nothing to do");
        mark(&path).unwrap();
        assert!(is_marked(&path));
        assert_eq!(std::fs::read(&path).unwrap(), b"", "nothing about the account");
        unmark(&path).unwrap();
        assert!(!is_marked(&path));
    }

    #[test]
    fn the_sign_in_url_is_youtubes_own() {
        let start = url(SIGNIN_URL);
        assert_eq!(start.host_str(), Some("accounts.google.com"));
        let query: std::collections::HashMap<_, _> = start.query_pairs().into_owned().collect();
        assert_eq!(query.get("service").map(String::as_str), Some("youtube"));
        let back = url(&query["continue"]);
        assert_eq!((back.host_str(), back.path()), (Some("www.youtube.com"), "/signin"));
        let next: std::collections::HashMap<_, _> = back.query_pairs().into_owned().collect();
        assert_eq!(next.get("next").map(String::as_str), Some(YOUTUBE_HOME));
    }
}
