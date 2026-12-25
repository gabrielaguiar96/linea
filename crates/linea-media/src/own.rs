//! Linea's own media session: the webview that plays YouTube Music publishes a session to
//! the system like any other player, and it must never be a clock candidate. One fixed rule per OS
//! (`docs/spikes/sync-gate/results/embed.md`, "Sessão de mídia do próprio webview"): rule 1 of `AGENTS.md`.

use std::path::Path;

use linea_core::playback::NowPlaying;

/// The OS whose rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Mac,
    Windows,
    /// No measured rule: nothing is filtered.
    Other,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Other
        }
    }
}

/// The Linux session prefix: WebKitGTK names its MPRIS player after the app id, which for an app
/// without a `GApplication` id is `org.webkit.app-` plus the SHA-256 of the executable's path.
const LINUX_PREFIX: &str = "mpris:org.webkit.app-";
/// The webview's own session on the Mac and on Windows: the same for every app that embeds it.
const MAC_WEBVIEW: &str = "mediaremote:com.apple.WebKit.GPU";
const WINDOWS_WEBVIEW: &str = "gsmtc:msedgewebview2.exe";

/// Ends the artist of everything the YouTube Music page tells the system it plays, an ad included (`page.js`, which writes
/// it): with it in the session itself, there is no moment when the system shows one of the page's and Linea does not know
/// it. Nobody sees it. Not the album: before Chromium 150 (May 2026) Windows is not told of one.
pub const OWN_MARK: &str = "\u{2063}\u{2064}\u{2063}";

/// How this process recognises its own session.
#[derive(Debug, Clone)]
pub struct OwnIdentity {
    rule: Rule,
}

#[derive(Debug, Clone)]
enum Rule {
    /// Linux: the source alone decides; `mpris:org.webkit.app-<hash>`, then the end or a `.`.
    Session(String),
    /// Mac and Windows: the webview's source, and [`OWN_MARK`].
    Webview(&'static str),
    /// No rule for this OS (or no executable path): nothing is filtered.
    None,
}

impl OwnIdentity {
    /// The rule of the OS this runs on. The executable's path is read once here, at the reader's start.
    pub fn current() -> Self {
        let os = Os::current();
        match std::env::current_exe() {
            Ok(exe) => Self::for_os(os, &exe),
            Err(error) if os == Os::Linux => {
                tracing::warn!(%error, "no executable path: Linea's own media session is not filtered");
                Self { rule: Rule::None }
            }
            Err(_) => Self::for_os(os, Path::new("")),
        }
    }

    /// Nothing is left out: whoever asks has no session of its own (the tests' `probe`).
    pub fn nobody() -> Self {
        Self { rule: Rule::None }
    }

    /// The rule of `os` for an app at `exe_path` (absolute).
    pub fn for_os(os: Os, exe_path: &Path) -> Self {
        let rule = match os {
            Os::Linux => Rule::Session(format!("{LINUX_PREFIX}{}", sha256_hex(exe_path.as_os_str().as_encoded_bytes()))),
            Os::Mac => Rule::Webview(MAC_WEBVIEW),
            Os::Windows => Rule::Webview(WINDOWS_WEBVIEW),
            Os::Other => Rule::None,
        };
        Self { rule }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `np` is the session of Linea's own webview.
pub fn is_own_session(np: &NowPlaying, own: &OwnIdentity) -> bool {
    match &own.rule {
        Rule::Session(session) => np
            .source
            .strip_prefix(session.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.')),
        Rule::Webview(source) => np.source == *source && np.artist.ends_with(OWN_MARK),
        Rule::None => false,
    }
}
