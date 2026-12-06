// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/types.rs (+ timestamp_types.rs, document_wire.rs),
//         360b4df9:src-tauri/src/sync_pipeline/calibration/types.rs, 360b4df9:src-tauri/src/audio/audio_types.rs
// Shared types: kept in their own module to break the old lyrics <-> calibration <-> audio cycle.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LyricsTrackRequest {
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub featured_artists: Vec<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TimedLyricLine {
    pub id: String,
    pub timestamp_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlainLyricLine {
    pub id: String,
    pub text: String,
}

/// Only a trusted audio fit may promote provider timing. Persist this with
/// the timestamps so warm cache/resend cannot lose the upgrade's provenance.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LyricTimingQuality {
    #[default]
    Provider,
    Calibrated,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LyricDocument {
    #[serde(default)]
    pub timing_quality: LyricTimingQuality,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub track_title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub synced: bool,
    #[serde(default)]
    pub current_line_id: Option<String>,
    #[serde(default)]
    pub lines: Vec<LyricLine>,
    /// Offset in milliseconds to apply to lyric timestamps at render time.
    /// Positive = lyrics are ahead of the video (shift forward).
    /// Negative = lyrics are behind the video (shift backward).
    /// The renderer should compare `timestampMs - calibrationOffsetMs` with
    /// `positionMs` to find the active line.
    #[serde(default)]
    pub calibration_offset_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub id: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_instrumental: bool,
    #[serde(default)]
    pub words: Vec<WordTimestamp>,
}

fn is_false(value: &bool) -> bool {
    !*value
}


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTimestamp {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// One ASR/caption match between a lyric line and a position in the audio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncCalibrationAnchor {
    pub video_position_ms: u64,
    pub lyric_position_ms: u64,
    pub offset_ms: i64,
    pub score: f64,
    pub sample_id: String,
    pub lyric_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechTranscriptionSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    #[serde(default)]
    pub words: Vec<WordTimestamp>,
}

/// Derive identity at the wire boundary, including old cache replays: clients compare
/// `trackIdentity` instead of duplicating title-normalization rules.
impl Serialize for LyricDocument {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire<'a> {
            timing_quality: LyricTimingQuality,
            source: &'a str,
            track_title: &'a str,
            track_identity: String,
            artist: &'a str,
            synced: bool,
            #[serde(skip_serializing_if = "Option::is_none")]
            current_line_id: Option<&'a str>,
            lines: &'a [LyricLine],
            #[serde(skip_serializing_if = "is_zero_offset")]
            calibration_offset_ms: i64,
        }
        Wire {
            timing_quality: self.timing_quality,
            source: &self.source,
            track_title: &self.track_title,
            track_identity: crate::identity::document_identity(&self.track_title, &self.artist),
            artist: &self.artist,
            synced: self.synced,
            current_line_id: self.current_line_id.as_deref(),
            lines: &self.lines,
            calibration_offset_ms: self.calibration_offset_ms,
        }
        .serialize(serializer)
    }
}

fn is_zero_offset(value: &i64) -> bool {
    *value == 0
}


/// Ordered token overlap between two strings.
/// Each string is normalized (lowercased, split on whitespace) and the
/// intersection size is divided by the max of the two set sizes.
/// Also accepts when the smaller set is entirely contained in the larger
/// set (subset check) — handles YouTube titles with noise tokens like
/// "(Official Video)" that inflate the token count.
pub fn normalized_tokens_overlap(left: &str, right: &str) -> bool {
    let left_set = normalized_token_set(left);
    let right_set = normalized_token_set(right);
    if left_set.is_empty() || right_set.is_empty() {
        return false;
    }
    let intersection = left_set.intersection(&right_set).count();
    let ratio = intersection as f64 / left_set.len().max(right_set.len()) as f64;
    if ratio >= 0.5 {
        return true;
    }
    // Subset check: if all tokens of the smaller set are in the larger set,
    // accept. Catches "Bring Your Love" vs "Madonna & Sabrina Carpenter -
    // Bring Your Love (Official Video)" where the cached title is a clean
    // subset of the noisy YouTube title.
    let (smaller, larger) = if left_set.len() <= right_set.len() {
        (&left_set, &right_set)
    } else {
        (&right_set, &left_set)
    };
    smaller.iter().all(|token| larger.contains(token))
}

