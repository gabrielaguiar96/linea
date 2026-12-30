// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/netease.rs
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

use super::guards::{artist_verdict, evidence, is_another_artists, Verdict};
use super::lrclib::likeliest_name;
use super::provider::ProviderHit;
use super::{parse_lrc_lines, LyricDocument, LyricLine, LyricsTrackRequest};
use crate::http::{client_builder, read_json, ReadError};
use crate::text::{names_overlap, words};
use crate::track_normalization::{clean_youtube_title, same_title, song_of, split_brackets, strip_all_parenthetical, without_recording};
use crate::types::strip_parenthetical_feature;

static NETEASE_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub(super) fn netease_client() -> &'static reqwest::Client {
    NETEASE_CLIENT.get_or_init(|| {
        client_builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("reqwest client builder should not fail")
    })
}

/// Production NetEase.
pub const NETEASE_BASE_URL: &str = "https://music.163.com";

const METADATA_PREFIXES: &[&str] = &[
    // Chinese credit tags
    "\u{4f5c}\u{8bcd}",         // 作词 (lyricist)
    "\u{4f5c}\u{66f2}",         // 作曲 (composer)
    "\u{7f16}\u{66f2}",         // 编曲 (arranger)
    "\u{5236}\u{4f5c}\u{4eba}", // 制作人 (producer)
    // 艺人制作统筹 — end-credit on NetEase/LRCLIB English tracks
    // (owner log: "艺人制作统筹 : Ricky Reed" on Back to You).
    "\u{827a}\u{4eba}\u{5236}\u{4f5c}\u{7edf}\u{7b79}", // 艺人制作统筹
    "\u{5236}\u{4f5c}\u{7edf}\u{7b79}",                 // 制作统筹
    "\u{827a}\u{4eba}\u{7edf}\u{7b79}",                 // 艺人统筹
    "\u{97f3}\u{4e50}\u{5236}\u{4f5c}",                 // 音乐制作
    "\u{6267}\u{884c}\u{5236}\u{4f5c}",                 // 执行制作
    "\u{539f}\u{66f2}",                                 // 原曲 (original composition)
    "\u{8bcd}\u{ff1a}",                                 // 词：(lyricist short)
    "\u{8bcd}:",                                        // 词:
    "\u{66f2}\u{ff1a}",                                 // 曲：(composer short)
    "\u{66f2}:",                                        // 曲:
    "\u{6df7}\u{97f3}",                                 // 混音 (mixing)
    "\u{6bcd}\u{5e26}",                                 // 母带 (mastering)
    "\u{5f55}\u{97f3}",                                 // 录音 (recording)
    "\u{5409}\u{4ed6}",                                 // 吉他 (guitar)
    "\u{548c}\u{58f0}",                                 // 和声 (harmony)
    "\u{540e}\u{671f}",                                 // 后期 (post-production)
    "\u{6587}\u{6848}",                                 // 文案 (copywriting)
    "\u{4f01}\u{5212}",                                 // 企划 (A&R)
    "\u{51fa}\u{54c1}",                                 // 出品 (presented by)
    "\u{76d1}\u{5236}",                                 // 监制 (executive producer)
    "\u{6b4c}\u{66f2}\u{540d}",                         // 歌曲名 (song name)
    "\u{6b4c}\u{624b}",                                 // 歌手 (singer)
    "\u{4e13}\u{8f91}",                                 // 专辑 (album)
    "\u{97f3}\u{9891}\u{52a9}\u{7406}",                 // 音频助理 (audio assistant)
    "\u{8d1d}\u{65af}",                                 // 贝斯 (bass)
    "\u{4eba}\u{58f0}",                                 // 人声 (vocals)
    "\u{9f13}\u{7f16}\u{7a0b}",                         // 鼓编程 (drum programming)
    "\u{9644}\u{52a0}\u{5236}\u{4f5c}",                 // 附加制作 (additional production)
    "\u{5409}\u{4ed6}\u{624b}",                         // 吉他手 (guitarist)
    "\u{9524}\u{7434}",                                 // 键盘 (keyboards)
    "\u{5f26}\u{4e50}",                                 // 弦乐 (strings)
    "\u{6df7}\u{97f3}\u{5e08}",                         // 混音师 (mixing engineer)
    "\u{6bcd}\u{5e26}\u{5e08}",                         // 母带工程师 (mastering engineer)
    "\u{53d1}\u{884c}",                                 // 发行 (distribution)
    // English credit tags
    "Lyrics by",
    "Lyricist:",
    "Composed by",
    "Music by",
    "Arranged by",
    "Arrangement:",
    "Produced by",
    "Mixed by",
    "Mastered by",
    "Written by",
    "Copyright",
    "All rights reserved",
    // Structural
    "OP:",
    "SP:",
    "歌曲名：",
    "歌手：",
    "专辑：",
];

