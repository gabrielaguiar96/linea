// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/scoring.rs
use super::super::{
    normalized_tokens, parse_lrc_lines, parse_plain_lines, LyricLine, LyricsTrackRequest,
};
use super::normalizer::cleaned_featured_artists;
use super::normalizer::{artist_candidates, title_candidates};
use super::types::{LrcLibLyricsResponse, LrcLibSelectionDiagnostic};

pub(super) fn text_similarity_score(expected: &str, actual: &str) -> i32 {
    let expected_tokens = normalized_tokens(expected);
    let actual_tokens = normalized_tokens(actual);

    if expected_tokens.is_empty() || actual_tokens.is_empty() {
        return 0;
    }

    if expected_tokens == actual_tokens {
        return 300;
    }

    let expected_text = expected_tokens.join(" ");
    let actual_text = actual_tokens.join(" ");
    let contains_score =
        if expected_text.contains(&actual_text) || actual_text.contains(&expected_text) {
            180
        } else {
            0
        };
    let matches = expected_tokens
        .iter()
        .filter(|token| actual_tokens.contains(token))
        .count();
    let total = expected_tokens.len().max(actual_tokens.len());
    let overlap_score = ((matches as f64 / total as f64) * 220.0).round() as i32;

    let score = contains_score.max(overlap_score);

    // If the overlap score is low, try comparing by joining all tokens
    // (no spaces). This catches cases where compound surnames are split
    // differently (e.g., "mc rae" tokens vs "mcrae" token).
    if score < 300 {
        let expected_joined: String = expected_tokens.iter().cloned().collect();
        let actual_joined: String = actual_tokens.iter().cloned().collect();
        if expected_joined == actual_joined {
            return 300;
        }
    }

    score
}

/// Duration is **never** used to reject or rank LRCLIB candidates.
/// Owner 2026-07-18: YouTube durations are unreliable (intros, edits, clips
/// that "look like a movie") — any duration gate false-rejects valid lyrics.
/// Wrong-song cases must be caught via title/artist scoring only.
pub(super) fn duration_score(_track: &LyricsTrackRequest, _response: &LrcLibLyricsResponse) -> i32 {
    0
}

// Sem chamador desde que o gate de duração foi zerado (owner 2026-07-18);
// nem os testes a exercitam. Candidato a remoção.
#[allow(dead_code)]
pub(super) fn last_synced_timestamp_ms(lines: &[LyricLine]) -> Option<u64> {
    lines.iter().filter_map(|line| line.timestamp_ms).max()
}

/// Always false — kept so call sites/tests compile; no duration-based reject.
// Zerada pela mesma decisão de 2026-07-18; mantida porque `lrclib/tests.rs`
// caracteriza que ela NÃO rejeita mais nada.
#[allow(dead_code)]
pub(super) fn duration_hard_reject(
    _track: &LyricsTrackRequest,
    _response: &LrcLibLyricsResponse,
) -> bool {
    false
}

pub(super) fn max_synced_gap_ms(lines: &[LyricLine]) -> Option<u64> {
    let timestamps = lines
        .iter()
        .filter_map(|line| line.timestamp_ms)
        .collect::<Vec<_>>();

    timestamps
        .windows(2)
        .filter_map(|window| window[1].checked_sub(window[0]))
        .max()
}

pub(super) fn timeline_continuity_score(
    track: &LyricsTrackRequest,
    _response: &LrcLibLyricsResponse,
    synced_lines: &[LyricLine],
) -> i32 {
    if track.duration_ms.is_none() || synced_lines.is_empty() {
        return 0;
    }

    match max_synced_gap_ms(synced_lines) {
        Some(gap) if gap >= 45_000 => -760,
        Some(gap) if gap >= 30_000 => -420,
        Some(gap) if gap >= 20_000 => -180,
        _ => 0,
    }
}

pub(super) fn album_score(track: &LyricsTrackRequest, response: &LrcLibLyricsResponse) -> i32 {
    let Some(expected_album) = track
        .album
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    else {
        return 0;
    };
    let Some(actual_album) = response
        .album_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    else {
        return 0;
    };

    if normalized_tokens(expected_album) == normalized_tokens(actual_album) {
        80
    } else {
        text_similarity_score(expected_album, actual_album) / 4 - 20
    }
}

pub(super) fn featured_artist_score(
    track: &LyricsTrackRequest,
    response: &LrcLibLyricsResponse,
) -> i32 {
    let featured_artists = cleaned_featured_artists(track);
    if featured_artists.is_empty() {
        return 0;
    }

    let response_text = [
        response.artist_name.as_str(),
        response.album_name.as_deref().unwrap_or_default(),
        response.track_name.as_str(),
    ]
    .join(" ");
    let normalized_response = normalized_tokens(&response_text);

    if featured_artists
        .iter()
        .map(|artist| normalized_tokens(artist))
        .any(|artist_tokens| {
            !artist_tokens.is_empty()
                && artist_tokens
                    .iter()
                    .all(|token| normalized_response.contains(token))
        })
    {
        90
    } else {
        0
    }
}

