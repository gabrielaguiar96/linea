// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/tests.rs
//! Cross-module tests for the lrclib sub-modules. The test mod was
//! originally inline at the bottom of `lrclib_old.rs`; Commit 8
//! moved it to this file so that the eventual `git rm lrclib_old.rs`
//! (Commit 9) does not delete the test coverage.
//!
//! Imports are adjusted: in the original location, `super` was
//! `lrclib_old` (and the file re-exported the test helpers). Here,
//! `super` is the `lrclib` module, so the helpers are referenced
//! through their owning sub-module
//! (`super::normalizer::public_title_candidates_for_test`, etc.).

use crate::{track_normalization::clean_youtube_title, types::LyricsTrackRequest};
use super::conversion::response_to_document;
use super::types::LrcLibLyricsResponse;

fn base_response() -> LrcLibLyricsResponse {
    LrcLibLyricsResponse {
        id: 1,
        track_name: "Track".to_string(),
        artist_name: "Artist".to_string(),
        album_name: None,
        duration: Some(120.0),
        instrumental: false,
        plain_lyrics: Some("Plain one\nPlain two".to_string()),
        synced_lyrics: None,
    }
}

#[test]
fn prefers_synced_lyrics() {
    let mut response = base_response();
    response.synced_lyrics = Some("[00:01.00]Synced".to_string());

    let document = response_to_document(response, "lrclib").unwrap();

    assert!(document.synced);
    assert_eq!(document.source, "lrclib");
    assert_eq!(document.track_title, "Track");
    assert_eq!(document.artist, "Artist");
    assert_eq!(document.lines[0].timestamp_ms, Some(1_000));
    assert_eq!(document.lines[0].text, "Synced");
}

#[test]
fn deserializes_lrclib_camel_case_response() {
    let response: LrcLibLyricsResponse = serde_json::from_str(
        r#"{
            "id": 7,
            "trackName": "SHE DID IT AGAIN",
            "artistName": "Tyla",
            "albumName": "WE WANNA PARTY",
            "duration": 214.0,
            "instrumental": false,
            "plainLyrics": "Deep down you want me",
            "syncedLyrics": "[00:00.25] Deep down you want me"
        }"#,
    )
    .expect("camel-case response should deserialize");

    assert_eq!(response.track_name, "SHE DID IT AGAIN");
    assert_eq!(response.artist_name, "Tyla");
    assert_eq!(
        response.synced_lyrics.as_deref(),
        Some("[00:00.25] Deep down you want me")
    );
}

#[test]
fn falls_back_to_plain_lyrics() {
    let document = response_to_document(base_response(), "lrclib").unwrap();

    assert!(!document.synced);
    assert_eq!(document.lines.len(), 2);
    assert_eq!(document.lines[0].timestamp_ms, None);
    assert_eq!(document.lines[0].text, "Plain one");
}

#[test]
fn ignores_instrumental_tracks() {
    let mut response = base_response();
    response.instrumental = true;

    assert!(response_to_document(response, "lrclib").is_none());
}

#[test]
fn cleans_common_youtube_title_suffixes() {
    assert_eq!(
        clean_youtube_title("SHE DID IT AGAIN (Official Music Video)"),
        "SHE DID IT AGAIN"
    );
}

#[test]
fn cleans_pt_br_traducao_legendado_noise_labels() {
    assert_eq!(
        clean_youtube_title("ROSALÍA & The Weeknd - LA FAMA (Tradução/Legendado) [Clip Oficial]"),
        "ROSALÍA & The Weeknd - LA FAMA"
    );
    assert_eq!(
        clean_youtube_title("LA FAMA - rosalia, the weeknd [TRADUÇÃO/LEGENDADO]"),
        "LA FAMA - rosalia, the weeknd"
    );
    assert_eq!(
        clean_youtube_title("Bad Bunny - Tití Me Preguntó (Tradução)"),
        "Bad Bunny - Tití Me Preguntó"
    );
}

#[test]
fn creates_track_name_candidate_from_youtube_video_title() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Tyla - SHE DID IT AGAIN (Official Music Video) ft. Zara Larsson",
    );

    assert_eq!(candidates[0], "SHE DID IT AGAIN");
}

#[test]
fn creates_track_name_candidate_from_colon_youtube_video_title() {
    let candidates =
        super::normalizer::public_title_candidates_for_test("Paramore: Decode [OFFICIAL VIDEO]");

    assert_eq!(candidates[0], "Decode");
}

#[test]
fn prioritizes_clean_track_name_for_official_visualizer_titles() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Tyla - Truth or Dare (Official Visualizer)",
    );

    assert_eq!(candidates[0], "Truth or Dare");
}

