// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/normalizer.rs
use super::super::LyricsTrackRequest;
use crate::track_normalization::{
    clean_youtube_title, join_compound_surname, normalize_for_match, split_artist_title_parts,
    split_youtube_artist_prefix, strip_all_parenthetical, strip_feature_suffix,
    strip_terminal_punctuation, strip_vevo_suffix,
};

/// Build the ordered list of artist-candidate strings to try when looking
/// up a track on LRCLIB. The order matters: the first candidate is the
/// most likely match, the rest are fallbacks (cleaned track-title
/// inference, joined featured-artist strings, etc.).
pub(super) fn artist_candidates(track: &LyricsTrackRequest) -> Vec<String> {
    let mut candidates = Vec::new();
    let inferred_artist = split_artist_title_parts(&clean_youtube_title(&track.title))
        .map(|(artist, _)| strip_vevo_suffix(artist));
    let featured_artists = cleaned_featured_artists(track);

    if artist_metadata_looks_contaminated(&track.artist, &track.title) {
        if let Some(artist) = inferred_artist.as_deref() {
            push_unique_candidate(&mut candidates, artist);
        }
    }

    let vevo_stripped = strip_vevo_suffix(&track.artist);
    push_unique_candidate(&mut candidates, &vevo_stripped);

    if let Some(joined) = join_compound_surname(&vevo_stripped) {
        push_unique_candidate(&mut candidates, &joined);
    }

    push_unique_candidate(&mut candidates, &track.artist);
    push_featured_artist_candidates(&mut candidates, track, &featured_artists);

    if !artist_metadata_looks_contaminated(&track.artist, &track.title) {
        if let Some(artist) = inferred_artist.as_deref() {
            push_unique_candidate(&mut candidates, artist);
        }
    }

    candidates
}

pub(super) fn cleaned_featured_artists(track: &LyricsTrackRequest) -> Vec<String> {
    track
        .featured_artists
        .iter()
        .map(|artist| strip_vevo_suffix(artist))
        .filter(|artist| !artist.trim().is_empty())
        .collect()
}

/// The song's artists as the catalogs that keep them together write them ("A & B, C"), guests included; `None` when that is
/// `artist` already.
pub(super) fn artists_together(track: &LyricsTrackRequest, artist: &str) -> Option<String> {
    let named = normalize_for_match(artist);
    let mut together = crate::guests::plain_joiner(artist).unwrap_or_else(|| artist.to_string());
    for guest in cleaned_featured_artists(track) {
        if !named.contains(&normalize_for_match(&guest)) {
            together = format!("{together}, {guest}");
        }
    }
    (together != artist).then_some(together)
}

fn push_featured_artist_candidates(
    candidates: &mut Vec<String>,
    track: &LyricsTrackRequest,
    featured_artists: &[String],
) {
    if featured_artists.is_empty() {
        return;
    }

    let primary = strip_vevo_suffix(&track.artist);
    let featured = featured_artists.join(" ");
    push_unique_candidate(candidates, &format!("{primary} {featured}"));
    push_unique_candidate(
        candidates,
        &format!("{primary}, {}", featured_artists.join(", ")),
    );
}

fn artist_metadata_looks_contaminated(artist: &str, title: &str) -> bool {
    let cleaned = clean_youtube_title(artist);
    if cleaned != artist.trim() || split_artist_title_parts(&cleaned).is_some() {
        return true;
    }
    // If the title has an "Artist - Song" structure and the inferred
    // artist doesn't match the metadata, the metadata is likely a
    // YouTube channel name (e.g., "Jimmy Kimmel Live" for an Olivia
    // Rodrigo performance).
    if let Some((inferred_artist, _)) = split_artist_title_parts(&clean_youtube_title(title)) {
        if normalize_for_match(inferred_artist) != normalize_for_match(artist) {
            return true;
        }
    }
    false
}

