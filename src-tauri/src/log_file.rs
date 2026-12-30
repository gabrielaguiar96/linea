//! The log a person can send: a short file of what went wrong, beside the one on stderr (`crate::log`), the same in every
//! build. It is theirs to read and to send, so by its making it has nothing of what they listen to nor of who they are:
//! - only Linea's own events, as filtered for a release;
//! - of each, the text written in the code, the numbers, and the few words of [`WORDS`]. Any other field is left out: a new
//!   one that has a title or a video's id never gets here by being forgotten;
//! - and what an error says is not ours to know: web addresses, what is between quotes and the person's folder are cut from
//!   it ([`clean`]).
use std::fmt::{self, Write as _};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::AppHandle;
use tracing::field::{Field, Visit};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::{FormatTime, SystemTime};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter};
use tracing_subscriber::layer::Layer;
use tracing_subscriber::registry::LookupSpan;

/// Two files at most, of this much each: weeks of use, and small enough for an e-mail.
const MAX_BYTES: u64 = 256 * 1024;
const NAME: &str = "linea.log";
const OLDER: &str = "linea.old.log";

/// The fields with words of the code's own, or the system's: never a name, a title or an id.
const WORDS: [&str; 9] = ["message", "error", "reason", "why", "what", "step", "code", "kind", "os"];

/// Linea's own alone, as a release says them on stderr (`crate::log`): the title is at info in the hub, and the sync's and
/// the captions' warnings repeat other programs' words.
fn filter() -> Targets {
    Targets::new()
        .with_target("linea_core", LevelFilter::WARN)
        .with_target("linea_media", LevelFilter::INFO)
        .with_target("linea_lib", LevelFilter::INFO)
        .with_target("linea_sync", LevelFilter::ERROR)
        .with_target("linea_lib::captions", LevelFilter::ERROR)
}

/// `logs/` in the cache: a folder of its own, which the person opens.
fn dir() -> PathBuf {
    linea_core::cache_root().join("logs")
}

pub fn layer<S>() -> impl Layer<S>
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    layer_in(dir())
}

fn layer_in<S>(dir: PathBuf) -> impl Layer<S>
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    tracing_subscriber::fmt::layer().event_format(Plain).with_writer(Kept(Arc::new(Mutex::new(dir)))).with_filter(filter())
}

/// The menus' "Open the log folder", there or not yet.
pub fn open_folder(app: &AppHandle) {
    let dir = dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        return tracing::warn!(%error, "no folder for the log");
    }
    let dir = dir.to_string_lossy();
    // A test opens nothing on the computer (`player::window::open_in_browser`).
    #[cfg(feature = "control")]
    {
        let _ = app;
        crate::control::server::record_opened(&dir);
    }
    #[cfg(not(feature = "control"))]
    if let Err(error) = tauri_plugin_opener::OpenerExt::opener(app).open_path(dir, None::<&str>) {
        tracing::warn!(%error, "the log's folder was not opened");
    }
}

/// The file, opened at each event: nothing holds it, so it can be moved, sent or deleted meanwhile, on Windows too.
struct Kept(Arc<Mutex<PathBuf>>);

/// One event's writing.
struct Line(Arc<Mutex<PathBuf>>);

impl<'a> MakeWriter<'a> for Kept {
    type Writer = Line;

    fn make_writer(&'a self) -> Line {
        Line(self.0.clone())
    }
}

impl Write for Line {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let dir = self.0.lock().unwrap_or_else(|e| e.into_inner());
        append(&dir, bytes, MAX_BYTES)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `bytes` at the end of the file, which gives its place to a new one once it has `most`.
fn append(dir: &Path, bytes: &[u8], most: u64) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(NAME);
    if std::fs::metadata(&path).is_ok_and(|file| file.len() + bytes.len() as u64 > most) {
        std::fs::rename(&path, dir.join(OLDER))?;
    }
    std::fs::File::options().create(true).append(true).open(path)?.write_all(bytes)
}

