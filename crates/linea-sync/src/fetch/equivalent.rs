// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/equivalent.mjs (pickEquivalent, ALTERNATE_VERSION)
// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/equivalent-clips.mjs (browserPick)
//! Which search result carries the same audio as the playing track. The rule depends on where the
//! track plays (measured on the 12 spike clips: browser rule 12/12, app rule 10/12).
use std::sync::OnceLock;

use regex::Regex;

/// Results further than this from the playing track's duration are never the same audio.
const DURATION_TOLERANCE_MS: u64 = 2000;

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: u64,
    /// The search says this is the art track (YouTube Music's "song", `MUSIC_VIDEO_TYPE_ATV`): the
    /// upload a "- Topic" channel carries, whose channel YouTube Music names as the artist alone.
    pub art_track: bool,
}

impl Candidate {
    /// The studio audio itself: an art track, or an upload on a "- Topic" channel (how YouTube's
    /// own search, and yt-dlp's, name the same art tracks).
    fn studio(&self) -> bool {
        self.art_track || self.channel.ends_with(" - Topic")
    }
}

/// Where the track plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// A web browser: the video on screen is the audio itself.
    Browser,
    /// A music app (Spotify etc.): the studio version, whatever YouTube upload carries it.
    App,
}

const BROWSERS: [&str; 16] = [
    "chrome",
    "chromium",
    "msedge",
    "edge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "com.google.chrome",
    "com.microsoft.edgemac",
    "org.mozilla.firefox",
    "com.apple.safari",
    "com.brave.browser",
    "company.thebrowser.browser",
    "com.operasoftware.opera",
    "com.vivaldi.vivaldi",
];

/// The kind of a source id (`mediaremote:com.google.Chrome`, `gsmtc:msedge.exe`, `mpris:firefox`):
/// a browser when what follows the prefix names one, case aside; otherwise an app.
pub fn source_kind(source: &str) -> SourceKind {
    let id = source.split_once(':').map_or(source, |(_, id)| id).to_lowercase();
    let id = id.strip_suffix(".exe").unwrap_or(&id);
    // MPRIS names a second instance of a player `<name>.instance<pid>`.
    let id = match id.rsplit_once(".instance") {
        Some((name, pid)) if !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => id,
    };
    if BROWSERS.contains(&id) {
        SourceKind::Browser
    } else {
        SourceKind::App
    }
}

// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/equivalent.mjs (ALTERNATE_VERSION)
fn alternate_version() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // ASCII word boundaries, as in the JS reference.
        Regex::new(r"(?i)(?-u:\b)(live|ao vivo|en vivo|remix|sped ?up|slowed|8d|karaoke|cover|instrumental|nightcore|acoustic)(?-u:\b)")
            .expect("alternate-version pattern")
    })
}

fn distance(candidate: &Candidate, duration_ms: u64) -> u64 {
    candidate.duration_ms.abs_diff(duration_ms)
}

/// The id of the result that carries the same audio as the playing track, if any. Only durations
/// within ±2 s qualify. Ties keep the search order.
///
/// - `App`: never an alternate version (live, remix, ...); the studio audio first (an art track, or a
///   "- Topic" channel: [`Candidate::studio`]), then the closest duration.
/// - `Browser`: a title identical to the playing one (trimmed, case aside) first, then the closest
///   duration. Without an identical title, the alternate-version filter applies, and no Topic preference.
pub fn pick_equivalent(kind: SourceKind, title: &str, duration_ms: u64, results: &[Candidate]) -> Option<String> {
    let eligible = results.iter().filter(|r| distance(r, duration_ms) <= DURATION_TOLERANCE_MS);
    match kind {
        // Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/equivalent.mjs (pickEquivalent)
        SourceKind::App => eligible
            .filter(|r| !alternate_version().is_match(&r.title))
            .min_by_key(|r| (!r.studio(), distance(r, duration_ms)))
            .map(|r| r.id.clone()),
        // Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/equivalent-clips.mjs (browserPick)
        SourceKind::Browser => {
            let eligible: Vec<&Candidate> = eligible.collect();
            let wanted = title.trim().to_lowercase();
            let same_title: Vec<&Candidate> = eligible.iter().copied().filter(|r| r.title.trim().to_lowercase() == wanted).collect();
            let pool = if same_title.is_empty() {
                eligible.into_iter().filter(|r| !alternate_version().is_match(&r.title)).collect()
            } else {
                same_title
            };
            pool.into_iter().min_by_key(|r| distance(r, duration_ms)).map(|r| r.id.clone())
        }
    }
}