fn is_metadata_line(text: &str) -> bool {
    let trimmed = text.trim();
    if METADATA_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
    {
        return true;
    }
    // Credits sometimes embed the role after a thin space / fullwidth colon
    // without being the absolute first scalar — strip common bullet/noise.
    let stripped = trimmed.trim_start_matches(['•', '·', '-', '–', '—', '*', '★', '☆', ' ']);
    stripped != trimmed
        && METADATA_PREFIXES
            .iter()
            .any(|prefix| stripped.starts_with(prefix))
}

pub(crate) fn filter_metadata_lines(lines: Vec<LyricLine>) -> Vec<LyricLine> {
    lines
        .into_iter()
        .filter(|line| !is_metadata_line(&line.text))
        .collect()
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResponse {
    code: i32,
    result: Option<NetEaseSearchResult>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResult {
    songs: Option<Vec<NetEaseSong>>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSong {
    id: i64,
    name: String,
    artists: Option<Vec<NetEaseArtist>>,
    /// In milliseconds.
    #[serde(default)]
    duration: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct NetEaseArtist {
    name: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct NetEaseLyricsResponse {
    code: i32,
    lrc: Option<NetEaseLrcField>,
    tlyric: Option<NetEaseLrcField>,
}

#[derive(Debug, Deserialize)]
struct NetEaseLrcField {
    lyric: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum NetEaseError {
    #[error("NetEase request failed: {0}")]
    Request(#[from] ReadError),
    /// HTTP 200 with an error code in the body (rate limit, anti-abuse check).
    #[error("NetEase answered code {0}")]
    Api(i32),
}

impl From<reqwest::Error> for NetEaseError {
    fn from(error: reqwest::Error) -> Self {
        NetEaseError::Request(error.into())
    }
}

/// Check whether parenthetical qualifiers from the Netease song name are
/// incompatible with the track's qualifiers.  Returns `true` when the
/// qualifiers clearly refer to different versions (e.g. "live from
/// rehearsal" vs "live from glastonbury").
///
/// Returns `false` (no mismatch) when either side has no qualifiers, or
/// when the qualifiers share at least one distinctive (non-filler) token.
pub(crate) fn parenthetical_qualifiers_mismatch(track_title: &str, song_name: &str) -> bool {
    let track_quals = split_brackets(track_title).1;
    let song_quals = split_brackets(song_name).1;

    if track_quals.is_empty() || song_quals.is_empty() {
        return false;
    }

    let filler: HashSet<&str> = [
        "live",
        "from",
        "the",
        "a",
        "an",
        "at",
        "in",
        "on",
        "of",
        "by",
        "official",
        "original",
        "version",
        "remaster",
        "remastered",
    ]
    .into();

    let distinctive_tokens = |quals: &[String]| -> HashSet<String> {
        quals
            .iter()
            .flat_map(|q| words(q))
            .filter(|t| !filler.contains(t.as_str()))
            .collect()
    };

    let track_distinctive = distinctive_tokens(&track_quals);
    let song_distinctive = distinctive_tokens(&song_quals);

    // If either side has no distinctive tokens, we can't judge — no mismatch.
    if track_distinctive.is_empty() || song_distinctive.is_empty() {
        return false;
    }

    track_distinctive.intersection(&song_distinctive).count() == 0
}

/// Validate that a Netease search result actually corresponds to the
/// requested track: its artist ([`is_another_artists`]), base-title overlap
/// (parenthetical stripped) and parenthetical-qualifier compatibility.
fn netease_result_matches_track(track: &LyricsTrackRequest, song_name: &str, artists: &[NetEaseArtist], duration_ms: Option<u64>) -> bool {
    if is_another_artists(track, song_name, &names_of(artists), duration_ms) {
        return false;
    }
    // The song alone: "- Remastered 2011" is in the names of many.
    let base = |title: &str| {
        let cleaned = clean_youtube_title(title);
        let song = song_of(&cleaned, &[&track.artist, &names_of(artists)]);
        strip_all_parenthetical(without_recording(song).unwrap_or(song))
    };
    // "live from rehearsal" vs "live from glastonbury" has no distinctive overlap → mismatch.
    names_overlap(&base(&track.title), &base(song_name)) && !parenthetical_qualifiers_mismatch(&track.title, song_name)
}

fn names_of(artists: &[NetEaseArtist]) -> String {
    artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// What it is searched for: the artist and not their channel, the song without its video's labels, its guests nor its recording.
fn search_text(track: &LyricsTrackRequest) -> String {
    let (artist, title) = likeliest_name(track);
    let title = strip_parenthetical_feature(&title);
    format!("{artist} {}", without_recording(&title).unwrap_or(&title)).trim().to_string()
}

/// How sure it is that a song found is the one asked for: 2 with its title and its artist alone, 1 with somebody else beside
/// them, and 0 when the names only resemble.
fn sureness(track: &LyricsTrackRequest, song: &NetEaseSong) -> u8 {
    let artist = song.artists.as_deref().map_or_else(|| track.artist.clone(), names_of);
    let exact = same_title(&track.title, &song.name, &[&track.artist, &artist]) && artist_verdict(&track.artist, &artist) != Verdict::Different;
    evidence(track, &artist, exact)
}

pub async fn fetch_lyrics(
    base_url: &str,
    track: &LyricsTrackRequest,
) -> Result<Option<ProviderHit>, NetEaseError> {
    let query = search_text(track);

    let search_params: &[(&str, &str)] = &[("s", query.as_str()), ("type", "1"), ("limit", "5")];
    let search_response = netease_client()
        .get(format!("{base_url}/api/search/get"))
        .query(search_params)
        .header("User-Agent", "Linea/0.1.0")
        .header("Referer", "https://music.163.com")
        .send()
        .await?
        .error_for_status()?;
    let search_response: NetEaseSearchResponse = read_json(search_response).await?;

    if search_response.code != 200 {
        return Err(NetEaseError::Api(search_response.code));
    }

    let song = search_response
        .result
        .and_then(|r| r.songs)
        .and_then(|songs| {
            let own = songs.into_iter().filter(|s| netease_result_matches_track(track, &s.name, s.artists.as_deref().unwrap_or_default(), s.duration));
            // Of those as sure, the first: it is NetEase's order.
            own.min_by_key(|song| std::cmp::Reverse(sureness(track, song)))
        });

    let Some(song) = song else {
        return Ok(None);
    };

    let id_str = song.id.to_string();
    let lyrics_params: &[(&str, &str)] = &[
        ("id", id_str.as_str()),
        ("lv", "-1"),
        ("kv", "-1"),
        ("tv", "-1"),
    ];
    let lyrics_response = netease_client()
        .get(format!("{base_url}/api/song/lyric"))
        .query(lyrics_params)
        .header("User-Agent", "Linea/0.1.0")
        .header("Referer", "https://music.163.com")
        .send()
        .await?
        .error_for_status()?;
    let lyrics_response: NetEaseLyricsResponse = read_json(lyrics_response).await?;

    if lyrics_response.code != 200 {
        return Err(NetEaseError::Api(lyrics_response.code));
    }

    let lrc_text = match lyrics_response.lrc.and_then(|l| l.lyric) {
        Some(text) => text,
        None => return Ok(None),
    };

    let lrc_text = lrc_text.trim();
    if lrc_text.is_empty() {
        return Ok(None);
    }

    let lines = parse_lrc_lines(lrc_text);
    if lines.is_empty() {
        return Ok(None);
    }

    let total_before = lines.len();
    let lines = filter_metadata_lines(lines);

    // Reject if filtering left too few lines — real songs have at least
    // a handful of lyric lines.  A response where most lines were metadata
    // and only 1-4 survived is almost certainly garbage (unrecognized
    // metadata variant, not actual lyrics).
    const MIN_LYRIC_LINES: usize = 5;
    if lines.len() < MIN_LYRIC_LINES {
        return Ok(None);
    }

    // Reject if metadata lines were the overwhelming majority — this
    // catches responses that are mostly credits/metadata with a few
    // stray non-lyric lines that happen to survive the prefix filter.
    if total_before > 0 && lines.len() * 10 < total_before * 3 {
        return Ok(None);
    }

    let artist = song.artists.as_deref().map_or_else(|| track.artist.clone(), names_of);
    let duration_ms = song.duration.filter(|length| *length > 0);
    Ok(Some(ProviderHit {
        exact: sureness(track, &song) > 0,
        duration_ms,
        unanswered: false,
        instrumental: false,
        others: Vec::new(),
        document: LyricDocument {
            source: "netease".to_string(),
            track_title: song.name,
            artist,
            synced: true,
            lines,
            length_ms: duration_ms,
            catalog_id: Some(song.id),
            ..Default::default()
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_track(title: &str, artist: &str) -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: title.to_string(),
            artist: artist.to_string(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: None,
            source_url: None,
        }
    }

    fn artists(names: &[&str]) -> Vec<NetEaseArtist> {
        names
            .iter()
            .map(|n| NetEaseArtist {
                name: n.to_string(),
            })
            .collect()
    }

    // ── netease_result_matches_track tests ────────────────────────────

    #[test]
    fn matches_exact_title_and_artist() {
        let track = make_track("Head On", "Artist");
        assert!(netease_result_matches_track(
            &track,
            "Head On",
            &artists(&["Artist"]), None));
    }

    #[test]
    fn matches_strips_official_video_parenthetical() {
        let track = make_track("Head On (Official Video)", "Artist");
        assert!(netease_result_matches_track(
            &track,
            "Head On",
            &artists(&["Artist"]), None));
    }

    #[test]
    fn matches_case_insensitive() {
        let track = make_track("head on", "artist");
        assert!(netease_result_matches_track(
            &track,
            "Head On",
            &artists(&["Artist"]), None));
    }

    #[test]
    fn rejects_unrelated_title() {
        let track = make_track("Bohemian Rhapsody", "Queen");
        assert!(!netease_result_matches_track(
            &track,
            "Shape of You",
            &artists(&["Ed Sheeran"]), None));
    }

    #[test]
    fn rejects_empty_track_title() {
        let track = make_track("", "Artist");
        assert!(!netease_result_matches_track(
            &track,
            "Some Song",
            &artists(&["Artist"]), None));
    }

    #[test]
    fn matches_featured_in_song_name() {
        let track = make_track("God's Plan (feat. Drake)", "Drake");
        assert!(netease_result_matches_track(
            &track,
            "God's Plan",
            &artists(&["Drake"]), None));
    }

    #[test]
    fn rejects_wrong_artist() {
        let track = make_track("obsessed", "Olivia Rodrigo");
        assert!(!netease_result_matches_track(
            &track,
            "obsessed",
            &artists(&["Some Other Artist"]), None));
    }

    // ── Bug scenario: rehearsal vs glastonbury ────────────────────────

    #[test]
    fn rejects_different_live_version_glastonbury_vs_rehearsal() {
        let track = make_track(
            "Olivia Rodrigo - obsessed (live from rehearsal)",
            "Olivia Rodrigo",
        );
        // Netease returns Glastonbury version — different live performance.
        assert!(!netease_result_matches_track(
            &track,
            "obsessed (Live From Glastonbury (A BBC Recording))",
            &artists(&["Olivia Rodrigo"]), None));
    }

    #[test]
    fn accepts_same_live_version() {
        let track = make_track(
            "Olivia Rodrigo - obsessed (live from rehearsal)",
            "Olivia Rodrigo",
        );
        // Netease returns the same version.
        assert!(netease_result_matches_track(
            &track,
            "obsessed (live from rehearsal)",
            &artists(&["Olivia Rodrigo"]), None));
    }

    #[test]
    fn accepts_studio_version_when_track_has_no_qualifier() {
        let track = make_track("obsessed", "Olivia Rodrigo");
        assert!(netease_result_matches_track(
            &track,
            "obsessed",
            &artists(&["Olivia Rodrigo"]), None));
    }

    #[test]
    fn accepts_when_netease_has_no_qualifier_but_track_does() {
        // Track has qualifier, Netease returns clean title — that's fine,
        // it's the same song, just a more generic entry.
        let track = make_track("obsessed (live from rehearsal)", "Olivia Rodrigo");
        assert!(netease_result_matches_track(
            &track,
            "obsessed",
            &artists(&["Olivia Rodrigo"]), None));
    }

    #[test]
    fn filters_composer_credit() {
        let line = LyricLine {
            id: "test".into(),
            text: "\u{4f5c}\u{66f2} : Thom Yorke".into(),
            timestamp_ms: Some(0),
            is_instrumental: false,
            words: vec![],
        };
        assert!(is_metadata_line(&line.text));
        let result = filter_metadata_lines(vec![line]);
        assert!(result.is_empty());
    }

    #[test]
    fn filters_lyricist_credit() {
        let line = LyricLine {
            id: "test".into(),
            text: "\u{4f5c}\u{8bcd} : Thom Yorke".into(),
            timestamp_ms: Some(0),
            is_instrumental: false,
            words: vec![],
        };
        assert!(is_metadata_line(&line.text));
        let result = filter_metadata_lines(vec![line]);
        assert!(result.is_empty());
    }

    #[test]
    fn filters_producer_credit() {
        let line = LyricLine {
            id: "test".into(),
            text: "\u{5236}\u{4f5c}\u{4eba} : Nigel Godrich".into(),
            timestamp_ms: Some(0),
            is_instrumental: false,
            words: vec![],
        };
        assert!(is_metadata_line(&line.text));
        let result = filter_metadata_lines(vec![line]);
        assert!(result.is_empty());
    }

    #[test]
    fn preserves_actual_lyrics() {
        let line = LyricLine {
            id: "test".into(),
            text: "When you were here before".into(),
            timestamp_ms: Some(18400),
            is_instrumental: false,
            words: vec![],
        };
        assert!(!is_metadata_line(&line.text));
        let result = filter_metadata_lines(vec![line.clone()]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "When you were here before");
    }

    #[test]
    fn filters_op_sp_prefixes() {
        let op = LyricLine {
            id: "op".into(),
            text: "OP: Some Publisher".into(),
            timestamp_ms: None,
            is_instrumental: false,
            words: vec![],
        };
        let sp = LyricLine {
            id: "sp".into(),
            text: "SP: Some Sub-Publisher".into(),
            timestamp_ms: None,
            is_instrumental: false,
            words: vec![],
        };
        assert!(is_metadata_line(&op.text));
        assert!(is_metadata_line(&sp.text));
        let result = filter_metadata_lines(vec![op, sp]);
        assert!(result.is_empty());
    }

    #[test]
    fn mixed_credits_and_lyrics() {
        let credit = LyricLine {
            id: "c1".into(),
            text: "\u{4f5c}\u{8bcd} : Someone".into(),
            timestamp_ms: Some(0),
            is_instrumental: false,
            words: vec![],
        };
        let lyric = LyricLine {
            id: "l1".into(),
            text: "First line of the song".into(),
            timestamp_ms: Some(5000),
            is_instrumental: false,
            words: vec![],
        };
        let result = filter_metadata_lines(vec![credit, lyric]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "First line of the song");
    }

    /// Live case (Back to You): English body + trailing NetEase production credit.
    #[test]
    fn filters_artist_production_coordinator_credit() {
        let credit = LyricLine {
            id: "c1".into(),
            text: "\u{827a}\u{4eba}\u{5236}\u{4f5c}\u{7edf}\u{7b79} : Ricky Reed".into(),
            timestamp_ms: Some(270_842),
            is_instrumental: false,
            words: vec![],
        };
        let lyric = LyricLine {
            id: "l1".into(),
            text: "I know that you're somewhere".into(),
            timestamp_ms: Some(5_000),
            is_instrumental: false,
            words: vec![],
        };
        assert!(is_metadata_line(&credit.text));
        let result = filter_metadata_lines(vec![lyric.clone(), credit]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].text, "I know that you're somewhere");
    }
}