pub(super) fn search_query_candidates(track: &LyricsTrackRequest) -> Vec<String> {
    let mut candidates = Vec::new();
    let artists = artist_candidates(track);
    let titles = title_candidates(&track.title);

    if let Some(primary_title) = titles.first() {
        for artist in &artists {
            push_unique_candidate(&mut candidates, &format!("{artist} {primary_title}"));
            if candidates.len() >= 4 {
                return candidates;
            }
        }
    }

    for artist in artists {
        for title in &titles {
            push_unique_candidate(&mut candidates, &format!("{artist} {title}"));
            if candidates.len() >= 4 {
                return candidates;
            }
        }
    }

    push_unique_candidate(&mut candidates, &clean_youtube_title(&track.title));
    if candidates.len() >= 4 {
        return candidates;
    }

    push_unique_candidate(&mut candidates, &track.title);

    candidates
}

pub(super) fn title_candidates(title: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let cleaned = clean_youtube_title(title);
    let stripped_all = strip_all_parenthetical(&cleaned);
    let split_title = split_youtube_artist_prefix(&cleaned);
    let split_title_again = split_title.as_deref().and_then(split_youtube_artist_prefix);
    let without_features = strip_feature_suffix(&cleaned);
    let split_without_features = split_youtube_artist_prefix(&without_features);
    let split_without_features_again = split_without_features
        .as_deref()
        .and_then(split_youtube_artist_prefix);
    let without_terminal_punctuation = strip_terminal_punctuation(&without_features);
    let split_without_terminal_punctuation = split_without_features
        .as_deref()
        .map(strip_terminal_punctuation);
    let split_without_terminal_punctuation_again = split_without_features_again
        .as_deref()
        .map(strip_terminal_punctuation);
    let split_title_without_terminal_punctuation =
        split_title.as_deref().map(strip_terminal_punctuation);
    let split_title_without_terminal_punctuation_again =
        split_title_again.as_deref().map(strip_terminal_punctuation);
    let split_stripped_all = split_youtube_artist_prefix(&stripped_all);

    for candidate in [
        split_without_terminal_punctuation_again
            .as_deref()
            .unwrap_or_default(),
        split_without_features_again.as_deref().unwrap_or_default(),
        split_title_without_terminal_punctuation_again
            .as_deref()
            .unwrap_or_default(),
        split_title_again.as_deref().unwrap_or_default(),
        split_without_terminal_punctuation
            .as_deref()
            .unwrap_or_default(),
        split_without_features.as_deref().unwrap_or_default(),
        split_title_without_terminal_punctuation
            .as_deref()
            .unwrap_or_default(),
        split_title.as_deref().unwrap_or_default(),
        split_stripped_all.as_deref().unwrap_or_default(),
        without_terminal_punctuation.as_str(),
        without_features.as_str(),
        stripped_all.as_str(),
        cleaned.as_str(),
        title,
    ] {
        push_unique_candidate(&mut candidates, candidate);
    }

    candidates
}

/// Add `candidate` to `candidates` if non-empty and not already present.
/// Trims leading/trailing whitespace, common dash separators, and
/// quote characters; **does not** trim terminal sentence punctuation
/// (`.`, `!`, `?`) because titles like "SHE DID IT AGAIN!" or
/// "Where are we?" are valid YouTube title candidates that must
/// round-trip through the LRCLIB lookup. Use
/// `track_normalization::normalize_candidate_part` for artwork query
/// candidates where terminal punctuation should be stripped.
fn push_unique_candidate(candidates: &mut Vec<String>, candidate: &str) {
    let candidate = candidate
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim();

    if !candidate.is_empty() && !candidates.iter().any(|existing| existing == candidate) {
        candidates.push(candidate.to_string());
    }
}

#[cfg(test)]
pub(super) fn public_title_candidates_for_test(title: &str) -> Vec<String> {
    title_candidates(title)
}

#[cfg(test)]
pub(super) fn public_artist_candidates_for_test(track: &LyricsTrackRequest) -> Vec<String> {
    artist_candidates(track)
}

#[cfg(test)]
pub(super) fn public_search_query_candidates_for_test(track: &LyricsTrackRequest) -> Vec<String> {
    search_query_candidates(track)
}