#[test]
fn creates_track_name_candidate_without_feature_suffix() {
    let cands = super::normalizer::public_title_candidates_for_test(
        "Artist - Song feat. Someone (Official Video)",
    );
    assert!(
        cands.iter().any(|c| c.contains("Song")),
        "expected base title candidate, got {:?}",
        cands
    );
}

#[test]
fn creates_track_name_candidate_without_terminal_punctuation() {
    assert!(
        super::normalizer::public_title_candidates_for_test("RAYE - Genesis.")
            .contains(&"Genesis".to_string())
    );
}

#[test]
fn creates_clean_candidate_from_songline_live_performance_title() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Billie Eilish – WILDFLOWER (Live Performance from Amazon Music’s Songline)",
    );

    assert_eq!(candidates[0], "WILDFLOWER");
}

#[test]
fn creates_clean_candidate_from_remaster_video_title() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster) - YouTube",
    );

    assert_eq!(candidates[0], "Never Gonna Give You Up");
}

#[test]
fn prioritizes_clean_track_name_for_addison_rae_official_video() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Addison Rae - Headphones On (Official Video)",
    );

    assert_eq!(candidates[0], "Headphones On");
}

#[test]
fn creates_clean_title_candidate_from_portuguese_official_clip() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Example Artist - Example Song (Clipe Oficial) - YouTube",
    );

    assert_eq!(candidates[0], "Example Song");
}

#[test]
fn creates_clean_candidate_from_compact_artist_title_and_event_suffix() {
    let track = LyricsTrackRequest {
        title: "Example Artist-Example Song (Video Oficial) – FIFA World Cup 2026-".to_string(),
        artist: "Example Artist-Example Song (Video Oficial)".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: None,
        video_id: Some("JYuHgBZaFu4".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=JYuHgBZaFu4".to_string()),
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "Example Song"
    );
    assert_eq!(
        super::normalizer::public_artist_candidates_for_test(&track)[0],
        "Example Artist"
    );
    assert_eq!(
        super::normalizer::public_search_query_candidates_for_test(&track)[0],
        "Example Artist Example Song"
    );
}

#[test]
fn creates_clean_candidate_from_featured_official_video_metadata() {
    let track = LyricsTrackRequest {
        title: "ROSALÍA - La Perla (Official Video) ft. Yahritza Y Su Esencia".to_string(),
        artist: "ROSALÍA".to_string(),
        featured_artists: vec!["Yahritza Y Su Esencia".to_string()],
        album: None,
        duration_ms: Some(209_941),
        video_id: Some("GkTWxDB21cA".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=GkTWxDB21cA".to_string()),
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "La Perla"
    );
    assert_eq!(
        super::normalizer::public_artist_candidates_for_test(&track)[0],
        "ROSALÍA"
    );
    assert_eq!(
        super::normalizer::public_search_query_candidates_for_test(&track)[0],
        "ROSALÍA La Perla"
    );
    assert!(
        super::normalizer::public_search_query_candidates_for_test(&track)
            .contains(&"ROSALÍA Yahritza Y Su Esencia La Perla".to_string())
    );
}

#[test]
fn removes_parenthetical_credit_noise_from_track_candidates() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Billie Eilish - THE GREATEST (BILLIE BY FINNEAS)",
    );

    assert_eq!(candidates[0], "THE GREATEST");
}

#[test]
fn creates_broad_search_query_from_clean_artist_and_title() {
    let track = LyricsTrackRequest {
        title: "Addison Rae - Headphones On (Official Video)".to_string(),
        artist: "AddisonRaeVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(240_000),
        video_id: None,
        source_url: None,
    };

    let candidates = super::normalizer::public_search_query_candidates_for_test(&track);

    assert_eq!(candidates[0], "Addison Rae Headphones On");
}

#[test]
fn caps_broad_search_queries_to_avoid_request_storms() {
    let track = LyricsTrackRequest {
        title: "JADEVEVO - JADE - Church (Official Video) [YouTube]".to_string(),
        artist: "JADEVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(190_000),
        video_id: None,
        source_url: None,
    };

    let candidates = super::normalizer::public_search_query_candidates_for_test(&track);

    assert!(candidates.len() <= 4);
}

#[test]
fn creates_clean_artist_candidate_from_topic_channel_metadata() {
    let track = LyricsTrackRequest {
        title: "Skin & Bones.".to_string(),
        artist: "RAYE - Topic".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(195_000),
        video_id: None,
        source_url: None,
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "Skin & Bones"
    );
    assert_eq!(
        super::normalizer::public_artist_candidates_for_test(&track)[0],
        "RAYE"
    );
}

#[test]
fn preserves_live_title_candidate_before_studio_candidate() {
    let candidates = super::normalizer::public_title_candidates_for_test("Artist - Song (Live)");

    let live_index = candidates
        .iter()
        .position(|candidate| candidate == "Song (Live)")
        .expect("live title candidate should be preserved");
    let studio_index = candidates.iter().position(|candidate| candidate == "Song");

    assert!(studio_index.is_none_or(|index| live_index < index));
}

