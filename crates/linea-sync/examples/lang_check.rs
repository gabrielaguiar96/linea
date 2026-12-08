//! Checks `session::language_of` against LRC files whose language is known.
//!
//! Usage: `lang_check <dir> <tracks.json>`: for every track `{id, lang}` in `tracks.json`, reads
//! `<dir>/<id>.lrc` and prints `<id> <expected> <got> ok|MISS`, then the total. Exits with an
//! error unless all match.

mod common;

use std::error::Error;
use std::path::Path;

use common::parse_lrc;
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

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, tracks] = args.as_slice() else {
        return Err("usage: lang_check <dir> <tracks.json>".into());
    };
    let tracks: Tracks = serde_json::from_str(&std::fs::read_to_string(tracks)?)?;
    let (mut ok, mut total) = (0, 0);
    for track in &tracks.tracks {
        let lrc = std::fs::read_to_string(Path::new(dir).join(format!("{}.lrc", track.id)))?;
        let got = language_of(&parse_lrc(&lrc));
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