fn normalized_token_set(value: &str) -> HashSet<String> {
    value
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Normalize a YouTube artist/channel name into a clean artist name.
///
/// Mirrors `normalizeYouTubeArtistName` from the browser extension
/// (`youtube-metadata.js:195-208`). Handles:
/// - " - Topic" / " – Topic" / " — Topic" suffixes
/// - "MusicVEVO" / "VEVO" suffixes (case-insensitive)
/// - camelCase → "Camel Case" (inserts space before uppercase-after-lowercase)
///
/// Returns `None` if the result is empty.
pub fn normalize_youtube_artist(artist: &str) -> Option<String> {
    let trimmed = artist.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Strip channel suffixes (case-insensitive), matching the JS regexes:
    //   .replace(/\s+[-\u2013\u2014]\s+topic$/i, "")
    //   .replace(/musicvevo$/i, "")
    //   .replace(/vevo$/i, "")
    let lower = trimmed.to_ascii_lowercase();
    let without_suffix = if lower.ends_with(" - topic")
        || lower.ends_with(" – topic")
        || lower.ends_with(" — topic")
    {
        // Find the dash position (could be ASCII -, en-dash –, or em-dash —).
        let dash_pos = trimmed[..trimmed.len() - 6] // strip " topic" (6 chars = " topic")
            .rfind(['-', '\u{2013}', '\u{2014}'])
            .unwrap_or(0);
        &trimmed[..dash_pos]
    } else if lower.ends_with("musicvevo") {
        &trimmed[..trimmed.len() - 9]
    } else if lower.ends_with("vevo") {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };
    let without_suffix = without_suffix.trim();

    // Insert space before uppercase that follows lowercase: "OliviaRodrigo" → "Olivia Rodrigo"
    let mut normalized = String::with_capacity(without_suffix.len() + 4);
    let mut chars = without_suffix.chars().peekable();
    while let Some(c) = chars.next() {
        normalized.push(c);
        if let Some(&next) = chars.peek() {
            if c.is_ascii_lowercase() && next.is_ascii_uppercase() {
                normalized.push(' ');
            }
        }
    }
    let result = normalized.trim().to_string();
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

/// Sanitize YouTube title for lookup/search to avoid matching wrong uploads
/// and reduce cache mismatches from noisy extension metadata.
/// Strips common suffixes and normalizes "feat." etc.
pub fn sanitize_youtube_title(title: &str) -> String {
    // Strip reaction / live-stream PREFIXES some uploads prepend (do not strip
    // core title words like "symphony" that are part of the actual song).
    let mut t = title.trim().to_string();
    let prefixes = [
        "músicos reagem a ",
        "react to ",
        "reage a ",
        "l i v e on ",
        "live on ",
        "músicos reagem ",
        "react ",
        "reage ",
    ];
    for p in prefixes {
        if t.to_lowercase().starts_with(p) {
            t = t[p.len()..].to_string();
            break;
        }
    }
    // Canonical noise / video-suffix / live-session removal — single source of
    // truth shared with relevance scoring and the artwork lookup. Replaces the
    // old hand-maintained suffix list (which was weaker than this cleaner and
    // carried per-track debug residue).
    let cleaned = crate::track_normalization::clean_youtube_title(&t);
    // Normalize feature credits and strip stray quotes for the lookup key.
    let cleaned = cleaned
        .replace(" feat. ", " ")
        .replace(" ft. ", " ")
        .replace(" featuring ", " ");
    cleaned.replace(['\'', '"'], "").trim().to_string()
}

pub fn looks_like_ttml_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.ends_with(".ttml")
        || lower.contains("ttml+xml")
        || lower.contains("ttml%2bxml")
        || lower.contains("/ttml/")
}

/// Normalize text into lowercased alphanumeric tokens for comparison.
/// Apostrophes JOIN rather than split: "Nobody's" must tokenize as "nobodys"
/// so it matches an apostrophe-less video title ("Nobodys Son") — treating
/// the apostrophe as a separator split it into {nobody, s} and the relevance
/// gate discarded a correct LRCLIB doc over exactly this (2026-07-02,
/// videoId 7ixW54J6bEo).
pub fn normalized_tokens(value: &str) -> Vec<String> {
    let apostrophe_free: String = value
        .chars()
        .filter(|character| !matches!(character, '\'' | '\u{2019}' | '\u{02BC}' | '`'))
        .collect();
    apostrophe_free
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(|token| {
            let token = token.trim().to_ascii_lowercase();
            (!token.is_empty()).then_some(token)
        })
        .collect()
}

/// Compute a relevance score [0,1] between a search request (title+artist) and a LyricDocument.
/// Used to reject obviously wrong matches caused by polluted titles in providers.
/// High score = likely correct lyrics for this track.
pub fn doc_relevance_score(request_title: &str, request_artist: &str, doc: &LyricDocument) -> f64 {
    // Use *song title only* (strip "Artist - " and video noise) so artist name and
    // "(Official Lyric Video)" tokens do not dilute the score or cause false low-relevance
    // discard for otherwise correct web results.
    let cleaned = crate::track_normalization::clean_youtube_title(request_title);
    let song_title = crate::track_normalization::split_artist_title_parts(&cleaned)
        .map(|(_, t)| t.to_string())
        .unwrap_or(cleaned);
    let req = if request_artist.trim().is_empty() {
        song_title.clone()
    } else {
        format!("{} {}", song_title, request_artist)
    };
    let req_toks: std::collections::HashSet<_> = normalized_tokens(&req).into_iter().collect();
    if req_toks.is_empty() {
        return 1.0;
    }

    let doc_title_toks: std::collections::HashSet<_> =
        normalized_tokens(&doc.track_title).into_iter().collect();
    let doc_text: String = doc.lines.iter().map(|l| l.text.as_str()).collect();
    let doc_text_toks: std::collections::HashSet<_> =
        normalized_tokens(&doc_text).into_iter().collect();

    let title_jaccard = if req_toks.is_empty() && doc_title_toks.is_empty() {
        0.0
    } else {
        let inter = req_toks.intersection(&doc_title_toks).count() as f64;
        let uni = req_toks.union(&doc_title_toks).count() as f64;
        if uni == 0.0 {
            0.0
        } else {
            inter / uni
        }
    };

    let text_recall = if req_toks.is_empty() {
        0.0
    } else {
        let inter = req_toks.intersection(&doc_text_toks).count() as f64;
        inter / req_toks.len() as f64
    };

    // title match important, text match as bonus
    (title_jaccard * 0.7 + text_recall * 0.3).min(1.0)
}

/// Recall of the *clean song-title* tokens within the document's lyric text.
/// A correct lyric document contains the song-title words; a wrong-song match
/// usually does not. Returns 1.0 when the request has no usable title tokens
/// (cannot judge → do not discard). Shared by the fast resolver and the
/// background LRCLIB upgrade so both apply the same wrong-match filter.
/// Remove parenthetical/bracketed feature credits — "(feat. X)", "(ft. X)",
/// "(featuring X)" — that `clean_youtube_title` leaves in place. They pollute
/// title-recall with guest-artist tokens that never appear in the lyric text.
pub(crate) fn strip_parenthetical_feature(title: &str) -> String {
    const MARKERS: [&str; 3] = ["feat", "ft", "featuring"];
    let chars: Vec<char> = title.chars().collect();
    let mut out = String::with_capacity(title.len());
    let mut i = 0;
    while i < chars.len() {
        let close_ch = match chars[i] {
            '(' => Some(')'),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(close_ch) = close_ch {
            if let Some(j) = (i + 1..chars.len()).find(|&k| chars[k] == close_ch) {
                let inner: String = chars[i + 1..j].iter().collect();
                let inner_l = inner.trim().to_ascii_lowercase();
                let is_feature = MARKERS.iter().any(|m| {
                    inner_l == *m
                        || inner_l.starts_with(&format!("{m} "))
                        || inner_l.starts_with(&format!("{m}."))
                });
                if is_feature {
                    i = j + 1; // drop the whole "(feat. …)" group
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.trim().to_string()
}

pub fn song_title_recall(request_title: &str, doc: &LyricDocument) -> f64 {
    let cleaned = crate::track_normalization::clean_youtube_title(request_title);
    let song_title = crate::track_normalization::split_artist_title_parts(&cleaned)
        .map(|(_, t)| t.to_string())
        .unwrap_or(cleaned);
    // Drop parenthetical guest-artist credits, then keep only lyric-bearing
    // (alphabetic) title tokens. A numeric or abstract title ("10:35") yields none —
    // return 1.0 and defer to the metadata relevance gate rather than falsely
    // rejecting a correct doc whose title simply isn't sung in the lyrics.
    let song_title = strip_parenthetical_feature(&song_title);
    let req_tokens: std::collections::HashSet<_> = normalized_tokens(&song_title)
        .into_iter()
        .filter(|t| t.chars().any(|c| c.is_ascii_alphabetic()))
        .collect();
    if req_tokens.is_empty() {
        return 1.0;
    }
    let doc_text: String = doc.lines.iter().map(|l| l.text.as_str()).collect();
    let doc_toks: std::collections::HashSet<_> = normalized_tokens(&doc_text).into_iter().collect();
    let inter = req_tokens.intersection(&doc_toks).count();
    inter as f64 / req_tokens.len() as f64
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_vevo_suffix() {
        assert_eq!(
            normalize_youtube_artist("OliviaRodrigoVEVO"),
            Some("Olivia Rodrigo".into())
        );
        assert_eq!(
            normalize_youtube_artist("SabrinaCarpenterVEVO"),
            Some("Sabrina Carpenter".into())
        );
    }

    #[test]
    fn normalize_strips_music_vevo_suffix() {
        assert_eq!(
            normalize_youtube_artist("OliviaRodrigoMusicVEVO"),
            Some("Olivia Rodrigo".into())
        );
    }

    #[test]
    fn normalize_strips_topic_suffix() {
        assert_eq!(
            normalize_youtube_artist("ROSALÍA - Topic"),
            Some("ROSALÍA".into())
        );
        assert_eq!(
            normalize_youtube_artist("ROSALÍA – Topic"),
            Some("ROSALÍA".into())
        );
        assert_eq!(
            normalize_youtube_artist("ROSALÍA — Topic"),
            Some("ROSALÍA".into())
        );
    }

    #[test]
    fn normalize_splits_camel_case() {
        assert_eq!(
            normalize_youtube_artist("SabrinaCarpenter"),
            Some("Sabrina Carpenter".into())
        );
        assert_eq!(
            normalize_youtube_artist("ROSALÍAVEVO"),
            Some("ROSALÍA".into())
        );
    }

    #[test]
    fn normalize_passthrough_clean_name() {
        assert_eq!(normalize_youtube_artist("Madonna"), Some("Madonna".into()));
        assert_eq!(
            normalize_youtube_artist("Sabrina Carpenter"),
            Some("Sabrina Carpenter".into())
        );
    }

    #[test]
    fn normalize_returns_none_for_empty() {
        assert_eq!(normalize_youtube_artist(""), None);
        assert_eq!(normalize_youtube_artist("   "), None);
        assert_eq!(normalize_youtube_artist("VEVO"), None);
    }

    #[test]
    fn relevance_and_post_overlap_do_not_falsely_discard_valid_lrclib_doc_for_yt_lyric_video() {
        // This is the repro case for "i hate boston" (MngppG2JXpA) and "poison poison":
        // yt-dlp canonical + sanitize produces title with "Artist - Title (Official Lyric Video)"
        // artist may be "YouTube" (no override). The post-filter in prefetch/resolve and
        // doc_relevance must still accept a correct LRCLIB doc whose lyrics contain the
        // song title words.
        let noisy_title = "Reneé Rapp - I Hate Boston (Official Lyric Video)";
        let artist = "YouTube"; // common when extension metadata is weak
        let real_lyrics_lines = vec![
            "I was just a tourist",
            "You got to be a big hometown hero",
            "How'd you make me hate Boston?",
            "It's not its fault that you don't love me",
            "And casual's the way you chose to leave",
        ];
        let doc = LyricDocument {
            timing_quality: Default::default(),
            source: "lrclib".to_string(),
            track_title: "I Hate Boston".to_string(),
            artist: "Reneé Rapp".to_string(),
            synced: true,
            current_line_id: None,
            lines: real_lyrics_lines
                .into_iter()
                .enumerate()
                .map(|(i, t)| LyricLine {
                    id: format!("l{}", i),
                    text: t.to_string(),
                    timestamp_ms: Some(i as u64 * 1000),
                    is_instrumental: false,
                    words: vec![],
                })
                .collect(),
            calibration_offset_ms: 0,
        };

        // doc_relevance (used in get_lyrics + prefetch inner checks)
        let rel = doc_relevance_score(noisy_title, artist, &doc);
        assert!(
            rel >= 0.15,
            "relevance should accept valid match for noisy YT title, got {}",
            rel
        );

        // Post-filter now uses recall of clean *song title* tokens (not jaccard over polluted
        // title+artist vs full lyrics text). This must be high for a correct doc.
        let cleaned = crate::track_normalization::clean_youtube_title(noisy_title);
        let song_title = crate::track_normalization::split_artist_title_parts(&cleaned)
            .map(|(_, t)| t.to_string())
            .unwrap_or(cleaned);
        let req_toks: std::collections::HashSet<_> =
            normalized_tokens(&song_title).into_iter().collect();
        let doc_text: String = doc.lines.iter().map(|l| l.text.as_str()).collect();
        let doc_toks: std::collections::HashSet<_> =
            normalized_tokens(&doc_text).into_iter().collect();
        let recall = if req_toks.is_empty() {
            1.0
        } else {
            let inter = req_toks.intersection(&doc_toks).count();
            inter as f64 / req_toks.len() as f64
        };
        assert!(
            recall >= 0.5,
            "post overlap filter must not discard valid lyrics (would produce empty), recall={}",
            recall
        );
    }

    #[test]
    fn relevance_accepts_apostrophe_title_for_apostrophe_less_video_title() {
        // Real log case (2026-07-02, videoId 7ixW54J6bEo): the video title is
        // "Sabrina Carpenter - Nobodys Son (Live On Saturday Night Live / 2025)"
        // (no apostrophe) while LRCLIB's correct doc is titled "Nobody's Son"
        // (curly apostrophe). Tokenizing the apostrophe as a separator split
        // "Nobody's" into {nobody, s}, so it never matched "nobodys" and the
        // relevance gate discarded a correct, synced doc scored 1100 by the
        // LRCLIB search selector.
        let video_title = "Sabrina Carpenter - Nobodys Son (Live On Saturday Night Live / 2025)";
        let artist = "Sabrina Carpenter";
        let real_lyrics_lines = vec![
            "You could've been a preacher's son",
            "You could've been a teacher's son",
            "But no, you had to be nobody's son",
            "Nobody's son, nobody's son",
            "You're nobody's son",
        ];
        let doc = LyricDocument {
            timing_quality: Default::default(),
            source: "lrclib".to_string(),
            track_title: "Nobody\u{2019}s Son".to_string(),
            artist: "Carpenter Sabrina".to_string(),
            synced: true,
            current_line_id: None,
            lines: real_lyrics_lines
                .into_iter()
                .enumerate()
                .map(|(i, t)| LyricLine {
                    id: format!("l{}", i),
                    text: t.to_string(),
                    timestamp_ms: Some(i as u64 * 1000),
                    is_instrumental: false,
                    words: vec![],
                })
                .collect(),
            calibration_offset_ms: 0,
        };

        let rel = doc_relevance_score(video_title, artist, &doc);
        assert!(
            rel >= 0.15,
            "relevance must accept the correct doc across apostrophe variants, got {}",
            rel
        );
    }

    #[test]
    fn normalized_tokens_treat_apostrophes_as_joiners() {
        // "Nobody's" (curly or ASCII) and "Nobodys" must produce the same token.
        assert_eq!(
            normalized_tokens("Nobody\u{2019}s Son"),
            vec!["nobodys", "son"]
        );
        assert_eq!(normalized_tokens("Nobody's Son"), vec!["nobodys", "son"]);
        assert_eq!(normalized_tokens("Nobodys Son"), vec!["nobodys", "son"]);
        // Non-apostrophe separators still split.
        assert_eq!(
            normalized_tokens("don't stop-me now"),
            vec!["dont", "stop", "me", "now"]
        );
    }

    #[test]
    fn sanitize_strips_live_lounge_session_suffix() {
        // Real log case (videoId LJTZXZWxEAY vs BBCRadio1): the studio "the cure"
        // resolves on LRCLIB, but "the cure in the Live Lounge" returned none because
        // the session suffix polluted the search title.
        assert_eq!(
            sanitize_youtube_title("Olivia Rodrigo - the cure in the Live Lounge"),
            "Olivia Rodrigo - the cure"
        );
    }

    #[test]
    fn sanitize_strips_live_on_show_session_suffix() {
        // Real log case class (e.g. "RAYE LIVE on The Late Show"): a live-TV session
        // suffix must not pollute the LRCLIB/Netease search title.
        assert_eq!(
            sanitize_youtube_title("RAYE - Genesis LIVE on The Late Show"),
            "RAYE - Genesis"
        );
    }

    #[test]
    fn sanitize_strips_official_lyric_video_suffix() {
        // Real log case (videoId OuxKGJA5HAM): sanitize_youtube_title previously lacked
        // the "(Official Lyric Video)" suffix that the canonical clean_youtube_title
        // already strips — the live search path used the weaker cleaner.
        assert_eq!(
            sanitize_youtube_title("Reneé Rapp - Poison Poison (Official Lyric Video)"),
            "Reneé Rapp - Poison Poison"
        );
    }

    fn doc_with_lines(track_title: &str, lines: &[&str]) -> LyricDocument {
        LyricDocument {
            timing_quality: Default::default(),
            source: "test".into(),
            track_title: track_title.into(),
            artist: "Artist".into(),
            synced: true,
            current_line_id: None,
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, t)| LyricLine {
                    id: format!("l{i}"),
                    text: (*t).to_string(),
                    timestamp_ms: Some(i as u64 * 1000),
                    is_instrumental: false,
                    words: vec![],
                })
                .collect(),
            calibration_offset_ms: 0,
        }
    }

    #[test]
    fn song_title_recall_high_for_correct_doc() {
        let doc = doc_with_lines(
            "I Hate Boston",
            &["How'd you make me hate Boston?", "I was just a tourist"],
        );
        let recall = song_title_recall("Reneé Rapp - I Hate Boston (Official Lyric Video)", &doc);
        assert!(
            recall >= 0.5,
            "correct doc should have high recall, got {recall}"
        );
    }

    #[test]
    fn song_title_recall_low_for_wrong_song() {
        let doc = doc_with_lines(
            "Some Other Song",
            &[
                "completely unrelated words here",
                "nothing matching whatsoever",
            ],
        );
        let recall = song_title_recall("Reneé Rapp - I Hate Boston (Official Lyric Video)", &doc);
        assert!(
            recall < 0.5,
            "wrong-song doc should have low recall, got {recall}"
        );
    }

    #[test]
    fn song_title_recall_passes_numeric_feat_title() {
        // "10:35 (feat. Tate McRae)": the digits and guest-artist tokens never appear
        // in the lyrics, yet the doc is correct. Must not be falsely discarded (the
        // bad-content discard that dropped Tiësto "10:35" when LRCLIB was slow).
        let doc = doc_with_lines(
            "10:35",
            &["I don't wanna go home tonight", "stay a little longer"],
        );
        let recall = song_title_recall("Tiësto - 10:35 (feat. Tate McRae)", &doc);
        assert!(
            recall >= 0.5,
            "numeric/feat title must not be discarded, got {recall}"
        );
    }

    #[test]
    fn song_title_recall_pure_numeric_title_is_trusted() {
        // An all-numeric title has no lyric-bearing words — defer to relevance, trust it.
        let doc = doc_with_lines("10:35", &["completely unrelated content here"]);
        assert_eq!(song_title_recall("10:35", &doc), 1.0);
    }

    #[test]
    fn song_title_recall_strips_feat_so_real_title_matches() {
        // The real title word IS in the lyrics; the "(feat. X)" suffix must not dilute
        // recall below the gate.
        let doc = doc_with_lines(
            "Espresso",
            &[
                "working late cause I'm a singer",
                "that's that me espresso yeah",
            ],
        );
        let recall = song_title_recall("Sabrina Carpenter - Espresso (feat. Someone)", &doc);
        assert!(
            recall >= 0.5,
            "feat suffix must not dilute a real title match, got {recall}"
        );
    }

    #[test]
    fn song_title_recall_still_rejects_wrong_song_with_feat() {
        // Guard: a genuinely wrong doc is still rejected even when the title has a feat
        // suffix — the alphabetic title word ("espresso") still gates.
        let doc = doc_with_lines(
            "x",
            &["totally different words", "nothing matches at all here"],
        );
        let recall = song_title_recall("Sabrina Carpenter - Espresso (feat. Someone)", &doc);
        assert!(
            recall < 0.5,
            "wrong doc must still be rejected, got {recall}"
        );
    }
}

#[cfg(test)]
mod timing_quality_tests {
    use super::*;

    #[test]
    fn metadata_correction_legacy_wire_document_does_not_claim_calibration() {
        let document: LyricDocument = serde_json::from_value(serde_json::json!({
            "source":"netease", "trackTitle":"Synthetic track", "synced":true, "lines":[]
        }))
        .unwrap();
        assert_eq!(document.timing_quality, LyricTimingQuality::Provider);
    }

    #[test]
    fn metadata_correction_trusted_timing_survives_wire_round_trip() {
        let document = LyricDocument {
            timing_quality: LyricTimingQuality::Calibrated,
            ..Default::default()
        };
        let wire = serde_json::to_value(&document).unwrap();
        assert_eq!(wire["timingQuality"], "calibrated");
        assert_eq!(
            serde_json::from_value::<LyricDocument>(wire).unwrap(),
            document
        );
    }
}

#[cfg(test)]
mod document_identity_wire_tests {
    use super::LyricDocument;

    #[test]
    fn document_wire_identity_distinguishes_artist_correction_for_same_title() {
        let wire = |artist: &str| {
            serde_json::to_value(LyricDocument {
                track_title: "Same Song".into(),
                artist: artist.into(),
                ..Default::default()
            })
            .unwrap()["trackIdentity"]
                .clone()
        };
        assert_ne!(wire("First Artist"), wire("Second Artist"));
        assert_eq!(wire("First ArtistVEVO"), wire("First Artist"));
    }

    #[test]
    fn document_wire_identity_uses_the_same_canonical_song_title() {
        for title in [
            "Artist - First Song (Official Video)",
            "First Song (Lyric Video)",
        ] {
            let document = LyricDocument {
                track_title: title.into(),
                ..Default::default()
            };
            let wire = serde_json::to_value(document).unwrap();
            assert_eq!(wire["trackIdentity"], "10:first song");
        }
    }

    #[test]
    fn old_cache_reads_without_identity_and_gains_it_when_replayed() {
        let document: LyricDocument = serde_json::from_value(serde_json::json!({
            "trackTitle": "Artist - Second Song (Official Video)", "source": "netease", "lines": []
        }))
        .unwrap();
        assert_eq!(
            serde_json::to_value(document).unwrap()["trackIdentity"],
            "11:second song"
        );
    }
}


#[cfg(test)]
mod youtube_noise_tests {
    use super::*;

    #[test]
    fn normalization_strips_youtube_noise() {
        let title = sanitize_youtube_title("Olivia Rodrigo - the cure (Official Video)").to_lowercase();
        assert!(title.contains("the cure"), "{title}");
        assert!(!title.contains("official"), "{title}");
        assert_eq!(normalize_youtube_artist("OliviaRodrigoVEVO"), Some("Olivia Rodrigo".into()));
    }
}
