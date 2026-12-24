//! What the examples share: the LRC parser, the core's own.

use linea_core::lyrics::parse_lrc_lines;
use linea_sync::align::LyricLine;

pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    parse_lrc_lines(text).into_iter().map(|l| LyricLine { id: l.id, text: l.text, timestamp_ms: l.timestamp_ms }).collect()
}