/// How an event is written there.
struct Plain;

impl<S, N> FormatEvent<S, N> for Plain
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(&self, _: &FmtContext<'_, S, N>, mut writer: Writer<'_>, event: &tracing::Event<'_>) -> fmt::Result {
        SystemTime.format_time(&mut writer)?;
        let mut said = Said::default();
        event.record(&mut said);
        let meta = event.metadata();
        let text = clean(&format!("{}{}", said.message, said.fields), home().as_deref());
        writeln!(writer, " {:>5} {}: {text}", meta.level(), meta.target())
    }
}

#[derive(Default)]
struct Said {
    message: String,
    fields: String,
}

impl Said {
    fn add(&mut self, field: &Field, value: impl fmt::Display) {
        let _ = write!(self.fields, " {}={value}", field.name());
    }
}

impl Visit for Said {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.add(field, value);
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.add(field, value);
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.add(field, value);
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.add(field, value);
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.record_debug(field, &format_args!("{value}"));
    }
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            "message" => self.message = format!("{value:?}"),
            name if WORDS.contains(&name) => self.add(field, format_args!("{value:?}")),
            _ => {}
        }
    }
}

/// The person's folder, whose name is often theirs.
fn home() -> Option<String> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_string_lossy().into_owned())
}

/// Folders whose next name is a person's, wherever they are.
const PEOPLE: [&str; 5] = ["/Users/", "/home/", "/media/", "\\\\Users\\\\", "\\Users\\"];

/// One line, with nothing of the person's: a web address has what was looked for (`?artist_name=...`), and what a parser did
/// not take is quoted by it.
fn clean(text: &str, home: Option<&str>) -> String {
    let mut text = text.replace(['\n', '\r'], " ");
    for home in home.filter(|home| home.len() > 1).into_iter().flat_map(|home| [home.to_string(), home.replace('\\', "\\\\")]) {
        text = text.replace(&home, "~");
    }
    let scheme = |before: &str| before.trim_end_matches(|c: char| c.is_ascii_alphanumeric()).len();
    let text = cut(&text, "://", scheme, |after| after.find([' ', '"']).unwrap_or(after.len()), "<address>");
    let text = quoted(&quoted(&text, '"'), '`');
    PEOPLE.iter().fold(text, |text, folder| cut(&text, folder, str::len, |after| after.find(['/', '\\']).unwrap_or(after.len()), &format!("{folder}<person>")))
}

/// `text` with each `mark`, from where `from` says of what is before it to where `to` says of what is after it, as `with`.
fn cut(text: &str, mark: &str, from: impl Fn(&str) -> usize, to: impl Fn(&str) -> usize, with: &str) -> String {
    let (mut done, mut rest) = (String::new(), text);
    while let Some(at) = rest.find(mark) {
        let (before, after) = (&rest[..at], &rest[at + mark.len()..]);
        done.push_str(&before[..from(before)]);
        done.push_str(with);
        rest = &after[to(after)..];
    }
    done + rest
}

