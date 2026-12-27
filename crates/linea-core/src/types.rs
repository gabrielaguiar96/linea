// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/types.rs (+ timestamp_types.rs, document_wire.rs)
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::text::words;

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

/// Only a trusted fit to the video itself, its audio or its captions, may promote provider timing. Persist this with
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
    /// The length of the recording its times are of, as far as its catalog says.
    #[serde(default)]
    pub length_ms: Option<u64>,
    /// These lyrics in the catalog of their `source` (LRCLIB's or NetEase's own number); `None` where it has none.
    #[serde(default)]
    pub catalog_id: Option<i64>,
    /// The rule that chose this text among the ones there were (`crate::lyrics::wording::RULE`); 0 in what was kept before it.
    #[serde(default)]
    pub chosen_by: u32,
}

/// Times are of a recording whose length differs from theirs by this much at most.
const SAME_RECORDING_MS: u64 = 3_000;

impl LyricDocument {
    /// Whether it has times, and they may be of a recording of `duration_ms`. A length nobody knows says nothing against them.
    pub fn times_are_of(&self, duration_ms: Option<u64>) -> bool {
        let said = |length: Option<u64>| length.filter(|length| *length > 0);
        let known = said(self.length_ms).zip(said(duration_ms)).filter(|_| self.timing_quality == LyricTimingQuality::Provider);
        self.synced && known.is_none_or(|(own, playing)| own.abs_diff(playing) <= SAME_RECORDING_MS)
    }

    /// The same lyrics with no times: they are read, and no line is lit.
    pub fn untimed(mut self) -> Self {
        for line in &mut self.lines {
            line.timestamp_ms = None;
            line.words.clear();
        }
        Self { synced: false, calibration_offset_ms: 0, ..self }
    }

    /// All of its lines, one on each line.
    pub fn text(&self) -> String {
        self.lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
    }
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
            #[serde(skip_serializing_if = "Option::is_none")]
            length_ms: Option<u64>,
            #[serde(skip_serializing_if = "Option::is_none")]
            catalog_id: Option<i64>,
            #[serde(skip_serializing_if = "is_zero")]
            chosen_by: u32,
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
            length_ms: self.length_ms,
            catalog_id: self.catalog_id,
            chosen_by: self.chosen_by,
        }
        .serialize(serializer)
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn is_zero_offset(value: &i64) -> bool {
    *value == 0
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
    // The channel suffixes and the words run together, by the one rule `track_normalization` keeps for them.
    let name = crate::track_normalization::strip_channel_suffix(artist.trim()).trim();
    (!name.is_empty()).then(|| crate::track_normalization::split_camel_case_artist(name))
}

pub fn looks_like_ttml_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.ends_with(".ttml")
        || lower.contains("ttml+xml")
        || lower.contains("ttml%2bxml")
        || lower.contains("/ttml/")
}