#[test]
fn strips_live_from_rehearsal_as_noise() {
    // "live from rehearsal" is YouTube-specific noise, not a version
    // qualifier that LRCLIB would use.  clean_youtube_title should
    // strip it, leaving the bare title as the first candidate.
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Olivia Rodrigo - obsessed (live from rehearsal)",
    );
    assert_eq!(candidates[0], "obsessed");
    assert!(!candidates.contains(&"obsessed (live from rehearsal)".to_string()));
}

#[test]
fn scores_synced_close_title_artist_duration_above_first_synced_result() {
    let track = LyricsTrackRequest {
        title: "Tyla - SHE DID IT AGAIN (Official Music Video)".to_string(),
        artist: "TylaVEVO".to_string(),
        featured_artists: Vec::new(),
        album: Some("WE WANNA PARTY".to_string()),
        duration_ms: Some(214_000),
        video_id: None,
        source_url: None,
    };
    let responses = vec![
        LrcLibLyricsResponse {
            id: 1,
            track_name: "Did It Again".to_string(),
            artist_name: "Someone Else".to_string(),
            album_name: Some("Compilation".to_string()),
            duration: Some(188.0),
            instrumental: false,
            plain_lyrics: None,
            synced_lyrics: Some("[00:01.00]Wrong".to_string()),
        },
        LrcLibLyricsResponse {
            id: 2,
            track_name: "SHE DID IT AGAIN".to_string(),
            artist_name: "Tyla".to_string(),
            album_name: Some("WE WANNA PARTY".to_string()),
            duration: Some(214.0),
            instrumental: false,
            plain_lyrics: None,
            synced_lyrics: Some("[00:01.00]Right".to_string()),
        },
    ];

    let chosen = super::scoring::best_search_response_for_test(&track, responses).unwrap();

    assert_eq!(chosen.id, 2);
}

/// Duration must never hard-reject (YouTube intros / long clips).
#[test]
fn duration_never_hard_rejects() {
    let track = LyricsTrackRequest {
        title: "He Didnt Stay".to_string(),
        artist: "Blue María".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(161_000),
        video_id: Some("w_khjvu6jTo".to_string()),
        source_url: None,
    };
    let long = LrcLibLyricsResponse {
        id: 1,
        track_name: "He Didnt Stay".to_string(),
        artist_name: "Blue María".to_string(),
        album_name: None,
        duration: Some(900.0), // "movie" clip
        instrumental: false,
        plain_lyrics: None,
        synced_lyrics: Some("[00:28.87]Line\n[14:00.00]Still valid by title".to_string()),
    };
    assert!(!super::scoring::duration_hard_reject(&track, &long));
    assert_eq!(super::scoring::duration_score(&track, &long), 0);
    // Title match still ranks; duration does not kill the candidate.
    assert!(super::scoring::score_lrclib_response(&track, &long) > i32::MIN);
}

/// Wrong title still loses to correct title (duration ignored).
#[test]
fn prefers_title_match_over_wrong_song_even_with_any_duration() {
    let track = LyricsTrackRequest {
        title: "He Didnt Stay".to_string(),
        artist: "Blue María".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(161_000),
        video_id: Some("w_khjvu6jTo".to_string()),
        source_url: None,
    };
    let wrong = LrcLibLyricsResponse {
        id: 1,
        track_name: "Some Other Song".to_string(),
        artist_name: "Blue María".to_string(),
        album_name: None,
        duration: Some(161.0),
        instrumental: false,
        plain_lyrics: None,
        synced_lyrics: Some(
            "[00:28.87]Tired, tired eyes look up and see\n[03:39.87]Last line".to_string(),
        ),
    };
    let right = LrcLibLyricsResponse {
        id: 2,
        track_name: "He Didnt Stay".to_string(),
        artist_name: "Blue María".to_string(),
        album_name: None,
        duration: Some(900.0),
        instrumental: false,
        plain_lyrics: None,
        synced_lyrics: Some("[00:10.00]He didnt stay\n[02:30.00]Outro".to_string()),
    };
    let chosen = super::scoring::best_search_response_for_test(&track, vec![wrong, right]);
    assert_eq!(chosen.map(|r| r.id), Some(2));
}