/// What is between two of `quote`, or after one with no end, is left out. One after a `\\` is of the text it is in.
fn quoted(text: &str, quote: char) -> String {
    let (mut done, mut inside, mut escaped) = (String::new(), false, false);
    for c in text.chars() {
        if c == quote && !(inside && escaped) {
            done.push(c);
            inside = !inside;
            if inside {
                done.push('…');
            }
        } else if !inside {
            done.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    done
}

#[cfg(test)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::Registry;

    use super::*;

    fn said(events: impl FnOnce()) -> String {
        let dir = tempfile::tempdir().unwrap();
        tracing::subscriber::with_default(Registry::default().with(layer_in(dir.path().join("logs"))), events);
        std::fs::read_to_string(dir.path().join("logs").join(NAME)).unwrap_or_default()
    }

    #[test]
    fn it_says_what_went_wrong() {
        let text = said(|| {
            tracing::info!(target: "linea_lib::opening", at_ms = 812, "first screen decided");
            tracing::warn!(target: "linea_lib::ytmusic", reason = "silent", ms = -3, there = true, "the YouTube Music page failed");
            tracing::warn!(target: "linea_core::disk::kept", what = "the settings", error = %io::Error::other("no space left on device"), "not saved yet");
        });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].ends_with("  INFO linea_lib::opening: first screen decided at_ms=812"), "{text}");
        assert!(lines[1].ends_with("  WARN linea_lib::ytmusic: the YouTube Music page failed reason=silent ms=-3 there=true"), "{text}");
        assert!(lines[2].ends_with("  WARN linea_core::disk::kept: not saved yet what=the settings error=no space left on device"), "{text}");
    }

    #[test]
    fn it_never_says_what_plays_nor_who_listens() {
        let text = said(|| {
            tracing::info!(target: "linea_core::playback::hub", title = "Gravity", "track detected");
            tracing::info!(target: "linea_lib::ytmusic::pairs", video_id = "lineaduet01", pair = ?Some("lineaduetcl"), "a song with no other recording was searched for");
            tracing::warn!(target: "linea_core::playback::hub", error = "error sending request for url (https://lrclib.net/api/get?track_name=Gravity&artist_name=(Josh)+Woodward)", "artwork lookup failed");
            tracing::warn!(target: "linea_lib::pictures", error = r#"invalid type: string "Gravity \" by Josh", expected u64 at line 1"#, "cover not fetched");
            tracing::warn!(target: "linea_media::latest", player = "Josh's phone", "media source read failed");
            tracing::warn!(target: "linea_sync::session", error = "ERROR: Gravity: Video unavailable", "sync unavailable");
            tracing::warn!(target: "linea_lib::captions", error = "Gravity", "no captions");
            tracing::warn!(target: "hyper", "Gravity");
            tracing::info!(target: "linea_media::mediaremote", "mediaremote adapter: /Users/josh woodward/Applications/Linea.app and C:\\Users\\JOSHWO~1\\x and /media/josh/disk");
        });
        for theirs in ["Gravity", "lineaduet", "osh", "oodward", "lrclib", "JOSH", "ideo unavailable"] {
            assert!(!text.contains(theirs), "{theirs}: {text}");
        }
        for ours in ["artwork lookup failed error=error sending request for url (<address>", "cover not fetched error=invalid type: string \"…", "/Users/<person>", "\\Users\\<person>\\x", "/media/<person>/disk", "media source read failed\n"] {
            assert!(text.contains(ours), "{ours}: {text}");
        }
    }

    #[test]
    fn the_persons_folder_is_a_sign_whatever_is_in_its_name() {
        assert_eq!(clean("cannot open /Users/Josh Woodward/Library/x: denied", Some("/Users/Josh Woodward")), "cannot open ~/Library/x: denied");
        assert_eq!(clean(r"cannot open C:\\Users\\Josh Woodward\\x", Some(r"C:\Users\Josh Woodward")), r"cannot open ~\\x");
        assert_eq!(clean("a\nb", Some("/")), "a b");
    }

    #[test]
    fn what_is_between_quotes_goes_and_the_rest_stays() {
        assert_eq!(clean("unknown variant `a song`, expected `b` or \"c", None), "unknown variant `…`, expected `…` or \"…");
        assert_eq!(clean("see http://a/b?c=d e and HTTPS://x", None), "see <address> e and <address>");
    }

    #[test]
    fn two_short_files_are_all_there_ever_is() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..50 {
            append(dir.path(), format!("line {i:03}\n").as_bytes(), 90).unwrap();
        }
        let mut names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [NAME, OLDER]);
        let [now, before] = [NAME, OLDER].map(|name| std::fs::read_to_string(dir.path().join(name)).unwrap());
        assert!(now.len() <= 90 && before.len() <= 90);
        assert!(format!("{before}{now}").ends_with("line 047\nline 048\nline 049\n"), "{before}{now}");
    }
}
