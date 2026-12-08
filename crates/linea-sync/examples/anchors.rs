//! Counts the anchors (`align::word_anchors`) between an LRC and the words a sync session heard:
//! the sync e2e uses it to check that its fixture is heard well enough to be trusted.
//!
//! Usage: `anchors <lrc> <words.json>`, where `words.json` is a session's words file
//! (`<cache>/sync/words/<video id>.json`). Prints one line per anchor, then `anchors: <count>`.

mod common;

use std::error::Error;

use common::parse_lrc;
use linea_sync::align::{word_anchors, Word};
use serde::Deserialize;

/// The part of the session's words file read here.
#[derive(Deserialize)]
struct Heard {
    words: Vec<HeardWord>,
}

#[derive(Deserialize)]
struct HeardWord {
    text: String,
    start_ms: u64,
    end_ms: u64,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lrc, words] = args.as_slice() else {
        return Err("usage: anchors <lrc> <words.json>".into());
    };
    let lines = parse_lrc(&std::fs::read_to_string(lrc)?);
    let heard: Heard = serde_json::from_slice(&std::fs::read(words)?)?;
    let words: Vec<Word> = heard.words.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms, end_ms: w.end_ms }).collect();
    let anchors = word_anchors(&lines, &words);
    for anchor in &anchors {
        println!("line {} heard at {} ms, lyric at {} ms: {}", anchor.line, anchor.audio_ms, anchor.lyric_ms, lines[anchor.line].text);
    }
    println!("anchors: {}", anchors.len());
    Ok(())
}
