// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/identity.rs (only the pure identity functions).
use crate::types::LyricsTrackRequest;

// Kept for the identity-correction flow (extension plan); only tests use it today.
#[allow(dead_code)]
fn song_title(track: &LyricsTrackRequest) -> String {
    canonical_song_title(&track.title)
}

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

#[allow(dead_code)]
fn effective_identity(track: &LyricsTrackRequest) -> (String, String) {
    effective_identity_parts(&track.title, &track.artist)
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

#[allow(dead_code)]
pub(crate) fn same_song_title(left: &LyricsTrackRequest, right: &LyricsTrackRequest) -> bool {
    song_title(left) == song_title(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(title: &str, artist: &str) -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: title.into(),
            artist: artist.into(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: Some("identity-video".into()),
            source_url: None,
        }
    }

    #[test]
    fn metadata_correction_song_identity_ignores_video_noise_and_channel_spelling() {
        assert_eq!(
            effective_identity(&request(
                "Artist - First Song (Official Video)",
                "ArtistVEVO"
            )),
            effective_identity(&request("First Song (Lyric Video)", "Artist"))
        );
    }

    #[test]
    fn metadata_correction_title_guard_preserves_canonical_artist_refinement() {
        assert!(same_song_title(
            &request(
                "Real Artist - First Song (Live Performance)",
                "Previous Artist"
            ),
            &request("First Song", "Real Artist")
        ));
    }

    #[test]
    fn metadata_correction_shared_artist_and_song_words_do_not_identify_a_song() {
        assert!(!same_song_title(
            &request("Example Artist - First Song", "Example Artist"),
            &request("Example Artist - Second Song", "Example Artist")
        ));
    }
}

