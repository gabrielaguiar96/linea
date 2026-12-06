use crate::types::LyricDocument;

/// Index of the lyric line active at `position_ms`: the last line whose
/// `timestamp_ms - calibration_offset_ms` has started. `None` before the first timed line
/// and for documents without timing.
pub fn active_line_index(doc: &LyricDocument, position_ms: u64) -> Option<usize> {
    if !doc.synced {
        return None;
    }
    let position = position_ms as i64;
    doc.lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| line.timestamp_ms.map(|ts| (i, ts as i64 - doc.calibration_offset_ms)))
        .take_while(|(_, start)| *start <= position)
        .last()
        .map(|(i, _)| i)
}