#[test]
fn rejects_same_artist_synced_candidate_with_completely_different_title() {
    // Regression: "Tove Lo - des fleurs x stromae" matched the wrong song
    // ("I'm your girl right?"). The wrong row won purely on synced + exact
    // artist (500 + 300) with zero title overlap. A request with a usable
    // song title must not select a candidate whose title shares no tokens.
    let track = LyricsTrackRequest {
        title: "Tove Lo - des fleurs x stromae".to_string(),
        artist: "Tove Lo".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: None,
        video_id: Some("5Zi5mI9kwhA".to_string()),
        source_url: None,
    };
    let responses = vec![
        // Wrong song: same artist, synced, but totally unrelated title.
        LrcLibLyricsResponse {
            id: 1,
            track_name: "I'm Your Girl Right".to_string(),
            artist_name: "Tove Lo".to_string(),
            album_name: None,
            duration: None,
            instrumental: false,
            plain_lyrics: None,
            synced_lyrics: Some("[00:01.00]I'm your girl right".to_string()),
        },
        // Correct song: same artist, title overlaps the request.
        LrcLibLyricsResponse {
            id: 2,
            track_name: "des fleurs".to_string(),
            artist_name: "Tove Lo".to_string(),
            album_name: None,
            duration: None,
            instrumental: false,
            plain_lyrics: Some("des fleurs pour toi".to_string()),
            synced_lyrics: None,
        },
    ];

    let chosen = super::scoring::best_search_response_for_test(&track, responses);

    // Must pick the correct title, never the wrong-title synced row.
    assert_eq!(chosen.map(|response| response.id), Some(2));
}

#[test]
fn keeps_feat_variant_with_shared_title_tokens_over_wrong_title() {
    // The title floor must not punish legit feat./remix variants: a candidate
    // whose title shares real tokens with the request still passes, and is
    // preferred over a same-artist synced row with no title overlap.
    let track = LyricsTrackRequest {
        title: "Levitating".to_string(),
        artist: "Dua Lipa".to_string(),
        featured_artists: vec!["DaBaby".to_string()],
        album: None,
        duration_ms: None,
        video_id: None,
        source_url: None,
    };
    let responses = vec![
        // Wrong song: same artist, synced, but no title overlap.
        LrcLibLyricsResponse {
            id: 1,
            track_name: "New Rules".to_string(),
            artist_name: "Dua Lipa".to_string(),
            album_name: None,
            duration: None,
            instrumental: false,
            synced_lyrics: Some("[00:01.00]One, one, one".to_string()),
            plain_lyrics: None,
        },
        // Correct: feat. variant title that shares the "levitating" token.
        LrcLibLyricsResponse {
            id: 2,
            track_name: "Levitating (feat. DaBaby)".to_string(),
            artist_name: "Dua Lipa".to_string(),
            album_name: None,
            duration: None,
            instrumental: false,
            synced_lyrics: Some("[00:01.00]If you wanna run away with me".to_string()),
            plain_lyrics: None,
        },
    ];

    let chosen = super::scoring::best_search_response_for_test(&track, responses).unwrap();

    assert_eq!(chosen.id, 2);
}

