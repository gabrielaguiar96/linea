// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/track_normalization.rs
//! Canonical track and artist normalization for YouTube-derived track
//! metadata. Used by both the LRCLIB lyrics lookup pipeline
//! (`crate::lyrics::lrclib`) and the MusicBrainz/Cover Art Archive artwork
//! lookup pipeline (`crate::artwork`).
//!
//! The two pipelines were originally implemented with separate copies of
//! these helpers; the artwork copy had drifted into a subset (fewer noise
//! labels, no event-suffix handling, no Mc-splitting in artist names).
//! This module is the single source of truth so that the same track
//! metadata normalizes identically regardless of which pipeline looks
//! it up — preventing the artwork and lyrics caches from missing
//! the same track under different keys.

pub(crate) fn clean_youtube_title(title: &str) -> String {
    let without_noise =
        remove_video_noise_segments(&remove_video_noise_segments(title, '(', ')'), '[', ']');
    let without_youtube_suffix = strip_youtube_suffix(&without_noise);
    let without_event_suffix = strip_video_event_suffix(&without_youtube_suffix);
    let without_live_session = strip_live_session_suffix(&without_event_suffix);
    let without_bare_labels = strip_bare_event_labels(&without_live_session);

    without_bare_labels
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim()
        .to_string()
}

/// Strip live-session / live-TV suffixes that pollute the canonical song title
/// for lyrics & artwork lookup (e.g. BBC "<song> in the Live Lounge",
/// "<song> Live on <show>", "<song> Live at <venue>"). A live rendition shares
/// the studio lyrics, and timing comes from ASR/captions, so reducing to the
/// canonical song title maximizes lyric coverage. Conservative: only explicit
/// session phrasings, and never reduces the title to empty.
fn strip_live_session_suffix(title: &str) -> String {
    // to_ascii_lowercase is byte-length preserving, so byte offsets map 1:1 onto `title`.
    let lower = title.to_ascii_lowercase();
    for marker in [
        " in the live lounge",
        " live on ",
        " live at ",
        " live from ",
    ] {
        if let Some(pos) = lower.rfind(marker) {
            let cut = title[..pos].trim();
            if !cut.is_empty() {
                return cut.to_string();
            }
        }
    }
    title.to_string()
}