/// Compute a relevance score [0,1] between a search request (title+artist) and a LyricDocument.
/// Used to reject obviously wrong matches caused by polluted titles in providers.
/// High score = likely correct lyrics for this track.
pub fn doc_relevance_score(request_title: &str, request_artist: &str, doc: &LyricDocument) -> f64 {
    // Use *song title only* (strip "Artist - " and video noise) so artist name and
    // "(Official Lyric Video)" tokens do not dilute the score or cause false low-relevance
    // discard for otherwise correct web results.
    let song_title = song_sung(request_title, &[request_artist, &doc.artist]);
    let req = if request_artist.trim().is_empty() {
        song_title.clone()
    } else {
        format!("{} {}", song_title, request_artist)
    };
    let req_toks: HashSet<_> = words(&req).into_iter().collect();
    if req_toks.is_empty() {
        return 1.0;
    }

    let doc_title_toks: HashSet<_> = words(&doc.track_title).into_iter().collect();
    let doc_text_toks: HashSet<_> = words(&doc.text()).into_iter().collect();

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

/// What a title says that the lyrics may too: the song's name, without its artist nor the recording it is. With no artist known,
/// the dash alone parts it.
fn song_sung(title: &str, artists: &[&str]) -> String {
    use crate::track_normalization::{clean_youtube_title, song_of, split_artist_title_parts, without_recording};
    let cleaned = clean_youtube_title(title);
    let nobody = artists.iter().all(|artist| artist.trim().is_empty() || crate::lyrics::guards::artist_is_placeholder(artist));
    let song = if nobody { split_artist_title_parts(&cleaned).map_or(cleaned.as_str(), |(_, song)| song.trim()) } else { song_of(&cleaned, artists) };
    without_recording(song).unwrap_or(song).to_string()
}

/// How much of the *clean song title* is sung in the document's text ([`crate::text::recall`]): a wrong song's usually does
/// not say it. 1 when the title has no letters ("10:35"): it cannot be judged, and is not refused for it.
pub fn song_title_recall(request_title: &str, request_artist: &str, doc: &LyricDocument) -> f64 {
    crate::text::recall(&title_sung(request_title, &[request_artist, &doc.artist]), &doc.text())
}

/// Whether the lyrics sing the song's title, as far as that proves anything: a title with no letters proves nothing.
pub(crate) fn sings_its_title(request_title: &str, request_artist: &str, doc: &LyricDocument) -> bool {
    sings_the_title(request_title, &[request_artist, &doc.artist], doc)
}

/// [`sings_its_title`], where the title may name any of `artists`.
pub(crate) fn sings_the_title(title: &str, artists: &[&str], doc: &LyricDocument) -> bool {
    let sung = title_sung(title, artists);
    sung.chars().any(char::is_alphabetic) && crate::text::recall(&sung, &doc.text()) >= 0.5
}

/// [`song_sung`] without the guests' credit, which is never sung.
pub(crate) fn title_sung(title: &str, artists: &[&str]) -> String {
    strip_parenthetical_feature(&crate::track_normalization::strip_feature_suffix(&song_sung(title, artists)))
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
            length_ms: None,
            catalog_id: None,
            chosen_by: 0,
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
            words(&song_title).into_iter().collect();
        let doc_text: String = doc.lines.iter().map(|l| l.text.as_str()).collect();
        let doc_toks: std::collections::HashSet<_> =
            words(&doc_text).into_iter().collect();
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
            length_ms: None,
            catalog_id: None,
            chosen_by: 0,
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
            words("Nobody\u{2019}s Son"),
            vec!["nobodys", "son"]
        );
        assert_eq!(words("Nobody's Son"), vec!["nobodys", "son"]);
        assert_eq!(words("Nobodys Son"), vec!["nobodys", "son"]);
        // Non-apostrophe separators still split.
        assert_eq!(
            words("don't stop-me now"),
            vec!["dont", "stop", "me", "now"]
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
            length_ms: None,
            catalog_id: None,
            chosen_by: 0,
        }
    }

    #[test]
    fn song_title_recall_high_for_correct_doc() {
        let doc = doc_with_lines(
            "I Hate Boston",
            &["How'd you make me hate Boston?", "I was just a tourist"],
        );
        let recall = song_title_recall("Reneé Rapp - I Hate Boston (Official Lyric Video)", "Reneé Rapp", &doc);
        assert!(
            recall >= 0.5,
            "correct doc should have high recall, got {recall}"
        );
    }

    /// The guest's name is no word of the song's.
    #[test]
    fn a_title_with_no_letters_but_its_guests_is_not_sung() {
        let doc = doc_with_lines("10:35", &["somebody wrote this"]);
        for title in ["10:35", "10:35 (feat. Ana Luz)", "10:35 [ft. Ana Luz]", "10:35 feat. Ana Luz", "Artist - 10:35 (feat. Ana Luz)"] {
            assert!(!sings_its_title(title, "Artist", &doc), "{title}");
        }
        assert!(sings_its_title("Somebody (feat. Ana Luz)", "Artist", &doc));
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
        let recall = song_title_recall("Reneé Rapp - I Hate Boston (Official Lyric Video)", "Reneé Rapp", &doc);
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
        let recall = song_title_recall("Tiësto - 10:35 (feat. Tate McRae)", "Tiësto", &doc);
        assert!(
            recall >= 0.5,
            "numeric/feat title must not be discarded, got {recall}"
        );
    }

    #[test]
    fn song_title_recall_pure_numeric_title_is_trusted() {
        // An all-numeric title has no lyric-bearing words — defer to relevance, trust it.
        let doc = doc_with_lines("10:35", &["completely unrelated content here"]);
        assert_eq!(song_title_recall("10:35", "", &doc), 1.0);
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
        let recall = song_title_recall("Sabrina Carpenter - Espresso (feat. Someone)", "Sabrina Carpenter", &doc);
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
        let recall = song_title_recall("Sabrina Carpenter - Espresso (feat. Someone)", "Sabrina Carpenter", &doc);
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

    #[test]
    fn times_are_of_a_recording_as_long_as_their_own() {
        let of = |length_ms| LyricDocument { synced: true, length_ms, ..Default::default() };
        for (own, playing, theirs) in [(Some(198_000), Some(201_000), true), (Some(198_000), Some(216_480), false), (Some(244_000), Some(220_000), false), (None, Some(1), true), (Some(1), None, true), (Some(198_000), Some(0), true), (Some(0), Some(198_000), true)] {
            assert_eq!(of(own).times_are_of(playing), theirs, "{own:?} {playing:?}");
        }
        assert!(LyricDocument { timing_quality: LyricTimingQuality::Calibrated, ..of(Some(198_000)) }.times_are_of(Some(216_480)), "times of the video itself");
        assert!(!LyricDocument { synced: false, ..of(None) }.times_are_of(None), "no times");
        let wire = serde_json::to_value(of(Some(198_000))).unwrap();
        assert_eq!(serde_json::from_value::<LyricDocument>(wire).unwrap().length_ms, Some(198_000), "kept in the cache");
    }

    #[test]
    fn its_number_in_the_catalog_goes_on_the_wire_only_where_it_has_one() {
        let document = LyricDocument { catalog_id: Some(3_396_226), ..Default::default() };
        let wire = serde_json::to_value(&document).unwrap();
        assert_eq!(wire["catalogId"], 3_396_226);
        assert_eq!(serde_json::from_value::<LyricDocument>(wire).unwrap(), document);
        assert!(serde_json::to_value(LyricDocument::default()).unwrap().get("catalogId").is_none());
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
        let title = crate::track_normalization::clean_youtube_title("Olivia Rodrigo - the cure (Official Video)").to_lowercase();
        assert!(title.contains("the cure"), "{title}");
        assert!(!title.contains("official"), "{title}");
        assert_eq!(normalize_youtube_artist("OliviaRodrigoVEVO"), Some("Olivia Rodrigo".into()));
    }
}
