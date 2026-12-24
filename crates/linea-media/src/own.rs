//! Linea's own media session: the webview that plays the YouTube frame publishes a session to the
//! system like any other player, and it must never be a clock candidate (plan 5, Review Focus 5).
//! One fixed rule per OS, measured in the gate (`docs/spikes/sync-gate/results/embed.md`,
//! "Sessão de mídia do próprio webview"): rule 1 of `AGENTS.md`.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use linea_core::playback::NowPlaying;
use linea_core::player::OwnCell;

/// How many mismatches [`Told`] remembers: two other apps' sessions polled in turn are each said
/// once, and an old one may be said again only after this many others.
const TOLD_KEPT: usize = 8;

/// What the cell held when a mismatch was logged: its last report's author, its loading item's channel.
type Held = (Option<String>, Vec<String>);

/// The mismatches already logged: the session's artist and what the cell held.
#[derive(Debug, Default)]
pub(crate) struct Told(Mutex<VecDeque<(String, Held)>>);

impl Told {
    /// Whether this mismatch is new: then it is remembered (the oldest goes past [`TOLD_KEPT`]).
    pub(crate) fn first_time(&self, artist: &str, cell: Held) -> bool {
        let mut told = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if told.iter().any(|(said, held)| said.as_str() == artist && *held == cell) {
            return false;
        }
        told.push_back((artist.to_string(), cell));
        while told.len() > TOLD_KEPT {
            told.pop_front();
        }
        true
    }
}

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
    /// Mac and Windows: the webview's source, and [`OWN_MARK`]; of the frame's player, which marks nothing, the artist one
    /// of its own (`OwnCell::matches`).
    /// `told`: the mismatches already logged, so each one is logged once.
    Webview { source: &'static str, cell: OwnCell, told: Arc<Told> },
    /// No rule for this OS (or no executable path): nothing is filtered.
    None,
}

impl OwnIdentity {
    /// The rule of the OS this runs on, with the process's [`OwnCell::global`]. The executable's
    /// path is read once here, at the reader's start.
    pub fn current() -> Self {
        let os = Os::current();
        match std::env::current_exe() {
            Ok(exe) => Self::for_os(os, &exe, OwnCell::global()),
            Err(error) if os == Os::Linux => {
                tracing::warn!(%error, "no executable path: Linea's own media session is not filtered");
                Self { rule: Rule::None }
            }
            Err(_) => Self::for_os(os, Path::new(""), OwnCell::global()),
        }
    }

    /// Nothing is left out: whoever asks has no session of its own (the tests' `probe`).
    pub fn nobody() -> Self {
        Self { rule: Rule::None }
    }

    /// The rule of `os` for an app at `exe_path` (absolute), matching the author in `cell`.
    pub fn for_os(os: Os, exe_path: &Path, cell: OwnCell) -> Self {
        let rule = match os {
            Os::Linux => Rule::Session(format!("{LINUX_PREFIX}{}", sha256_hex(exe_path.as_os_str().as_encoded_bytes()))),
            Os::Mac => Rule::Webview { source: MAC_WEBVIEW, cell, told: Arc::default() },
            Os::Windows => Rule::Webview { source: WINDOWS_WEBVIEW, cell, told: Arc::default() },
            Os::Other => Rule::None,
        };
        Self { rule }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `np` is the session of Linea's own webview. On the Mac and on Windows the title is not compared:
/// the Mac showed the video's translated title, while the channel matched in all 32 gate videos.
pub fn is_own_session(np: &NowPlaying, own: &OwnIdentity) -> bool {
    match &own.rule {
        Rule::Session(session) => np
            .source
            .strip_prefix(session.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.')),
        Rule::Webview { source, cell, told } => {
            if np.source != *source {
                return false;
            }
            let own = np.artist.ends_with(OWN_MARK) || cell.matches(&np.artist);
            // A webview session the cell does not name: another app's, or Linea's own under a name the
            // channel rule does not reach. Said once per artist and cell, at info.
            if !own && told.first_time(&np.artist, cell.names()) {
                tracing::info!(source = %np.source, artist = %np.artist, own = %cell.describe(), "a webview session the own cell does not name: kept as a clock candidate");
            }
            own
        }
        Rule::None => false,
    }
}