/// Remove known event/noise labels that appear at the end of a title
/// without being wrapped in parentheses or brackets (e.g., "WORLD PREMIERE",
/// "Official Audio", "Live Performance"). Uses the same label set as
/// `is_video_noise_label`.
fn strip_bare_event_labels(title: &str) -> String {
    let trimmed = title.trim();
    let lower = trimmed.to_ascii_lowercase();

    for label in [
        "world premiere",
        "premiere",
        "official audio",
        "official lyric video",
        "official music video",
        "official video",
        "lyrics video",
        "lyric video",
        "lyric visualiser",
        "lyric visualizer",
        "music video",
        "visualiser",
        "visualizer",
        "audio",
        "lyrics",
        "youtube",
    ] {
        if let Some(rest) = lower.strip_suffix(label) {
            if rest.ends_with(|c: char| !c.is_alphanumeric()) || rest.is_empty() {
                return trimmed[..trimmed.len() - label.len()].trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

pub(crate) fn strip_all_parenthetical(title: &str) -> String {
    let mut output = String::new();
    let mut rest = title;

    while let Some(open_index) = rest.find('(') {
        let content_start = open_index + 1;
        if let Some(close_relative) = rest[content_start..].find(')') {
            output.push_str(&rest[..open_index]);
            rest = &rest[content_start + close_relative + 1..];
        } else {
            break;
        }
    }

    output.push_str(rest);
    output
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim()
        .to_string()
}

pub(crate) fn remove_video_noise_segments(title: &str, opener: char, closer: char) -> String {
    let mut output = String::new();
    let mut rest = title;

    while let Some(open_index) = rest.find(opener) {
        let content_start = open_index + opener.len_utf8();
        let Some(close_relative) = rest[content_start..].find(closer) else {
            break;
        };
        let close_index = content_start + close_relative;
        let label = &rest[content_start..close_index];

        if is_video_noise_label(label) {
            output.push_str(&rest[..open_index]);
            rest = &rest[close_index + closer.len_utf8()..];
        } else {
            output.push_str(&rest[..content_start]);
            rest = &rest[content_start..];
        }
    }

    output.push_str(rest);
    output
}

pub(crate) fn strip_youtube_suffix(title: &str) -> String {
    let trimmed = title.trim();
    let lower = trimmed.to_ascii_lowercase();

    lower
        .strip_suffix(" - youtube")
        .map(|suffix_stripped| trimmed[..suffix_stripped.len()].to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

pub(crate) fn normalize_noise_label(label: &str) -> String {
    let normalized = label
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(|token| {
            let token = token.trim().to_ascii_lowercase();
            (!token.is_empty()).then_some(token)
        })
        .collect::<Vec<_>>()
        .join(" ");

    normalized
        .strip_prefix("official ")
        .unwrap_or(&normalized)
        .to_string()
}

pub(crate) fn is_video_noise_label(label: &str) -> bool {
    let normalized = normalize_noise_label(label);

    matches!(
        normalized.as_str(),
        "audio"
            | "clip oficial"
            | "clipe oficial"
            | "legendado"
            | "legendada"
            | "lyrics"
            | "lyrics video"
            | "lyric video"
            | "lyric visualiser"
            | "lyric visualizer"
            | "music video"
            | "video oficial"
            | "video"
            | "videoclipe oficial"
            | "visualiser"
            | "visualizer"
            | "youtube"
    ) || normalized.contains("amazon music")
        || normalized.contains("songline")
        || normalized.contains("live from")
        || normalized.contains("live performance")
        || normalized.contains("performance")
        || normalized.contains("remaster")
        || normalized.contains("legendado")
        || normalized.contains("legendada")
        || normalized.contains("tradu")
        || normalized.contains("premiere")
        || normalized.contains("visualizer")
        || normalized.contains("visualiser")
        || normalized.contains("visualizador")
        || is_video_credit_noise_label(&normalized)
}

pub(crate) fn is_video_credit_noise_label(normalized: &str) -> bool {
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();

    tokens.len() >= 3
        && tokens.len() <= 6
        && (tokens.contains(&"by")
            || normalized.starts_with("prod by ")
            || normalized.starts_with("produced by ")
            || normalized.starts_with("directed by "))
}

pub(crate) fn is_video_event_suffix(label: &str) -> bool {
    let normalized = normalize_noise_label(label);
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();

    matches!(
        tokens.as_slice(),
        ["fifa", "world", "cup", year] | ["world", "cup", year] if year.len() == 4 && year.chars().all(|character| character.is_ascii_digit())
    )
}

pub(crate) fn strip_video_event_suffix(title: &str) -> String {
    for separator in [" - ", " – ", " — "] {
        let Some((prefix, suffix)) = title.rsplit_once(separator) else {
            continue;
        };

        if is_video_event_suffix(suffix.trim_matches(['-', '–', '—']).trim()) {
            return prefix.trim().to_string();
        }
    }

    title.to_string()
}

pub(crate) fn split_youtube_artist_prefix(title: &str) -> Option<String> {
    let (_, track_title) = split_artist_title_parts(title)?;
    Some(track_title.trim().to_string())
}

pub(crate) fn split_artist_title_parts(title: &str) -> Option<(&str, &str)> {
    for separator in [" - ", " – ", " — ", ": "] {
        if let Some(parts) = title.split_once(separator) {
            return Some(parts);
        }
    }

    if let Some((artist, track_title)) = title.split_once('-') {
        if !artist.trim().is_empty()
            && artist.trim().len() >= 2
            && !track_title.trim().is_empty()
            && !track_title.contains('-')
        {
            return Some((artist, track_title));
        }
    }

    None
}

pub(crate) fn strip_feature_suffix(title: &str) -> String {
    let feature_markers = [" ft. ", " feat. ", " featuring ", " Ft. ", " Feat. "];
    let mut shortest = title.trim();

    for marker in feature_markers {
        if let Some((prefix, _)) = shortest.split_once(marker) {
            shortest = prefix.trim();
        }
    }

    shortest.to_string()
}

pub(crate) fn strip_terminal_punctuation(title: &str) -> String {
    title
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_string()
}

/// The suffix YouTube gives an artist's auto-generated channel, lowercased, with each dash it is
/// written with: " - Topic".
const TOPIC_SUFFIXES: [&str; 3] = [" - topic", " – topic", " — topic"];

/// Whether `artist` is a channel name and not the artist as written: an auto-generated
/// " - Topic" channel (any dash) or a VEVO channel ("HarryStylesVEVO"). [`strip_vevo_suffix`] gives
/// the artist back from one; anything else is the artist already.
pub(crate) fn is_channel_artist(artist: &str) -> bool {
    strip_channel_suffix(artist).len() != artist.trim().len()
}

/// The artist without its channel suffix ([`is_channel_artist`]'s rule, the one copy of it): a
/// " - Topic" (any dash), then a "MusicVEVO" or "VEVO", case aside. Empty when the name is only the
/// suffix ("VEVO").
pub(crate) fn strip_channel_suffix(artist: &str) -> &str {
    let without_topic = strip_topic_suffix(artist);
    // `to_ascii_lowercase` keeps every byte where it was, so the lowercased suffix's length cuts the
    // original at the same place.
    let lower = without_topic.to_ascii_lowercase();
    match ["musicvevo", "vevo"].into_iter().find(|suffix| lower.ends_with(suffix)) {
        Some(suffix) => without_topic[..without_topic.len() - suffix.len()].trim(),
        None => without_topic,
    }
}

pub(crate) fn strip_vevo_suffix(artist: &str) -> String {
    // A name that is only the suffix stays as it is (without a " - Topic").
    match strip_channel_suffix(artist) {
        "" => split_camel_case_artist(strip_topic_suffix(artist)),
        stripped => split_camel_case_artist(stripped),
    }
}

pub(crate) fn strip_topic_suffix(artist: &str) -> &str {
    let trimmed = artist.trim();
    let lower = trimmed.to_ascii_lowercase();
    match TOPIC_SUFFIXES.iter().find(|suffix| lower.ends_with(*suffix)) {
        Some(suffix) => trimmed[..trimmed.len() - suffix.len()].trim(),
        None => trimmed,
    }
}

pub(crate) fn split_camel_case_artist(artist: &str) -> String {
    let mut output = String::new();
    let mut previous_was_lowercase = false;

    for character in artist.chars() {
        if previous_was_lowercase && character.is_uppercase() {
            output.push(' ');
        }
        output.push(character);
        previous_was_lowercase = character.is_lowercase();
    }

    let result = output;
    let mut final_output = String::new();
    let mut rest = result.as_str();

    while let Some(mc_pos) = rest.find("Mc ") {
        final_output.push_str(&rest[..mc_pos + 2]);
        rest = &rest[mc_pos + 3..];
    }
    final_output.push_str(rest);

    final_output
}

/// Trim candidate parts of track titles and artists: leading/trailing
/// whitespace, common dash separators (`-`, `–`, `—`), quote characters
/// (`"`, `'`), and terminal sentence punctuation (`.`, `!`, `?`).
///
/// Distinct from `strip_terminal_punctuation` (which trims only terminal
/// punctuation, not dashes or quotes) by including the dash and quote
/// trims. Use this for artwork query candidates where the user-typed
/// title may have any of these artifacts; use `strip_terminal_punctuation`
/// for YouTube-derived titles that have already been cleaned of noise
/// segments.
// Used by the artwork lookup in the old app; kept with its tests while artwork is not ported.
#[allow(dead_code)]
pub(crate) fn normalize_candidate_part(value: &str) -> String {
    value
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_string()
}

/// Lowercase a string and collapse any internal whitespace to single
/// spaces. This is the single cache-part normalizer for BOTH the lyrics cache
/// key (`lyrics::cache::cache_key_for_track`, via `normalize_cache_part`) and
/// the artwork cache key (`artwork::cache::cache_key_for_track`), so the two
/// caches normalize track metadata identically — do not reintroduce a second
/// copy of the trim/lowercase/whitespace logic. Also used for album/artist
/// match equality in `musicbrainz`. Distinct from `normalize_candidate_part`
/// (which does not lowercase) and from `normalized_tokens_overlap` in
/// `lyrics/mod.rs` (which splits into tokens rather than returning a
/// single normalized string).
pub(crate) fn normalize_for_match(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn join_compound_surname(name: &str) -> Option<String> {
    let prefixes = [
        "Mc", "Mac", "O'", "D'", "De", "Da", "Del", "Della", "Van", "Von", "St.", "San", "Santa",
        "La", "Las", "Los", "Le",
    ];

    let trimmed = name.trim();
    if trimmed.len() < 3 {
        return None;
    }

    let mut result = trimmed.to_string();
    let mut changed = false;

    for prefix in &prefixes {
        let search = format!("{prefix} ");
        let mut start = 0;
        while let Some(pos) = result[start..].find(&search) {
            let absolute_pos = start + pos;
            let after_prefix = absolute_pos + search.len();
            if after_prefix < result.len()
                && result[after_prefix..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_uppercase())
            {
                result.drain(absolute_pos + prefix.len()..absolute_pos + prefix.len() + 1);
                changed = true;
                start = absolute_pos + prefix.len();
            } else {
                start = absolute_pos + 1;
            }
        }

        if *prefix == "O'" || *prefix == "D'" {
            let space_variant = format!("{} ", prefix.trim_end_matches('\''));
            let mut start = 0;
            while let Some(pos) = result[start..].find(&space_variant) {
                let absolute_pos = start + pos;
                let after_prefix = absolute_pos + space_variant.len();
                if after_prefix < result.len()
                    && result[after_prefix..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_uppercase())
                {
                    result.replace_range(
                        absolute_pos + prefix.len() - 1..absolute_pos + prefix.len(),
                        "'",
                    );
                    changed = true;
                    start = absolute_pos + prefix.len();
                } else {
                    start = absolute_pos + 1;
                }
            }
        }
    }

    if changed {
        Some(result)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_artists_are_the_topic_and_vevo_channels_only() {
        for channel in ["Harry Styles - Topic", "Harry Styles – Topic", "Harry Styles — topic", "HarryStylesVEVO", "  OliviaRodrigoVEVO  "] {
            assert!(is_channel_artist(channel), "{channel}");
        }
        for artist in ["Harry Styles", "Topic", "Rebecca Black", "The Topic Band", "Vevo Lover"] {
            assert!(!is_channel_artist(artist), "{artist}");
        }
        // The strippers agree: a channel gives its artist back.
        assert_eq!(strip_vevo_suffix("Harry Styles — Topic"), "Harry Styles");
        assert_eq!(strip_topic_suffix("Harry Styles – Topic"), "Harry Styles");
    }

    /// One rule for a channel name: what `is_channel_artist` calls a channel is what the strippers
    /// (and `types::normalize_youtube_artist`) take a suffix off, and nothing else.
    #[test]
    fn the_channel_suffix_rule_is_one() {
        use crate::types::normalize_youtube_artist;
        for (name, artist) in [
            ("Harry Styles - Topic", "Harry Styles"),
            ("ROSALÍA — Topic", "ROSALÍA"),
            ("OliviaRodrigoMusicVEVO", "Olivia Rodrigo"),
            ("HarryStylesVEVO", "Harry Styles"),
            ("ROSALÍAVEVO", "ROSALÍA"),
            ("HarryStylesVEVO - Topic", "Harry Styles"),
        ] {
            assert!(is_channel_artist(name), "{name}");
            assert_eq!(strip_vevo_suffix(name), artist, "{name}");
            assert_eq!(normalize_youtube_artist(name).as_deref(), Some(artist), "{name}");
        }
        for name in ["Harry Styles", "Topic", "The Topic Band", "Vevo Lover"] {
            assert!(!is_channel_artist(name), "{name}");
            assert_eq!(strip_channel_suffix(name), name, "{name}");
        }
        // Only the suffix: a channel, with no artist left (`normalize_youtube_artist` says none).
        assert!(is_channel_artist("VEVO"));
        assert_eq!(normalize_youtube_artist("VEVO"), None);
    }

    #[test]
    fn normalize_candidate_part_trims_leading_and_trailing_whitespace() {
        assert_eq!(normalize_candidate_part("  Hello  "), "Hello");
    }

    #[test]
    fn normalize_candidate_part_trims_dash_separators() {
        assert_eq!(normalize_candidate_part("- Artist -"), "Artist");
    }

    #[test]
    fn normalize_candidate_part_trims_quote_characters() {
        assert_eq!(normalize_candidate_part("\"Title\""), "Title");
    }

    #[test]
    fn normalize_candidate_part_trims_terminal_punctuation() {
        assert_eq!(normalize_candidate_part("Track."), "Track");
    }

    #[test]
    fn normalize_candidate_part_empty_string() {
        assert_eq!(normalize_candidate_part(""), "");
    }

    #[test]
    fn normalize_candidate_part_preserves_internal_whitespace_and_does_not_lowercase() {
        assert_eq!(
            normalize_candidate_part("  P!nk - So What  "),
            "P!nk - So What"
        );
    }

    #[test]
    fn normalize_for_match_lowercases() {
        assert_eq!(normalize_for_match("P!NK"), "p!nk");
    }

    #[test]
    fn normalize_for_match_collapses_internal_whitespace() {
        assert_eq!(normalize_for_match("  Artist   Name  "), "artist name");
    }

    #[test]
    fn normalize_for_match_trims_and_lowercases() {
        assert_eq!(normalize_for_match("  The Title  "), "the title");
    }

    #[test]
    fn normalize_for_match_empty_string() {
        assert_eq!(normalize_for_match(""), "");
    }

    #[test]
    fn normalize_for_match_used_as_cache_part_matches_legacy_ascii() {
        // Mirrors the old lyrics `normalizes_cache_parts` assertion, proving the
        // shared normalizer reproduces the legacy ASCII cache-part behavior so
        // existing ASCII cache entries survive the lyrics-cache delegation.
        assert_eq!(
            normalize_for_match("  The   Artist\tName "),
            "the artist name"
        );
    }

    #[test]
    fn normalize_for_match_lowercases_non_ascii() {
        // Documents the intentional full-Unicode lowercasing the lyrics cache now
        // inherits via this shared normalizer (legacy lyrics used ASCII-only
        // lowercasing, which left uppercase non-ASCII letters unchanged).
        assert_eq!(normalize_for_match("ROSALÍA"), "rosalía");
    }

    #[test]
    fn join_compound_surname_merges_mc_space_pattern() {
        assert_eq!(
            join_compound_surname("Tate Mc Rae"),
            Some("Tate McRae".to_string())
        );
    }

    #[test]
    fn join_compound_surname_returns_none_for_normal_names() {
        assert_eq!(join_compound_surname("Tate McRae"), None);
    }

    #[test]
    fn join_compound_surname_handles_mac_prefix() {
        assert_eq!(
            join_compound_surname("Mac Donald"),
            Some("MacDonald".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_o_apostrophe() {
        assert_eq!(
            join_compound_surname("O Brian"),
            Some("O'Brian".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_van_prefix() {
        assert_eq!(
            join_compound_surname("Van Halen"),
            Some("VanHalen".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_de_prefix() {
        assert_eq!(
            join_compound_surname("De La Cruz"),
            Some("DeLaCruz".to_string())
        );
    }

    #[test]
    fn join_compound_surname_skips_non_compound() {
        assert_eq!(join_compound_surname("Regular Name"), None);
    }

    #[test]
    fn join_compound_surname_handles_empty_or_short() {
        assert_eq!(join_compound_surname(""), None);
        assert_eq!(join_compound_surname("A"), None);
        assert_eq!(join_compound_surname("Mc"), None);
    }

    #[test]
    fn clean_youtube_title_strips_bare_world_premiere() {
        assert_eq!(
            clean_youtube_title("Olivia Rodrigo - stupid song WORLD PREMIERE"),
            "Olivia Rodrigo - stupid song"
        );
    }

    #[test]
    fn clean_youtube_title_strips_bare_premiere() {
        assert_eq!(clean_youtube_title("Song Name PREMIERE"), "Song Name");
    }

    #[test]
    fn clean_youtube_title_keeps_all_caps_song_titles() {
        assert_eq!(clean_youtube_title("SHE DID IT AGAIN"), "SHE DID IT AGAIN");
    }

    #[test]
    fn clean_youtube_title_strips_in_the_live_lounge() {
        assert_eq!(
            clean_youtube_title("Olivia Rodrigo - the cure in the Live Lounge"),
            "Olivia Rodrigo - the cure"
        );
    }

    #[test]
    fn clean_youtube_title_strips_live_on_show() {
        assert_eq!(
            clean_youtube_title("RAYE - Genesis LIVE on The Late Show"),
            "RAYE - Genesis"
        );
    }

    #[test]
    fn clean_youtube_title_strips_portuguese_visualizador_oficial() {
        assert_eq!(
            clean_youtube_title("Artista - Música (visualizador oficial)"),
            "Artista - Música"
        );
    }

    #[test]
    fn clean_youtube_title_strips_visualizer_audio() {
        assert_eq!(
            clean_youtube_title("Artist - Song (Visualizer Audio)"),
            "Artist - Song"
        );
    }

    #[test]
    fn clean_youtube_title_does_not_overstrip_live_in_song_name() {
        // "Live to Tell" must survive — only explicit session phrasings
        // (" live on/at/from ", " in the live lounge") are stripped.
        assert_eq!(
            clean_youtube_title("Madonna - Live to Tell"),
            "Madonna - Live to Tell"
        );
    }
}