/// Duration is deliberately blind (commit 34f63d70, owner 2026-07-18):
/// `duration_score`/`duration_hard_reject` were zeroed because YouTube
/// durations are unreliable, so LRCLIB candidates must never be ranked or
/// rejected by duration. This replaces the old
/// `scores_matching_duration_variant_above_short_album_version` test, which
/// asserted the pre-34f63d70 policy — that the candidate whose duration
/// matched the YouTube request should win. Two near-duplicate LRCLIB entries
/// for the same song (MOTOMAMI 188s vs MOTOMAMI + 251.424s) score identically
/// once duration is out of the equation, so the winner must not flip when the
/// durations are swapped between them.
#[test]
fn duration_never_ranks_between_near_duplicate_variants() {
    let track = LyricsTrackRequest {
        title: "LA FAMA".to_string(),
        artist: "ROSALÍA".to_string(),
        featured_artists: vec!["The Weeknd".to_string()],
        album: None,
        duration_ms: Some(251_401),
        video_id: Some("e-CEd6xrRQc".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=e-CEd6xrRQc".to_string()),
    };
    let short_album_version = LrcLibLyricsResponse {
        id: 4207030,
        track_name: "LA FAMA".to_string(),
        artist_name: "Rosalía".to_string(),
        album_name: Some("MOTOMAMI".to_string()),
        duration: Some(188.0),
        instrumental: false,
        plain_lyrics: Some("Lo que pasó a ti te lo cuento".to_string()),
        synced_lyrics: Some(
            "[00:29.18] Lo que pasó a ti te lo cuento\n[03:02.25] Pero nunca me la voy a cazá"
                .to_string(),
        ),
    };
    let matching_duration_variant = LrcLibLyricsResponse {
        id: 16936614,
        track_name: "LA FAMA".to_string(),
        artist_name: "Rosalía".to_string(),
        album_name: Some("MOTOMAMI +".to_string()),
        duration: Some(251.424),
        instrumental: false,
        plain_lyrics: Some("Lo que pasó a ti te lo cuento".to_string()),
        synced_lyrics: Some(
            "[00:29.18] Lo que pasó a ti te lo cuento\n[03:26.33] Pero nunca me la voy a cazá\n[03:27.04] "
                .to_string(),
        ),
    };

    assert_eq!(
        super::scoring::duration_score(&track, &short_album_version),
        0
    );
    assert_eq!(
        super::scoring::duration_score(&track, &matching_duration_variant),
        0
    );

    let chosen_before_swap = super::scoring::best_search_response_for_test(
        &track,
        vec![
            short_album_version.clone(),
            matching_duration_variant.clone(),
        ],
    )
    .unwrap();

    // Swap which candidate carries the YouTube-matching duration. If
    // duration still influenced ranking, this would flip the winner; it
    // must not.
    let mut short_album_version_swapped = short_album_version.clone();
    let mut matching_duration_variant_swapped = matching_duration_variant.clone();
    short_album_version_swapped.duration = matching_duration_variant.duration;
    matching_duration_variant_swapped.duration = short_album_version.duration;

    let chosen_after_swap = super::scoring::best_search_response_for_test(
        &track,
        vec![
            short_album_version_swapped,
            matching_duration_variant_swapped,
        ],
    )
    .unwrap();

    assert_eq!(chosen_before_swap.id, chosen_after_swap.id);
}

#[test]
fn scores_continuous_video_variant_above_duration_match_with_large_gap() {
    let track = LyricsTrackRequest {
        title: "LA FAMA".to_string(),
        artist: "ROSALÍA".to_string(),
        featured_artists: vec!["The Weeknd".to_string()],
        album: None,
        duration_ms: Some(251_401),
        video_id: Some("e-CEd6xrRQc".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=e-CEd6xrRQc".to_string()),
    };
    let responses = vec![
        LrcLibLyricsResponse {
            id: 16936614,
            track_name: "LA FAMA".to_string(),
            artist_name: "Rosalía".to_string(),
            album_name: Some("MOTOMAMI +".to_string()),
            duration: Some(251.424),
            instrumental: false,
            plain_lyrics: Some("Lo que pasó a ti te lo cuento".to_string()),
            synced_lyrics: Some(
                "[00:29.18] Lo que pasó a ti te lo cuento\n[01:08.20] Yo, como si nada\n[02:07.57] Es mala amante la fama\n[03:26.33] Pero nunca me la voy a cazá"
                    .to_string(),
            ),
        },
        LrcLibLyricsResponse {
            id: 12743062,
            track_name: "LA FAMA".to_string(),
            artist_name: "ROSALÍA".to_string(),
            album_name: Some("MOTOMAMI +".to_string()),
            duration: Some(226.0),
            instrumental: false,
            plain_lyrics: Some("Lo que pasó a ti te lo cuento".to_string()),
            synced_lyrics: Some(
                "[00:39.30] Lo que pasó\n[01:18.47] Yo como si nada\n[01:24.54] Es mala amante la fama\n[01:31.59] Es demasiao' traicionera, como ella viene, se me va\n[01:38.39] Yo sé que será celosa, yo nunca le confiaré\n[01:45.64] Si quiero duermo con ella, pero nunca me la voy a casar\n[01:53.77] Lo que pasó\n[02:15.72] Es mala amante la fama y no va a quererme de verdad\n[02:43.39] No hay manera\n[02:59.99] No hay manera que desaparezca\n[03:12.33] Es mala amante la fama y no va a quererme de verdad\n[03:33.22] Si quiero duermo con ella, pero nunca me la voy a casar"
                    .to_string(),
            ),
        },
    ];

    let chosen = super::scoring::best_search_response_for_test(&track, responses).unwrap();

    assert_eq!(chosen.id, 12743062);
}

#[test]
fn scores_plain_lyrics_as_usable_but_below_synced_lyrics() {
    let track = LyricsTrackRequest {
        title: "Church".to_string(),
        artist: "JADE".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(190_000),
        video_id: None,
        source_url: None,
    };
    let responses = vec![
        LrcLibLyricsResponse {
            id: 1,
            track_name: "Church".to_string(),
            artist_name: "JADE".to_string(),
            album_name: None,
            duration: Some(190.0),
            instrumental: false,
            plain_lyrics: Some("Plain line".to_string()),
            synced_lyrics: None,
        },
        LrcLibLyricsResponse {
            id: 2,
            track_name: "Church".to_string(),
            artist_name: "JADE".to_string(),
            album_name: None,
            duration: Some(191.0),
            instrumental: false,
            plain_lyrics: None,
            synced_lyrics: Some("[00:01.00]Synced line".to_string()),
        },
    ];

    let chosen = super::scoring::best_search_response_for_test(&track, responses).unwrap();

    assert_eq!(chosen.id, 2);
}

#[test]
fn creates_candidates_for_common_music_video_noise() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "JADEVEVO - JADE - Church (Official Video) [YouTube]",
    );

    assert!(candidates.contains(&"Church".to_string()));
    assert!(candidates
        .iter()
        .any(|candidate| candidate == "JADE - Church"));
}