pub(super) fn score_lrclib_response(
    track: &LyricsTrackRequest,
    response: &LrcLibLyricsResponse,
) -> i32 {
    if response.instrumental {
        return i32::MIN;
    }
    // No duration_hard_reject — YouTube duration is not trustworthy.

    let synced_lines = response
        .synced_lyrics
        .as_deref()
        .map(parse_lrc_lines)
        .unwrap_or_default();
    let synced_score = if synced_lines.is_empty() {
        None
    } else {
        Some(500)
    };
    let plain_score = response
        .plain_lyrics
        .as_deref()
        .filter(|lyrics| !parse_plain_lines(lyrics).is_empty())
        .map(|_| 300);
    let Some(lyric_score) = synced_score.or(plain_score) else {
        return i32::MIN;
    };
    let title_score = title_candidates(&track.title)
        .iter()
        .map(|candidate| text_similarity_score(candidate, &response.track_name))
        .max()
        .unwrap_or(0);
    let artist_score = artist_candidates(track)
        .iter()
        .map(|candidate| text_similarity_score(candidate, &response.artist_name))
        .max()
        .unwrap_or(0);

    lyric_score
        + title_score
        + artist_score
        + duration_score(track, response)
        + timeline_continuity_score(track, response, &synced_lines)
        + album_score(track, response)
        + featured_artist_score(track, response)
        + title_floor_penalty(track, title_score)
        + script_mismatch_penalty(track, response)
}

/// Penalize candidates whose lyric body is mostly CJK while the track title
/// is Latin (or the reverse). Catches wrong-language LRCLIB/NetEase hits
/// like Chinese lyrics for an English "Back to You" (owner 2026-07-19).
fn script_mismatch_penalty(track: &LyricsTrackRequest, response: &LrcLibLyricsResponse) -> i32 {
    let title_latin = latin_letter_ratio(&track.title);
    let title_cjk = cjk_ratio(&track.title);
    let body = response
        .synced_lyrics
        .as_deref()
        .or(response.plain_lyrics.as_deref())
        .unwrap_or("");
    let body_cjk = cjk_ratio(body);
    let body_latin = latin_letter_ratio(body);

    // English (etc.) title + Chinese body → heavy reject.
    if title_latin > 0.55 && title_cjk < 0.15 && body_cjk > 0.35 {
        return -800;
    }
    // CJK title + Latin-only body (less common, still wrong).
    if title_cjk > 0.4 && body_latin > 0.55 && body_cjk < 0.1 {
        return -400;
    }
    0
}

fn cjk_ratio(s: &str) -> f64 {
    let mut letters = 0usize;
    let mut cjk = 0usize;
    for c in s.chars() {
        if c.is_whitespace() || c.is_ascii_punctuation() {
            continue;
        }
        letters += 1;
        if is_cjk(c) {
            cjk += 1;
        }
    }
    if letters == 0 {
        0.0
    } else {
        cjk as f64 / letters as f64
    }
}

fn latin_letter_ratio(s: &str) -> f64 {
    let mut letters = 0usize;
    let mut latin = 0usize;
    for c in s.chars() {
        if c.is_whitespace() || c.is_ascii_punctuation() {
            continue;
        }
        letters += 1;
        if c.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    if letters == 0 {
        0.0
    } else {
        latin as f64 / letters as f64
    }
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x2E80..=0x303F
            | 0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FA1F
    )
}

/// Heavily penalize a candidate whose title shares no tokens with the request
/// title when the request *has* a usable song title.
///
/// Without this floor, a wrong song by the same artist with synced lyrics
/// (e.g. 500 synced + 300 exact-artist) outscores the correct song that lacks
/// synced lyrics — selecting completely unrelated lyrics ("I'm your girl
/// right?" for "Tove Lo - des fleurs x stromae"). `title_score == 0` means
/// zero/near-zero overlap across *all* title candidates (clean title, split
/// artist prefix, feature/punctuation-stripped variants), so legitimate
/// remix/feat./punctuation variants — which always share real title tokens —
/// keep a positive `title_score` and are never penalized.
fn title_floor_penalty(track: &LyricsTrackRequest, title_score: i32) -> i32 {
    // Only judge when the request carries lyric-bearing title tokens. A request
    // with no usable title (channel-only, numeric, empty) cannot disqualify a
    // candidate on title overlap, so defer to the rest of the scoring.
    let has_usable_title = title_candidates(&track.title)
        .iter()
        .flat_map(|candidate| normalized_tokens(candidate))
        .any(|token| token.chars().any(|c| c.is_ascii_alphabetic()));

    if has_usable_title && title_score <= 0 {
        -700
    } else {
        0
    }
}

pub(super) fn best_search_response(
    track: &LyricsTrackRequest,
    responses: Vec<LrcLibLyricsResponse>,
) -> Option<LrcLibLyricsResponse> {
    let mut scored = responses
        .into_iter()
        .map(|response| {
            let score = score_lrclib_response(track, &response);
            (score, response)
        })
        .filter(|(score, _)| *score > i32::MIN)
        .collect::<Vec<_>>();

    scored.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .cmp(left_score)
            .then_with(|| {
                right
                    .synced_lyrics
                    .is_some()
                    .cmp(&left.synced_lyrics.is_some())
            })
            .then_with(|| left.id.cmp(&right.id))
    });

    if !scored.is_empty() {
        let diagnostics = scored
            .iter()
            .map(|(score, response)| LrcLibSelectionDiagnostic {
                response_id: response.id,
                track_name: response.track_name.clone(),
                artist_name: response.artist_name.clone(),
                album_name: response.album_name.clone(),
                duration: response.duration,
                synced: response.synced_lyrics.is_some(),
                plain: response.plain_lyrics.is_some(),
                score: *score,
            })
            .collect::<Vec<_>>();
        crate::diag::log_event("lyrics.lrclib_selection", &diagnostics);
    }

    scored.into_iter().next().map(|(_, response)| response)
}

#[cfg(test)]
pub(super) fn best_search_response_for_test(
    track: &LyricsTrackRequest,
    responses: Vec<LrcLibLyricsResponse>,
) -> Option<LrcLibLyricsResponse> {
    best_search_response(track, responses)
}

#[cfg(test)]
pub(super) fn text_similarity_score_for_test(expected: &str, actual: &str) -> i32 {
    text_similarity_score(expected, actual)
}
