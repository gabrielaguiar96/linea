use crate::types::LyricDocument;

/// Index of the lyric line active at `position_ms`: the line with the latest track time
/// (`timestamp_ms + calibration_offset_ms`, the old core's `position - offset`) that has started (on a tie, the later line).
/// Does not assume the lines are in time order. `None` before the first timed line
/// and for documents without timing.
pub fn active_line_index(doc: &LyricDocument, position_ms: u64) -> Option<usize> {
    if !doc.synced {
        return None;
    }
    let position = position_ms as i64;
    doc.lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| line.timestamp_ms.map(|ts| (i, ts as i64 + doc.calibration_offset_ms)))
        .filter(|(_, start)| *start <= position)
        .max_by_key(|(i, start)| (*start, *i))
        .map(|(i, _)| i)
}