#[test]
fn creates_artist_candidate_from_vevo_media_metadata() {
    let track = LyricsTrackRequest {
        title: "Tyla - SHE DID IT AGAIN (Official Music Video) ft. Zara Larsson".to_string(),
        artist: "TylaVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(215_361),
        video_id: None,
        source_url: None,
    };

    assert!(
        super::normalizer::public_artist_candidates_for_test(&track).contains(&"Tyla".to_string())
    );
}

#[test]
fn creates_clean_artist_and_title_candidates_from_musicvevo_metadata() {
    let track = LyricsTrackRequest {
        title: "Doja Cat - Jealous Type (Official Video)".to_string(),
        artist: "dojacatVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(188_821),
        video_id: None,
        source_url: None,
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "Jealous Type"
    );
    assert!(super::normalizer::public_artist_candidates_for_test(&track)
        .contains(&"Doja Cat".to_string()));
}

#[test]
fn creates_clean_title_candidate_from_lowercase_lyric_visualizer_metadata() {
    let track = LyricsTrackRequest {
        title: "Ariana Grande - warm (lyric visualizer)".to_string(),
        artist: "ArianaGrandeVevo".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(202_000),
        video_id: None,
        source_url: None,
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "warm"
    );
    assert!(super::normalizer::public_artist_candidates_for_test(&track)
        .contains(&"Ariana Grande".to_string()));
}

#[test]
fn creates_clean_title_candidate_from_lowercase_official_video_metadata() {
    let track = LyricsTrackRequest {
        title: "Madison Beer - lovergirl (official music video)".to_string(),
        artist: "MadisonBeerMusicVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(202_000),
        video_id: None,
        source_url: None,
    };

    assert_eq!(
        super::normalizer::public_title_candidates_for_test(&track.title)[0],
        "lovergirl"
    );
    assert!(super::normalizer::public_artist_candidates_for_test(&track)
        .contains(&"Madison Beer".to_string()));
}

#[test]
fn prioritizes_clean_artist_candidate_over_vevo_channel_name() {
    let track = LyricsTrackRequest {
        title: "RAYE - Black Mascara. (Official Music Video)".to_string(),
        artist: "RayeVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(250_000),
        video_id: None,
        source_url: None,
    };

    let candidates = super::normalizer::public_artist_candidates_for_test(&track);

    assert!(candidates.contains(&"Raye".to_string()));
}

#[test]
fn strips_from_movie_parenthetical_from_title_candidates() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "Tate McRae - Just Keep Watching (From F1® The Movie) (Official Video)",
    );

    assert!(
        candidates.contains(&"Just Keep Watching".to_string()),
        "expected 'Just Keep Watching' in candidates, got {:?}",
        candidates
    );
}

