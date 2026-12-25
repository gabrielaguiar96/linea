//! Parity check against the JS spike: reads `{lines, words, expected}` (path argument), recomputes
//! everything in Rust and exits non-zero on any mismatch. `lineTimes` differs, on purpose, when the
//! clip has inserted scenes or cuts (`align/sections.rs`): the spike had no such rule. The JSON holds
//! lyrics: it never enters git.

use linea_sync::align::{align_unsynced, line_times, HeardAudio, word_anchors, LyricLine, Word};
use serde::Deserialize;

#[derive(Deserialize)]
struct JsLine {
    id: String,
    text: String,
    #[serde(rename = "timestampMs")]
    timestamp_ms: Option<u64>,
}

#[derive(Deserialize)]
struct JsWord {
    text: String,
    #[serde(rename = "startMs")]
    start_ms: u64,
    #[serde(rename = "endMs")]
    end_ms: u64,
}

#[derive(Deserialize)]
struct JsAnchor {
    line: usize,
    #[serde(rename = "audioMs")]
    audio_ms: i64,
    #[serde(rename = "lyricMs")]
    lyric_ms: i64,
    score: f64,
}

#[derive(Deserialize)]
struct Expected {
    anchors: Vec<JsAnchor>,
    #[serde(rename = "lineTimes")]
    line_times: Option<Vec<Option<i64>>>,
    unsynced: Vec<Option<i64>>,
}

#[derive(Deserialize)]
struct Input {
    lines: Vec<JsLine>,
    words: Vec<JsWord>,
    expected: Expected,
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: parity <file.json>");
    let input: Input = serde_json::from_str(&std::fs::read_to_string(&path).expect("read input")).expect("parse input");
    let lines: Vec<LyricLine> = input
        .lines
        .into_iter()
        .map(|l| LyricLine { id: l.id, text: l.text, timestamp_ms: l.timestamp_ms })
        .collect();
    let words: Vec<Word> =
        input.words.into_iter().map(|w| Word { text: w.text, start_ms: w.start_ms, end_ms: w.end_ms }).collect();
    let expected = input.expected;
    let mut mismatches = 0usize;
    let mut report = |what: &str, ok: bool, detail: String| {
        if !ok {
            mismatches += 1;
            println!("MISMATCH {what}: {detail}");
        }
    };

    let anchors = word_anchors(&lines, &words);
    report("anchor count", anchors.len() == expected.anchors.len(), format!("rust {} vs js {}", anchors.len(), expected.anchors.len()));
    for (i, (rust, js)) in anchors.iter().zip(&expected.anchors).enumerate() {
        let same = rust.line == js.line
            && rust.audio_ms as i64 == js.audio_ms
            && rust.lyric_ms as i64 == js.lyric_ms
            && (rust.score - js.score).abs() < 1e-9;
        report(
            &format!("anchor {i}"),
            same,
            format!(
                "rust (line {}, audio {}, lyric {}, score {}) vs js (line {}, audio {}, lyric {}, score {})",
                rust.line, rust.audio_ms, rust.lyric_ms, rust.score, js.line, js.audio_ms, js.lyric_ms, js.score
            ),
        );
    }

    let audio = HeardAudio { duration_ms: u64::MAX, covered: &[(0, u64::MAX)], words: &words, quiet: &[] };
    let times: Option<Vec<Option<i64>>> =
        line_times(&lines, &anchors, &audio, None).map(|t| t.into_iter().map(|v| v.map(|x| x as i64)).collect());
    report("lineTimes", times == expected.line_times, first_diff(&times, &expected.line_times));

    let unsynced: Vec<Option<i64>> = align_unsynced(&lines, &words).into_iter().map(|v| v.map(|x| x as i64)).collect();
    report("unsynced", unsynced == expected.unsynced, first_diff(&Some(unsynced.clone()), &Some(expected.unsynced.clone())));

    println!(
        "{}: {} anchors, {} mismatches",
        path,
        anchors.len(),
        mismatches
    );
    if mismatches > 0 {
        std::process::exit(1);
    }
}

fn first_diff(rust: &Option<Vec<Option<i64>>>, js: &Option<Vec<Option<i64>>>) -> String {
    match (rust, js) {
        (Some(r), Some(j)) => {
            if r.len() != j.len() {
                return format!("length rust {} vs js {}", r.len(), j.len());
            }
            let diffs: Vec<String> =
                r.iter().zip(j).enumerate().filter(|(_, (a, b))| a != b).take(8).map(|(i, (a, b))| format!("[{i}] rust {a:?} vs js {b:?}")).collect();
            diffs.join("; ")
        }
        _ => format!("rust is_some={} vs js is_some={}", rust.is_some(), js.is_some()),
    }
}
