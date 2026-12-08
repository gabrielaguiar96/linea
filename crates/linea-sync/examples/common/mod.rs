// Origem: lyric-overlay-plus 10c20deb:scripts/asr-benchmark.mjs (parseLrcLines)
//! What the examples share: the LRC parser.

use linea_sync::align::LyricLine;

/// The spike's `parseLrcLines`: every `[mm:ss.xx]` tag of a line with text is a line; lines
/// without text are skipped; no sorting.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let tag = regex::Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").expect("valid regex");
    let mut lines = Vec::new();
    for raw in text.lines() {
        let stamps: Vec<u64> = tag
            .captures_iter(raw)
            .filter_map(|c| Some(((c[1].parse::<f64>().ok()? * 60.0 + c[2].parse::<f64>().ok()?) * 1000.0).round() as u64))
            .collect();
        let body = tag.replace_all(raw, "").trim().to_string();
        if stamps.is_empty() || body.is_empty() {
            continue;
        }
        for stamp in stamps {
            lines.push(LyricLine { id: format!("lrc-{}", lines.len() + 1), text: body.clone(), timestamp_ms: Some(stamp) });
        }
    }
    lines
}