#[test]
fn does_not_split_mc_prefix_in_artist_name() {
    let track = LyricsTrackRequest {
        title: "Tate McRae - Just Keep Watching (Official Video)".to_string(),
        artist: "TateMcRaeVEVO".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(146_681),
        video_id: Some("dpvQqmX6SUI".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=dpvQqmX6SUI".to_string()),
    };

    let candidates = super::normalizer::public_artist_candidates_for_test(&track);

    assert!(
        candidates.contains(&"Tate McRae".to_string()),
        "expected 'Tate McRae' in candidates, got {:?}",
        candidates
    );
    assert!(
        !candidates.iter().any(|c| c == "Tate Mc Rae"),
        "should not contain 'Tate Mc Rae', got {:?}",
        candidates
    );
}

#[test]
fn title_candidates_snapshot_for_la_fama() {
    let candidates = super::normalizer::public_title_candidates_for_test(
        "ROSALÍA - LA FAMA (Official Video) ft. The Weeknd",
    );
    assert_eq!(
        candidates,
        vec![
            "LA FAMA",
            "LA FAMA  ft. The Weeknd",
            "ROSALÍA - LA FAMA",
            "ROSALÍA - LA FAMA  ft. The Weeknd",
            "ROSALÍA - LA FAMA (Official Video) ft. The Weeknd",
        ]
    );
}

#[test]
fn title_candidates_snapshot_for_the_greatest() {
    let candidates =
        super::normalizer::public_title_candidates_for_test("Billie Eilish - THE GREATEST");
    assert_eq!(
        candidates,
        vec!["THE GREATEST", "Billie Eilish - THE GREATEST",]
    );
}

#[test]
fn title_candidates_snapshot_for_dai_dai() {
    let candidates =
        super::normalizer::public_title_candidates_for_test("Shakira, Burna Boy - Dai Dai");
    assert_eq!(candidates, vec!["Dai Dai", "Shakira, Burna Boy - Dai Dai",]);
}

#[test]
fn creates_artist_candidate_with_joined_compound_surname() {
    // YouTube sometimes sends compound surnames with spaces in metadata.
    // join_compound_surname re-joins them (e.g., "Mc Rae" → "McRae",
    // "Mac Donald" → "MacDonald"). This tests that such joined forms
    // appear as search candidates — specifically a prefix ("Mac ")
    // that split_camel_case_artist's Mc-only fixup does NOT handle.
    let track = LyricsTrackRequest {
        title: "Song Title".to_string(),
        artist: "Foster Mac Allen".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(240_000),
        video_id: None,
        source_url: None,
    };

    let candidates = super::normalizer::public_artist_candidates_for_test(&track);

    assert!(
        candidates.contains(&"Foster MacAllen".to_string()),
        "expected 'Foster MacAllen' in candidates, got {:?}",
        candidates
    );
}

#[test]
fn text_similarity_matches_compound_surname_via_token_join() {
    let score = super::scoring::text_similarity_score_for_test("Tate Mc Rae", "Tate McRae");
    assert_eq!(
        score, 300,
        "expected 300 for joined-token match, got {score}"
    );
}

#[test]
fn text_similarity_normal_match_still_works() {
    let score = super::scoring::text_similarity_score_for_test("Tate McRae", "Tate McRae");
    assert_eq!(score, 300);
}

#[test]
fn text_similarity_different_artists_still_scores_low() {
    let score = super::scoring::text_similarity_score_for_test("Taylor Swift", "Tate McRae");
    assert!(score < 300);
}

#[test]
fn creates_artist_candidate_with_joined_mc_surname() {
    let track = LyricsTrackRequest {
        title: "Tate McRae - Just Keep Watching (From F1® The Movie) (Official Video)".to_string(),
        artist: "Tate Mc Rae".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: Some(146_681),
        video_id: Some("dpvQqmX6SUI".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=dpvQqmX6SUI".to_string()),
    };

    let candidates = super::normalizer::public_artist_candidates_for_test(&track);

    assert!(
        candidates.contains(&"Tate McRae".to_string()),
        "expected 'Tate McRae' in candidates, got {:?}",
        candidates
    );
}

#[test]
fn prioritizes_inferred_artist_over_channel_name_metadata() {
    let track = LyricsTrackRequest {
        // Channel name = "Jimmy Kimmel Live", but title starts with "Olivia Rodrigo -"
        title: "Olivia Rodrigo - stupid song WORLD PREMIERE".to_string(),
        artist: "Jimmy Kimmel Live".to_string(),
        featured_artists: Vec::new(),
        album: None,
        duration_ms: None,
        video_id: Some("9aIrLUivSHs".to_string()),
        source_url: Some("https://www.youtube.com/watch?v=9aIrLUivSHs".to_string()),
    };

    let candidates = super::normalizer::public_artist_candidates_for_test(&track);

    assert!(
        candidates.contains(&"Olivia Rodrigo".to_string()),
        "expected inferred artist 'Olivia Rodrigo' first in candidates, got {:?}",
        candidates
    );
}

/// A local LRCLIB that finds nothing (404 to every lookup, no search result) and keeps the path and
/// query of each request it got, in order, decoded.
async fn recording_lrclib() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = head.split_whitespace().nth(1).unwrap_or("/");
            let decoded = urlencoding::decode(target).map(|t| t.into_owned()).unwrap_or_else(|_| target.to_string());
            let reply = if decoded.starts_with("/api/search") {
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            };
            log.lock().unwrap().push(decoded);
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    });
    (url, seen)
}

/// What the YouTube player reports (the video's title and its channel, with the video id) asks
/// LRCLIB for the song itself on the first try: the id never takes the song's place.
#[tokio::test]
async fn youtube_video_metadata_reaches_lrclib_as_the_song() {
    let (url, seen) = recording_lrclib().await;
    let playing = crate::playback::NowPlaying {
        source: "youtube".to_string(),
        title: "Olivia Rodrigo - the cure (Official Video)".to_string(),
        artist: "OliviaRodrigoVEVO".to_string(),
        album: None,
        duration_ms: Some(214_000),
        position_ms: 0,
        position_at_ms: 0,
        playing: true,
        video_id: Some("OA2YUsJyQI0".to_string()),
        rate_permille: None,
    };

    let found = super::fetch_lyrics(&url, &playing.to_request()).await.unwrap();

    assert_eq!(found, None);
    let seen = seen.lock().unwrap().clone();
    let first = seen.first().expect("LRCLIB was asked");
    assert!(first.starts_with("/api/get?"), "{first}");
    let param = |name: &str| {
        first
            .split(['?', '&'])
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
            .map(String::from)
    };
    assert_eq!(param("track_name").as_deref(), Some("the cure"), "{first}");
    assert_eq!(param("artist_name").as_deref(), Some("Olivia Rodrigo"), "{first}");
}

