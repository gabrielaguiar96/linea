//! Checks `session::language_of` against LRC files whose language is known.
//!
//! Usage: `lang_check <dir> <tracks.json>`: for every track `{id, lang}` in `tracks.json`, reads
//! `<dir>/<id>.lrc` and prints `<id> <expected> <got> ok|MISS`, then the total. Exits with an
//! error unless all match.

use std::error::Error;
use std::path::Path;

use linea_sync::align::LyricLine;
use linea_sync::session::language_of;
use serde::Deserialize;

#[derive(Deserialize)]
struct Tracks {
    tracks: Vec<Track>,
}

#[derive(Deserialize)]
struct Track {
    id: String,
    lang: String,
}

// Origem: lyric-overlay-plus 10c20deb:scripts/asr-benchmark.mjs (parseLrcLines)
/// The text of every timed LRC line (the spike's `parseLrcLines`, without the times).
fn lrc_lines(text: &str) -> Vec<LyricLine> {
    let tag = regex::Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").expect("valid regex");
    text.lines()
        .filter(|raw| tag.is_match(raw))
        .map(|raw| tag.replace_all(raw, "").trim().to_string())
        .filter(|body| !body.is_empty())
        .map(|text| LyricLine { id: String::new(), text, timestamp_ms: None })
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, tracks] = args.as_slice() else {
        return Err("usage: lang_check <dir> <tracks.json>".into());
    };
    let tracks: Tracks = serde_json::from_str(&std::fs::read_to_string(tracks)?)?;
    let (mut ok, mut total) = (0, 0);
    for track in &tracks.tracks {
        let lrc = std::fs::read_to_string(Path::new(dir).join(format!("{}.lrc", track.id)))?;
        let got = language_of(&lrc_lines(&lrc));
        let hit = got == Some(track.lang.as_str());
        total += 1;
        ok += usize::from(hit);
        println!("{} {} {:?} {}", track.id, track.lang, got, if hit { "ok" } else { "MISS" });
    }
    println!("{ok}/{total}");
    if ok == total {
        Ok(())
    } else {
        Err(format!("{} of {total} wrong", total - ok).into())
    }
}
