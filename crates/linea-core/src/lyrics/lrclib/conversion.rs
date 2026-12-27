// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/conversion.rs
use super::super::netease::filter_metadata_lines;
use super::super::{parse_lrc_lines, parse_plain_lines, plain_to_wire_line, LyricDocument};
use super::types::LrcLibLyricsResponse;

/// Convert a raw LRCLIB API response into a `LyricDocument`.
///
/// - Instrumental tracks return `None` (the caller decides whether
///   to fall back to a mock or surface an error).
/// - Synced lyrics are preferred when present and non-empty.
/// - Plain lyrics are used as a fallback.
/// - Shared credit/metadata lines (作词 / 艺人制作统筹 / Produced by …) are
///   stripped — same filter as NetEase/QQ (owner: Chinese end-credit on
///   English tracks like Back to You).
pub fn response_to_document(response: LrcLibLyricsResponse, source: &str) -> Option<LyricDocument> {
    if response.instrumental {
        return None;
    }

    if let Some(synced_lyrics) = response.synced_lyrics.as_deref() {
        let lines = filter_metadata_lines(parse_lrc_lines(synced_lyrics));
        if !lines.is_empty() {
            return Some(LyricDocument {
                timing_quality: Default::default(),
                source: source.to_string(),
                track_title: response.track_name,
                artist: response.artist_name,
                synced: true,
                current_line_id: None,
                lines,
                calibration_offset_ms: 0,
                length_ms: None,
                catalog_id: Some(response.id),
                chosen_by: 0,
            });
        }
    }

    if let Some(plain_lyrics) = response.plain_lyrics.as_deref() {
        let lines = filter_metadata_lines(
            parse_plain_lines(plain_lyrics)
                .into_iter()
                .map(plain_to_wire_line)
                .collect(),
        );
        if !lines.is_empty() {
            return Some(LyricDocument {
                timing_quality: Default::default(),
                source: source.to_string(),
                track_title: response.track_name,
                artist: response.artist_name,
                synced: false,
                current_line_id: None,
                lines,
                calibration_offset_ms: 0,
                length_ms: None,
                catalog_id: Some(response.id),
                chosen_by: 0,
            });
        }
    }

    None
}