/// A chorus with both its times on one line leaves no hole: it is judged as the same lyrics written out.
#[test]
fn lyrics_with_several_times_on_a_line_score_as_the_same_written_out() {
    let track = LyricsTrackRequest {
        title: "Track".into(),
        artist: "Artist".into(),
        featured_artists: vec![],
        album: None,
        duration_ms: Some(120_000),
        video_id: None,
        source_url: None,
    };
    let score = |lrc: &str| {
        super::scoring::score_lrclib_response(&track, &LrcLibLyricsResponse { synced_lyrics: Some(lrc.into()), ..base_response() })
    };
    let written_out = "[00:10.00]a\n[00:25.00]b\n[00:40.00]c\n[00:55.00]a\n[01:10.00]b";
    assert_eq!(score("[00:10.00][00:55.00]a\n[00:25.00][01:10.00]b\n[00:40.00]c"), score(written_out));
}

/// What YouTube Music says playing "expectations" with its guest, to someone who uses it in Portuguese.
fn a_duet() -> crate::playback::NowPlaying {
    crate::playback::NowPlaying {
        source: "youtube".to_string(),
        title: "expectations (part. Chappell Roan)".to_string(),
        artist: "Olivia Rodrigo".to_string(),
        album: None,
        duration_ms: Some(223_000),
        position_ms: 0,
        position_at_ms: 0,
        playing: true,
        video_id: Some("lineaduet01".to_string()),
        rate_permille: None,
    }
}

/// A local LRCLIB with these songs, `(title, artist, first line)`, found by their exact names.
async fn lrclib_with(songs: &'static [(&'static str, &'static str, &'static str)]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            let asked = |title: &str, artist: &str| {
                target.starts_with(&format!("/api/get?track_name={}&artist_name={}", urlencoding::encode(title), urlencoding::encode(artist)))
            };
            let (status, body) = match songs.iter().find(|(title, artist, _)| asked(title, artist)) {
                Some((title, artist, line)) => (
                    "200 OK",
                    serde_json::json!({ "id": 1, "trackName": title, "artistName": artist, "duration": 223.0, "instrumental": false,
                        "plainLyrics": line, "syncedLyrics": format!("[00:10.00] {line}\n[00:20.00] the second line") }).to_string(),
                ),
                None if target.starts_with("/api/search") => ("200 OK", "[]".to_string()),
                None => ("404 Not Found", String::new()),
            };
            let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    });
    url
}

async fn first_line_of_the_duet(songs: &'static [(&'static str, &'static str, &'static str)]) -> Option<String> {
    first_line_of(a_duet(), songs).await
}

async fn first_line_of(song: crate::playback::NowPlaying, songs: &'static [(&'static str, &'static str, &'static str)]) -> Option<String> {
    let url = lrclib_with(songs).await;
    super::fetch_lyrics(&url, &song.to_request()).await.unwrap().map(|found| found.lines[0].text.clone())
}

#[tokio::test]
async fn a_duet_gets_its_own_lyrics_and_not_those_of_its_version_for_one_voice() {
    const SOLO: (&str, &str, &str) = ("expectations", "Olivia Rodrigo", "for one voice");
    const DUET: (&str, &str, &str) = ("expectations (feat. Chappell Roan)", "Olivia Rodrigo", "for two voices");
    const SHARED: (&str, &str, &str) = ("expectations (feat. Chappell Roan)", "Olivia Rodrigo, Chappell Roan", "kept under both");
    assert_eq!(first_line_of_the_duet(&[SOLO, SHARED, DUET]).await.as_deref(), Some("for two voices"));
    assert_eq!(first_line_of_the_duet(&[SOLO, SHARED]).await.as_deref(), Some("kept under both"));
    // Nothing better: the song's own words, for one voice.
    assert_eq!(first_line_of_the_duet(&[SOLO]).await.as_deref(), Some("for one voice"));
}

#[tokio::test]
async fn two_artists_joined_in_the_persons_language_are_found_as_the_catalog_joins_them() {
    let two = |artist: &str| crate::playback::NowPlaying { title: "Shallow".into(), artist: artist.into(), ..a_duet() };
    const SONG: (&str, &str, &str) = ("Shallow", "ROSÉ & Bruno Mars", "for two voices");
    assert_eq!(first_line_of(two("ROSÉ e Bruno Mars"), &[SONG]).await.as_deref(), Some("for two voices"));
    // A duo whose own name has that word is asked for by it, and wins.
    const DUO: (&str, &str, &str) = ("Shallow", "Zezé e Luciano", "the duo's");
    const OTHER: (&str, &str, &str) = ("Shallow", "Zezé & Luciano", "another's");
    assert_eq!(first_line_of(two("Zezé e Luciano"), &[OTHER, DUO]).await.as_deref(), Some("the duo's"));
}
