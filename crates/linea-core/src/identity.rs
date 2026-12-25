// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/identity.rs (only the pure identity functions).
pub(crate) fn canonical_song_title(title: &str) -> String {
    let cleaned = crate::track_normalization::clean_youtube_title(title);
    let cleaned = crate::types::strip_parenthetical_feature(&cleaned);
    let title = crate::track_normalization::split_artist_title_parts(&cleaned)
        .map(|(_, title)| title)
        .unwrap_or(&cleaned);
    crate::track_normalization::normalize_for_match(
        &crate::track_normalization::strip_terminal_punctuation(title),
    )
}

fn effective_identity_parts(title: &str, artist: &str) -> (String, String) {
    let artist =
        crate::types::normalize_youtube_artist(artist).unwrap_or_else(|| artist.to_owned());
    (
        canonical_song_title(title),
        crate::track_normalization::normalize_for_match(&artist),
    )
}

pub(crate) fn document_identity(title: &str, artist: &str) -> String {
    let (title, artist) = effective_identity_parts(title, artist);
    // The title length makes the pair unambiguous even if metadata contains
    // punctuation used by a delimiter. Clients only compare this opaque token.
    format!("{}:{title}{artist}", title.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_correction_song_identity_ignores_video_noise_and_channel_spelling() {
        assert_eq!(
            document_identity("Artist - First Song (Official Video)", "ArtistVEVO"),
            document_identity("First Song (Lyric Video)", "Artist")
        );
    }

    #[test]
    fn metadata_correction_title_guard_preserves_canonical_artist_refinement() {
        assert_eq!(canonical_song_title("Real Artist - First Song (Live Performance)"), canonical_song_title("First Song"));
    }

    #[test]
    fn metadata_correction_shared_artist_and_song_words_do_not_identify_a_song() {
        assert_ne!(canonical_song_title("Example Artist - First Song"), canonical_song_title("Example Artist - Second Song"));
    }
}

