// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/identity.rs (only the pure identity functions).
/// The song a title names, for who asks whether two are the same: without its artist, and with everything else it says, or two
/// songs of an artist with the same words after a dash ("- Remastered 2011") would be one.
pub(crate) fn canonical_song_title(title: &str, artist: &str) -> String {
    use crate::track_normalization::{clean_youtube_title, normalize_for_match, read_title, strip_terminal_punctuation, Reading};
    let cleaned = crate::types::strip_parenthetical_feature(&clean_youtube_title(title));
    let song = match read_title(&cleaned, artist) {
        Reading::Song { song, .. } => song,
        Reading::Either { song, .. } if artist.trim().is_empty() => song,
        Reading::Either { .. } => &cleaned,
    };
    normalize_for_match(&strip_terminal_punctuation(song))
}

fn effective_identity_parts(title: &str, artist: &str) -> (String, String) {
    let artist =
        crate::types::normalize_youtube_artist(artist).unwrap_or_else(|| artist.to_owned());
    (
        canonical_song_title(title, &artist),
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
        assert_eq!(canonical_song_title("Real Artist - First Song (Live Performance)", ""), canonical_song_title("First Song", ""));
    }

    #[test]
    fn metadata_correction_shared_artist_and_song_words_do_not_identify_a_song() {
        assert_ne!(canonical_song_title("Example Artist - First Song", ""), canonical_song_title("Example Artist - Second Song", ""));
    }

    #[test]
    fn two_songs_with_the_same_words_after_a_dash_are_two() {
        for after in [" - Remastered 2011", " - Live at Wembley", " - From the Motion Picture", " - Sped Up"] {
            let (one, other) = (format!("First Song{after}"), format!("Second Song{after}"));
            assert_ne!(document_identity(&one, "Artist"), document_identity(&other, "Artist"), "{after}");
        }
        assert_ne!(document_identity("Re: Stacks", "Artist"), document_identity("Stacks", "Artist"));
    }

    #[test]
    fn the_artist_on_any_side_of_the_dash_is_not_the_song() {
        for title in ["Artist - Song", "Song - Artist", "ArtistVEVO - Artist - Song", "Channel - Artist - Song", "Artist: Song"] {
            assert_eq!(document_identity(title, "Artist"), document_identity("Song", "Artist"), "{title}");
        }
    }
}
