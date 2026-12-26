// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/scoring.rs
use super::super::guards::is_another_artists;
use super::super::{parse_lrc_lines, parse_plain_lines, LyricLine, LyricsTrackRequest};
use crate::text::{has_name, has_other_letters, main_script, words};
use super::normalizer::cleaned_featured_artists;
use super::normalizer::{artist_candidates, titles_by};
use super::types::{LrcLibLyricsResponse, LrcLibSelectionDiagnostic};

pub(super) fn text_similarity_score(expected: &str, actual: &str) -> i32 {
    let expected_tokens = words(expected);
    let actual_tokens = words(actual);

    if expected_tokens.is_empty() || actual_tokens.is_empty() {
        return 0;
    }

    if expected_tokens == actual_tokens {
        return 300;
    }

    let contains_score = if has_name(expected, actual) || has_name(actual, expected) { SAME_TITLE } else { 0 };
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

    if words(expected_album) == words(actual_album) {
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
    .join(" / ");
    if featured_artists.iter().any(|artist| has_name(&response_text, artist)) {
        90
    } else {
        0
    }
}

/// How well a response's title is the track's, by the best of the names the track may go by.
fn title_score(track: &LyricsTrackRequest, response: &LrcLibLyricsResponse) -> i32 {
    titles_by(track, &response.artist_name)
        .iter()
        .map(|candidate| text_similarity_score(candidate, &response.track_name))
        .max()
        .unwrap_or(0)
}

/// Duration is **never** used to rank LRCLIB candidates, nor to reject one of the track's artist.
/// Owner 2026-07-18: YouTube durations are unreliable (intros, edits, clips
/// that "look like a movie"). It only ever proves: see [`is_another_artists`].
pub(super) fn score_lrclib_response(
    track: &LyricsTrackRequest,
    response: &LrcLibLyricsResponse,
) -> i32 {
    if response.instrumental {
        return i32::MIN;
    }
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
    let title_score = title_score(track, response);
    let artist_score = artist_candidates(track)
        .iter()
        .map(|candidate| text_similarity_score(candidate, &response.artist_name))
        .max()
        .unwrap_or(0);

    lyric_score
        + title_score
        + artist_score
        + timeline_continuity_score(track, response, &synced_lines)
        + album_score(track, response)
        + featured_artist_score(track, response)
        + title_floor_penalty(track, title_score)
}

/// More than what being synced is worth, and less than what the artist is.
const OTHER_SCRIPT_PENALTY: i32 = -260;

/// The script most of the song's lyrics are in, among the candidates that say its title. A song named in English may be sung
/// in Japanese ("Lemon") or have a Chinese translation in the catalog ("Back to You", owner 2026-07-19): its title does not
/// tell which, and what most people sent does. One the player names in another alphabet is not sung in the Latin one while there is
/// another: that is how it reads ("怪獣の花唄", which most people sent in romaji). `None` when no script has more than half of them.
fn script_of_the_song(track: &LyricsTrackRequest, responses: &[LrcLibLyricsResponse]) -> Option<u32> {
    let named: Vec<_> = responses.iter().filter(|response| title_score(track, response) >= SAME_TITLE).collect();
    let mut scripts: Vec<u32> = named.iter().copied().filter_map(body_script).collect();
    let latin = main_script("a");
    // Read without the artist each says it has, on whichever side of the title and in whatever letters it is there ("BTS (방탄소년단)
    // 'Dynamite'", "怪獣の花唄 - Vaundy").
    let in_other_letters = |response: &&&LrcLibLyricsResponse| titles_by(track, &response.artist_name).first().is_some_and(|song| has_other_letters(song));
    let named_in_other_letters = named.iter().filter(in_other_letters).count() * 2 > named.len();
    if named_in_other_letters && scripts.iter().any(|script| Some(*script) != latin) {
        scripts.retain(|script| Some(*script) != latin);
    }
    let most = scripts.iter().copied().max_by_key(|script| scripts.iter().filter(|other| *other == script).count())?;
    (scripts.iter().filter(|script| **script == most).count() * 2 > scripts.len()).then_some(most)
}

/// A [`text_similarity_score`] of the same title, or of one within the other.
const SAME_TITLE: i32 = 180;

fn body_script(response: &LrcLibLyricsResponse) -> Option<u32> {
    main_script(response.synced_lyrics.as_deref().or(response.plain_lyrics.as_deref())?)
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
    let has_usable_title = titles_by(track, "")
        .iter()
        .flat_map(|candidate| words(candidate))
        .any(|token| token.chars().any(char::is_alphabetic));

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
    // Another artist's song of the same name is no candidate, however well it scores.
    let responses: Vec<_> = responses
        .into_iter()
        .filter(|response| !is_another_artists(track, &response.track_name, &response.artist_name, response.duration_ms()))
        .collect();
    let script = script_of_the_song(track, &responses);
    let mut scored = responses
        .into_iter()
        .map(|response| {
            let other_script = script.is_some() && body_script(&response).is_some_and(|own| Some(own) != script);
            let score = score_lrclib_response(track, &response).saturating_add(if other_script { OTHER_SCRIPT_PENALTY } else { 0 });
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
