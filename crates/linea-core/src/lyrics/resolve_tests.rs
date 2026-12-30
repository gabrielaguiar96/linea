// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/tests.rs (cross_validation_tests, wrong_track_guard_tests,
// lrclib_content_recall_bypass) + testes novos do resolvedor
#[allow(unused_imports)]
use crate::lyrics::cache;
#[allow(unused_imports)]
use crate::lyrics::cache::*;
#[allow(unused_imports)]
use crate::lyrics::guards::*;
#[allow(unused_imports)]
use crate::types::*;

#[cfg(test)]
mod cross_validation_tests {
    use super::*;

    fn make_doc(source: &str, lines: Vec<&str>) -> LyricDocument {
        LyricDocument {
            timing_quality: Default::default(),
            source: source.to_string(),
            track_title: "Test".to_string(),
            artist: "Artist".to_string(),
            synced: true,
            current_line_id: None,
            lines: lines
                .into_iter()
                .enumerate()
                .map(|(i, text)| LyricLine {
                    id: format!("{}", i),
                    text: text.to_string(),
                    timestamp_ms: Some(i as u64 * 5000),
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
    fn identical_texts_score_1_0() {
        let left = make_doc("netease", vec!["Hello world", "Second line"]);
        let right = make_doc("lrclib", vec!["Hello world", "Second line"]);
        let score = lyrics_text_overlap_score(&left, &right);
        assert!((score - 1.0).abs() < 0.01);
    }

    #[test]
    fn completely_different_texts_score_0() {
        let left = make_doc("netease", vec!["Alpha bravo", "Charlie delta"]);
        let right = make_doc("lrclib", vec!["Echo foxtrot", "Golf hotel"]);
        let score = lyrics_text_overlap_score(&left, &right);
        assert!(score < 0.01);
    }

    #[test]
    fn partial_overlap_scores_between_0_and_1() {
        let left = make_doc("netease", vec!["Hello world", "Unique line"]);
        let right = make_doc("lrclib", vec!["Hello world", "Different line"]);
        let score = lyrics_text_overlap_score(&left, &right);
        assert!(score > 0.3);
        assert!(score < 0.9);
    }

    #[test]
    fn case_insensitive_comparison() {
        let left = make_doc("netease", vec!["Hello World"]);
        let right = make_doc("lrclib", vec!["hello world"]);
        let score = lyrics_text_overlap_score(&left, &right);
        assert!((score - 1.0).abs() < 0.01);
    }

    #[test]
    fn empty_lines_score_0() {
        let left = make_doc("netease", vec![]);
        let right = make_doc("lrclib", vec!["Hello world"]);
        let score = lyrics_text_overlap_score(&left, &right);
        assert!(score < 0.01);
    }

    #[test]
    fn real_world_wrong_lyrics_detected() {
        // Simulates the "maggot for brains" scenario: Netease returns
        // lyrics with many wrong words, LRCLIB has correct lyrics.
        let netease = make_doc(
            "netease",
            vec![
                "Walking down the street today",
                "Saw a maggot in my brain",
                "Everything is wrong",
                "Nothing makes me sane",
            ],
        );
        let lrclib = make_doc(
            "lrclib",
            vec![
                "Walking down the street today",
                "Maggot for brains",
                "Everything is gone",
                "Nothing left to gain",
            ],
        );
        let score = lyrics_text_overlap_score(&netease, &lrclib);
        // Should detect divergence (overlap < 0.6)
        assert!(score < 0.6, "Expected overlap < 0.6, got {}", score);
    }
}
/// Regression tests for BUG A ("Tove Lo - des fleurs x stromae" loaded the
/// wrong song "I'm your girl right?"). Two ungated paths could serve mismatched
/// content: prefetch cached every fetched doc without a relevance gate, and the
/// same-video cache hatch served any doc cached under the video id even when the
/// content was a different song. These pin the gate + re-validation.
mod wrong_track_guard_tests {
    use super::*;

    fn lines(texts: &[&str]) -> Vec<LyricLine> {
        texts
            .iter()
            .enumerate()
            .map(|(i, text)| LyricLine {
                id: format!("{i}"),
                text: (*text).to_string(),
                timestamp_ms: Some(i as u64 * 3000),
                is_instrumental: false,
                words: vec![],
            })
            .collect()
    }

    fn doc(title: &str, artist: &str, texts: &[&str]) -> LyricDocument {
        LyricDocument {
            timing_quality: Default::default(),
            source: "lrclib".into(),
            track_title: title.into(),
            artist: artist.into(),
            synced: true,
            current_line_id: None,
            lines: lines(texts),
            calibration_offset_ms: 0,
            length_ms: None,
            catalog_id: None,
            chosen_by: 0,
        }
    }

    fn des_fleurs_track() -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: "Tove Lo - des fleurs x stromae".into(),
            artist: "Tove Lo".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: Some("5Zi5mI9kwhA".into()),
            source_url: None,
        }
    }

    // ── Fix 1: the relevance bar ─────────────────────────────────────────
    #[test]
    fn an_irrelevant_doc_is_below_the_bar() {
        let track = des_fleurs_track();
        // The wrong song's lyrics — same artist, but the content is unrelated.
        let wrong = doc(
            "I'm Your Girl Right",
            "Tove Lo",
            &["I'm your girl right", "tell me that I'm your girl right"],
        );

        let score = doc_relevance_score(&track.title, &track.artist, &wrong);
        assert!(
            score < MIN_DOC_RELEVANCE,
            "wrong-song doc should score below the relevance bar (got {score:.2})"
        );
    }

    #[test]
    fn a_relevant_doc_is_above_the_bar() {
        let track = des_fleurs_track();
        let correct = doc(
            "des fleurs",
            "Tove Lo",
            &["des fleurs pour toi", "des fleurs encore des fleurs"],
        );
        assert!(doc_relevance_score(&track.title, &track.artist, &correct) >= MIN_DOC_RELEVANCE);
    }

    // ── Fix 2: same-video hatch re-validation ────────────────────────────
    // These assert on the actual Tier-3 serve-vs-evict decision the resolver
    // runs, so reverting the trustworthy re-validation turns them red.
    #[test]
    fn same_video_hatch_evicts_mismatched_content() {
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        assert!(
            cache_key.contains("5Zi5mI9kwhA"),
            "cache key must carry the video id for the same-video hatch to apply"
        );
        // Cached under the same video id, but it's the wrong song's lyrics.
        let wrong = doc(
            "I'm Your Girl Right",
            "Tove Lo",
            &["I'm your girl right", "tell me that I'm your girl right"],
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &wrong),
            CacheServeDecision::Evict {
                content_mismatch: true
            },
            "the same-video hatch must EVICT genuinely mismatched content, not serve it"
        );
    }

    #[test]
    fn stale_request_artist_cannot_veto_a_doc_vouched_by_the_title() {
        // Troca de faixa ao vivo (2026-07-07): o artist da media session atrasa
        // um track — o pedido da RAYE saiu com artist="Adela" e o guard de
        // artista descartava o doc CORRETO da Raye. O título voucha pelo doc.
        let track = LyricsTrackRequest {
            title: "RAYE - Click Clack Symphony. Hans Zimmer".into(),
            artist: "Adela".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: Some("HtVcltkn3HI".into()),
            source_url: None,
        };
        let correct = doc(
            "Click Clack Symphony",
            "RAYE",
            &["click clack symphony", "i love the sound of it"],
        );
        let cache_key = cache::cache_key_for_track(&track);
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &correct),
            CacheServeDecision::Serve {
                same_video_metadata_diff: false
            },
            "a stale request artist must not veto a doc whose artist the title contains"
        );
        // O caso same-title/outro-artista continua morrendo: artista do doc
        // fora do título do pedido.
        assert!(!super::request_title_vouches_for_doc_artist(
            "Olivia Rodrigo - vampire",
            "Reggae Vibes Band"
        ));
    }

    #[test]
    fn same_video_hatch_keeps_stale_but_correct_metadata() {
        // Stale/garbled metadata that does NOT match the request title/artist
        // (so it takes the same-video hatch), but the cached lyrics ARE the
        // right song — must be tolerated by re-validation, not evicted.
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        let correct = doc(
            "Unknown Track",
            "Various Artists",
            &[
                "des fleurs pour toi",
                "des fleurs encore des fleurs",
                "des fleurs toujours des fleurs",
            ],
        );
        // Precondition: the metadata genuinely fails the title/artist match, so
        // this exercises the same-video re-validation path (not the exact path).
        assert!(
            !super::cached_document_matches_track(&track, &correct),
            "test setup: stale metadata must not match so the hatch is exercised"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &correct),
            CacheServeDecision::Serve {
                same_video_metadata_diff: true
            },
            "stale-but-correct content for the same video must keep serving"
        );
    }

    #[test]
    fn same_video_hatch_keeps_empty_doc() {
        // Empty docs carry no content to validate; downstream ASR/refetch
        // handles them. Do not treat as a content mismatch.
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        let empty = LyricDocument {
            timing_quality: Default::default(),
            source: "none".into(),
            track_title: track.title.clone(),
            artist: track.artist.clone(),
            synced: false,
            current_line_id: None,
            lines: vec![],
            calibration_offset_ms: 0,
            length_ms: None,
            catalog_id: None,
            chosen_by: 0,
        };
        assert!(
            !matches!(
                cache_serve_decision(&track, &cache_key, &empty),
                CacheServeDecision::Evict { .. }
            ),
            "empty cached docs must not be treated as a content mismatch"
        );
    }

    #[test]
    fn different_video_metadata_mismatch_still_evicts() {
        // Mismatched metadata under a DIFFERENT video id is an ordinary cache
        // mismatch (content_mismatch=false), preserving the original behavior.
        let track = des_fleurs_track();
        let other_key = "title=other|artist=other|video=ZZZdifferent";
        let wrong = doc(
            "Some Other Song",
            "Other Artist",
            &["completely different words here"],
        );
        assert_eq!(
            cache_serve_decision(&track, other_key, &wrong),
            CacheServeDecision::Evict {
                content_mismatch: false
            }
        );
    }

    /// O envenenamento medido ao vivo 2026-09-23: o registro "probe" de 1
    /// linha do LRCLIB ficou persistido sob a chave CERTA (metadados batem —
    /// é por isso que `cached_document_matches_track` não segura) e era
    /// servido primeiro a cada sessão, trancando a tela contra o doc bom.
    /// A mesma régua do `lyrics.discard_bad_prefetch` (recall do título no
    /// texto) tem de vetar o serve.
    #[test]
    fn cache_hit_evicts_degenerate_doc_with_matching_metadata() {
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        let probe = doc("Tove Lo - des fleurs x stromae", "Tove Lo", &["probe"]);
        // Precondição: os metadados batem — sem a trava de conteúdo o doc
        // degenerado seria servido pelo caminho mais rápido.
        assert!(
            super::cached_document_matches_track(&track, &probe),
            "test setup: the poisoned entry's metadata must match"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &probe),
            CacheServeDecision::Evict {
                content_mismatch: true
            },
            "a cached doc whose text has none of the title words must not be served"
        );
    }

    /// Controle positivo: doc bom com os mesmos metadados continua servido
    /// pelo caminho rápido — a trava de conteúdo só dispara sobre degenerados.
    #[test]
    fn cache_hit_still_serves_matching_doc_with_real_content() {
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        let good = doc(
            "Tove Lo - des fleurs x stromae",
            "Tove Lo",
            &["des fleurs pour toi", "encore des fleurs"],
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &good),
            CacheServeDecision::Serve {
                same_video_metadata_diff: false
            }
        );
    }

    #[test]
    fn exact_metadata_match_serves() {
        let track = des_fleurs_track();
        let cache_key = cache::cache_key_for_track(&track);
        // Title/artist tokens overlap the request -> cached_document_matches_track.
        let matched = doc(
            "des fleurs x stromae",
            "Tove Lo",
            &["des fleurs pour toi", "des fleurs encore des fleurs"],
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &matched),
            CacheServeDecision::Serve {
                same_video_metadata_diff: false
            }
        );
    }

    // ── Fix metadata-churn: same-video artist-consistency guard ───────────
    // A track transition can leave the ARTIST lagging on the previous track's
    // value, so lyrics get fetched + cached under the new video id with the
    // wrong artist's content. The doc's track_title echoes the request title
    // (relevance is inflated), so a title-only trust gate serves the wrong
    // song forever. Requiring an artist-consistent doc (unless the lyric text
    // itself vouches via title_recall) evicts only the genuine mismatch.
    fn madonna_track() -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: "Madonna - Bring Your Love".into(),
            artist: "Madonna".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: Some("MadonnaVid01".into()),
            source_url: None,
        }
    }

    #[test]
    fn same_video_hatch_evicts_wrong_artist_doc() {
        // The corrected request is Madonna, but the cached doc was fetched under
        // the lagging previous-track artist ("Tove Lo") — wrong song's lyrics.
        // The cached track_title echoes the Madonna title, so relevance is
        // inflated; only the artist mismatch + low title_recall reveal the bug.
        let track = madonna_track();
        let cache_key = cache::cache_key_for_track(&track);
        assert!(cache_key.contains("MadonnaVid01"));
        let wrong = doc(
            "Bring Your Love",
            "Tove Lo",
            // Wrong song's lyrics: the title word "love" does not appear, so
            // title_recall is low. Relevance is inflated by the echoed title.
            &["des fleurs pour toi", "des fleurs encore des fleurs"],
        );
        // Sanity: under a title-only gate this doc would serve (relevance high),
        // which is exactly the persisting-wrong-lyrics bug.
        let relevance = doc_relevance_score(&track.title, &track.artist, &wrong);
        assert!(
            relevance >= MIN_DOC_RELEVANCE,
            "test setup: echoed title must inflate relevance above the bar (got {relevance:.2})"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &wrong),
            CacheServeDecision::Evict {
                content_mismatch: true
            },
            "a same-video doc fetched under a clearly different artist with no \
             lyric-content proof must be evicted, not served forever"
        );
    }

    // The no-over-evict cases below force the SAME-VIDEO HATCH (garbled cached
    // track_title that fails the exact title/artist match) so they exercise the
    // new artist-consistency guard directly. The cached artist is a *benign*
    // variation of the request artist (collab subset / VEVO / "- Topic"), and the
    // lyric text vouches for the song — both must keep serving, not evict.
    #[test]
    fn same_video_hatch_keeps_subset_artist_variation() {
        // "Madonna" vs "Madonna, Sabrina Carpenter" — a benign collab subset.
        let track = madonna_track();
        let cache_key = cache::cache_key_for_track(&track);
        let correct = doc(
            "garbled stale title",
            "Madonna, Sabrina Carpenter",
            &["bring your love to me", "bring your love"],
        );
        assert!(
            !super::cached_document_matches_track(&track, &correct),
            "test setup: garbled metadata must take the same-video hatch"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &correct),
            CacheServeDecision::Serve {
                same_video_metadata_diff: true
            },
            "a collab-superset artist must be tolerated, not over-evicted"
        );
    }

    #[test]
    fn same_video_hatch_keeps_vevo_artist_variation() {
        // "Madonna" vs polluted channel "MadonnaVEVO" — same artist after
        // normalization. Must NOT over-evict.
        let track = madonna_track();
        let cache_key = cache::cache_key_for_track(&track);
        let correct = doc(
            "garbled stale title",
            "MadonnaVEVO",
            &["bring your love to me", "bring your love"],
        );
        assert!(
            !super::cached_document_matches_track(&track, &correct),
            "test setup: garbled metadata must take the same-video hatch"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &correct),
            CacheServeDecision::Serve {
                same_video_metadata_diff: true
            },
            "a VEVO-suffixed channel artist normalizes to the same artist — keep"
        );
    }

    #[test]
    fn same_video_hatch_keeps_topic_artist_variation() {
        // "Madonna" vs "Madonna - Topic" — YouTube Music topic channel. Keep.
        let track = madonna_track();
        let cache_key = cache::cache_key_for_track(&track);
        let correct = doc(
            "garbled stale title",
            "Madonna - Topic",
            &["bring your love to me", "bring your love"],
        );
        assert!(
            !super::cached_document_matches_track(&track, &correct),
            "test setup: garbled metadata must take the same-video hatch"
        );
        assert_eq!(
            cache_serve_decision(&track, &cache_key, &correct),
            CacheServeDecision::Serve {
                same_video_metadata_diff: true
            },
            "a '- Topic' channel artist normalizes to the same artist — keep"
        );
    }

    // Concurrent-fetch path (not just prefetch/cache) must apply the same artist
    // guard: synthetic scenario2 (2026-08-02) discarded Des Fleurs≠Madonna on
    // prefetch then re-served Madonna via concurrent only-lrclib select.
    #[test]
    fn concurrent_path_discards_wrong_artist_same_title() {
        let track = LyricsTrackRequest {
            title: "Bring Your Love".into(),
            artist: "Des Fleurs".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: Some(210_000),
            video_id: Some("SYNWRONG001".into()),
            source_url: None,
        };
        let madonna = doc(
            "Bring Your Love",
            "Madonna",
            &[
                "bring your love to me",
                "i want your love",
                "bring your love tonight",
            ],
        );
        // Title echo inflates relevance — relevance alone would keep the doc.
        let relevance = doc_relevance_score(&track.title, &track.artist, &madonna);
        assert!(
            relevance >= MIN_DOC_RELEVANCE,
            "test setup: title overlap must clear relevance (got {relevance:.2})"
        );
        assert!(
            document_has_clear_artist_mismatch(&track, &madonna, None),
            "Des Fleurs request must not accept Madonna lyrics for the same title"
        );
    }

    #[test]
    fn concurrent_path_keeps_collab_artist_superset() {
        let track = madonna_track();
        let collab = doc(
            "Bring Your Love",
            "Madonna, Sabrina Carpenter",
            &["bring your love to me", "bring your love"],
        );
        assert!(
            !document_has_clear_artist_mismatch(&track, &collab, None),
            "collab superset artist is consistent — do not discard"
        );
    }

    #[test]
    fn concurrent_path_title_vouches_tolerates_lagging_artist() {
        // Request artist still on previous track; title carries the real artist.
        let track = LyricsTrackRequest {
            title: "RAYE - Click Clack Symphony".into(),
            artist: "Adela".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: None,
            video_id: Some("rayeVid".into()),
            source_url: None,
        };
        let correct = doc(
            "Click Clack Symphony",
            "RAYE",
            &["click clack symphony", "click clack"],
        );
        assert!(
            !document_has_clear_artist_mismatch(&track, &correct, None),
            "title containing doc artist must vouch (lagging mediaSession artist)"
        );
    }
}

#[cfg(test)]
mod lrclib_content_recall_bypass {
    use super::*;
    use crate::types::{LyricDocument, LyricLine, LyricsTrackRequest};

    fn honeybee_track() -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: "honeybee".to_string(),
            artist: "Olivia Rodrigo".to_string(),
            featured_artists: vec![],
            album: None,
            duration_ms: Some(223_000),
            video_id: Some("OrNTGMmSpz0".to_string()),
            source_url: None,
        }
    }

    fn doc(lines: &[&str]) -> LyricDocument {
        LyricDocument {
            timing_quality: Default::default(),
            source: "lrclib".to_string(),
            track_title: "honeybee".to_string(),
            artist: "Olivia Rodrigo".to_string(),
            synced: true,
            current_line_id: None,
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, t)| LyricLine {
                    id: format!("l{i}"),
                    text: (*t).to_string(),
                    timestamp_ms: Some((i as u64) * 3_000),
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
    fn exact_lrclib_match_survives_when_title_not_sung() {
        let track = honeybee_track();
        // The real "honeybee" lyrics never contain the word "honeybee".
        let document = doc(&[
            "sweet like the morning sun",
            "buzzing around my head",
            "you make my heart hum",
        ]);

        // Precondition: the raw recall gate WOULD discard this correct doc.
        assert!(
            crate::types::song_title_recall("honeybee", "", &document) < 0.5,
            "title not sung => raw recall below the 0.5 gate"
        );

        // A SEARCH/fuzzy match must still be subject to the gate (wrong-song guard).
        assert!(
            lrclib_doc_fails_content_recall(&track, &document, false),
            "non-exact match must still clear the recall gate"
        );

        // An EXACT /api/get match is authoritative => must NOT be discarded.
        assert!(
            !lrclib_doc_fails_content_recall(&track, &document, true),
            "exact LRCLIB match must bypass the recall gate for a title-not-sung song"
        );
    }

    #[test]
    fn title_sung_passes_even_when_fuzzy() {
        let track = honeybee_track();
        let document = doc(&["you are my honeybee", "honeybee honeybee"]);
        assert!(
            !lrclib_doc_fails_content_recall(&track, &document, false),
            "a fuzzy match whose lyrics DO contain the title must pass"
        );
    }
}


#[cfg(test)]
mod resolver_tests {
    use super::*;
    use crate::lyrics::provider::{LyricsProvider, ProviderError, ProviderHit};
    use crate::lyrics::resolve::{ResolutionOrigin, Resolver};
    use async_trait::async_trait;
    use std::sync::Arc;
    use std::time::Duration;

    struct StaticProvider(&'static str, Option<ProviderHit>);
    #[async_trait]
    impl LyricsProvider for StaticProvider {
        fn name(&self) -> &'static str { self.0 }
        async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
            Ok(self.1.clone())
        }
    }

    fn by_the_rule(document: LyricDocument) -> LyricDocument {
        LyricDocument { chosen_by: crate::lyrics::wording::RULE, ..document }
    }

    struct HangingProvider;
    #[async_trait]
    impl LyricsProvider for HangingProvider {
        fn name(&self) -> &'static str { "hanging" }
        async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
            std::future::pending().await
        }
    }

    struct FailingProvider;
    #[async_trait]
    impl LyricsProvider for FailingProvider {
        fn name(&self) -> &'static str { "failing" }
        async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
            Err(ProviderError::Http("connection refused".into()))
        }
    }

    struct PanickingProvider;
    #[async_trait]
    impl LyricsProvider for PanickingProvider {
        fn name(&self) -> &'static str { "panicking" }
        async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
            panic!("provider must not be called when the cache serves")
        }
    }

    fn request() -> LyricsTrackRequest {
        LyricsTrackRequest { title: "the cure".into(), artist: "Olivia Rodrigo".into(), featured_artists: vec![], album: None, duration_ms: Some(214_000), video_id: None, source_url: None }
    }

    fn hit(source: &str) -> Option<ProviderHit> {
        let texts = ["all the pretty girls in the foreground of my mind", "i thought i found the cure this time", "my head is full of poison", "it will never be the cure"];
        Some(ProviderHit {
            document: LyricDocument {
                source: source.into(),
                track_title: "the cure".into(),
                artist: "Olivia Rodrigo".into(),
                synced: true,
                lines: texts.iter().enumerate().map(|(i, t)| LyricLine { id: format!("l{i}"), text: (*t).into(), timestamp_ms: Some(10_000 + i as u64 * 4_000), is_instrumental: false, words: vec![] }).collect(),
                ..Default::default()
            },
            exact: source == "lrclib",
            ..Default::default()
        })
    }

    fn resolver(lrclib: impl LyricsProvider + 'static, netease: impl LyricsProvider + 'static) -> (Resolver, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        (Resolver::new(Arc::new(lrclib), Arc::new(netease), cache), dir)
    }

    #[tokio::test(start_paused = true)]
    async fn resolve_returns_not_found_when_every_provider_is_empty() {
        let (r, _dir) = resolver(StaticProvider("lrclib", None), StaticProvider("netease", None));
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::NotFound);
        assert!(out.document.is_none());
        assert!(out.elapsed_ms < 3500);
        assert!(!out.provider_failed, "both sources answered: a real miss");
    }

    #[tokio::test(start_paused = true)]
    async fn resolve_flags_a_provider_failure() {
        let (r, _dir) = resolver(FailingProvider, StaticProvider("netease", None));
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::NotFound);
        assert!(out.provider_failed);

        let (r, _dir) = resolver(HangingProvider, StaticProvider("netease", None));
        assert!(r.resolve(&request()).await.provider_failed, "over budget counts as a failure");

        let (r, _dir) = resolver(FailingProvider, StaticProvider("netease", hit("netease")));
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::NetEase);
        assert!(!out.provider_failed, "found lyrics: nothing to retry");
    }

    #[tokio::test(start_paused = true)]
    async fn resolve_respects_budget_when_provider_hangs() {
        let (r, _dir) = resolver(StaticProvider("lrclib", hit("lrclib")), HangingProvider);
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::Lrclib);
        assert!(out.elapsed_ms < 3000, "elapsed {}", out.elapsed_ms);

        let (r, _dir) = resolver(HangingProvider, HangingProvider);
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::NotFound);
        assert!(out.elapsed_ms < 3500, "elapsed {}", out.elapsed_ms);
    }

    /// Answers after `.1`, and counts what it was asked.
    struct After(Option<ProviderHit>, Duration, Arc<std::sync::atomic::AtomicUsize>);
    #[async_trait]
    impl LyricsProvider for After {
        fn name(&self) -> &'static str { "ytm" }
        async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
            self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(self.1).await;
            Ok(self.0.clone())
        }
    }

    /// YouTube Music's lyrics of a video, which never say its title.
    fn from_ytm() -> Option<ProviderHit> {
        let lines = (0..4).map(|i| LyricLine { id: format!("l{i}"), text: format!("invented line {i}"), timestamp_ms: None, is_instrumental: false, words: vec![] }).collect();
        Some(ProviderHit { document: LyricDocument { source: "ytm".into(), track_title: "the cure".into(), artist: "Olivia Rodrigo".into(), lines, ..Default::default() }, exact: true, ..Default::default() })
    }

    /// What the resolver answers for a video, with this YouTube Music, and how many times it was asked.
    async fn with_ytm(lrclib: impl LyricsProvider + 'static, netease: impl LyricsProvider + 'static, ytm: (Option<ProviderHit>, u64), video_id: Option<&str>) -> (crate::lyrics::Resolution, usize) {
        let dir = tempfile::tempdir().unwrap();
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let ytm = After(ytm.0, Duration::from_millis(ytm.1), asked.clone());
        let r = Resolver::with_ytm(Arc::new(lrclib), Arc::new(netease), crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf()), Some(Arc::new(ytm)));
        let out = r.resolve(&LyricsTrackRequest { video_id: video_id.map(String::from), ..request() }).await;
        (out, asked.load(std::sync::atomic::Ordering::SeqCst))
    }

    #[tokio::test(start_paused = true)]
    async fn ytm_runs_in_parallel_and_only_wins_alone() {
        let none = || After(None, Duration::from_millis(1_000), Default::default());
        let (out, asked) = with_ytm(none(), none(), (from_ytm(), 1_500), Some("lineaTest01")).await;
        assert_eq!((out.origin, asked, out.elapsed_ms), (ResolutionOrigin::Ytm, 1, 1_500), "asked with the others, not after them");
        let (out, _) = with_ytm(none(), none(), (from_ytm(), 100), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::Ytm, 1_000), "theirs may still come");
        for (lrclib, netease, origin) in [(hit("lrclib"), None, ResolutionOrigin::Lrclib), (None, hit("netease"), ResolutionOrigin::NetEase)] {
            let (out, _) = with_ytm(StaticProvider("lrclib", lrclib), StaticProvider("netease", netease), (from_ytm(), 0), Some("lineaTest01")).await;
            assert_eq!(out.origin, origin);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_ytm_never_holds_the_lyrics_of_the_others() {
        let (out, _) = with_ytm(StaticProvider("lrclib", hit("lrclib")), StaticProvider("netease", None), (from_ytm(), 2_000), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::Lrclib, 0));
        let (out, _) = with_ytm(HangingProvider, HangingProvider, (from_ytm(), 60_000), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::NotFound, 2_800), "and all of them have one budget");
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_video_id_ytm_is_not_asked() {
        let (out, asked) = with_ytm(StaticProvider("lrclib", None), StaticProvider("netease", None), (from_ytm(), 0), None).await;
        assert_eq!((out.origin, asked), (ResolutionOrigin::NotFound, 0));
    }

    /// LRCLIB has it, and nothing is sung in it: what the video's page shows is of its sung version.
    #[tokio::test(start_paused = true)]
    async fn an_instrumental_never_gets_youtube_musics_words() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let silent = Some(ProviderHit { exact: true, instrumental: true, ..Default::default() });
        for (lrclib_ms, ytm_ms) in [(100, 0), (0, 100)] {
            let dir = tempfile::tempdir().unwrap();
            let after = |hit, ms| Arc::new(After(hit, Duration::from_millis(ms), Default::default()));
            let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
            let r = Resolver::with_ytm(after(silent.clone(), lrclib_ms), Arc::new(StaticProvider("netease", None)), cache, Some(after(from_ytm(), ytm_ms)));
            let foreseen = AtomicBool::new(false);
            let out = r.resolve_foreseen(&LyricsTrackRequest { video_id: Some("lineaTest01".into()), ..request() }, || foreseen.store(true, Ordering::SeqCst), |_| Box::pin(async {})).await;
            assert_eq!((out.document, out.origin, out.provider_failed), (None, ResolutionOrigin::NotFound, false));
            assert!(!foreseen.load(Ordering::SeqCst), "no lyrics were promised");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_ytm_failure_never_retries() {
        let dir = tempfile::tempdir().unwrap();
        for ytm in [Arc::new(FailingProvider) as Arc<dyn LyricsProvider>, Arc::new(HangingProvider)] {
            let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
            let r = Resolver::with_ytm(Arc::new(StaticProvider("lrclib", None)), Arc::new(StaticProvider("netease", None)), cache, Some(ytm));
            let out = r.resolve(&LyricsTrackRequest { video_id: Some("lineaTest01".into()), ..request() }).await;
            assert_eq!((out.origin, out.provider_failed), (ResolutionOrigin::NotFound, false));
        }
    }

    /// "It failed" is not "it has none": YouTube Music's, which have no times, are shown, and the others asked again.
    #[tokio::test(start_paused = true)]
    async fn ytm_lyrics_while_another_source_fails_are_shown_and_it_is_asked_again() {
        let none = || StaticProvider("other", None);
        let (out, _) = with_ytm(FailingProvider, none(), (from_ytm(), 0), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.provider_failed), (ResolutionOrigin::Ytm, true));
        let (out, _) = with_ytm(none(), HangingProvider, (from_ytm(), 0), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.provider_failed, out.elapsed_ms), (ResolutionOrigin::Ytm, true, 2_800));
        let (out, _) = with_ytm(none(), none(), (from_ytm(), 0), Some("lineaTest01")).await;
        assert_eq!((out.origin, out.provider_failed), (ResolutionOrigin::Ytm, false), "both say it has none");
    }

    /// Neither the title's words nor another song's name are looked for in them: they are the video's own.
    #[tokio::test(start_paused = true)]
    async fn ytm_skips_the_title_recall_and_is_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let cache = || crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        let track = LyricsTrackRequest { video_id: Some("lineaTest01".into()), ..request() };
        let r = Resolver::with_ytm(Arc::new(StaticProvider("lrclib", None)), Arc::new(StaticProvider("netease", None)), cache(), Some(Arc::new(StaticProvider("ytm", from_ytm()))));
        assert_eq!(r.resolve(&track).await.document, from_ytm().map(|hit| hit.document));
        assert_eq!(cache().get(&track), None);
    }

    #[tokio::test(start_paused = true)]
    async fn resolve_serves_cache_without_calling_providers() {
        let dir = tempfile::tempdir().unwrap();
        let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        cache.put(&request(), &by_the_rule(hit("lrclib").unwrap().document)).unwrap();
        let r = Resolver::new(Arc::new(PanickingProvider), Arc::new(PanickingProvider), cache);
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::Cache);
    }

    /// "Exhibitionism" (2026-12-24): LRCLIB's exact match, whose text never says the title, was thrown out of the cache each
    /// time its song came back.
    #[tokio::test(start_paused = true)]
    async fn lyrics_that_never_sing_their_title_are_served_from_the_cache() {
        let mut found = hit("lrclib").unwrap();
        for (i, line) in found.document.lines.iter_mut().enumerate() {
            line.text = format!("another verse {i}");
        }
        let (r, dir) = resolver(StaticProvider("lrclib", Some(found.clone())), StaticProvider("netease", None));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::Lrclib);
        let r = Resolver::new(Arc::new(PanickingProvider), Arc::new(PanickingProvider), crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf()));
        let again = r.resolve(&request()).await;
        assert_eq!((again.origin, again.document), (ResolutionOrigin::Cache, Some(by_the_rule(found.document))));
    }

    /// A minute without a word is a solo, not other lyrics: it does not send the song to the network each time it comes back.
    #[tokio::test(start_paused = true)]
    async fn a_song_with_a_long_solo_is_served_from_the_cache() {
        let mut found = hit("lrclib").unwrap();
        for line in &mut found.document.lines[2..] {
            line.timestamp_ms = line.timestamp_ms.map(|at| at + 60_000);
        }
        let (r, dir) = resolver(StaticProvider("lrclib", Some(found.clone())), StaticProvider("netease", None));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::Lrclib);
        let r = Resolver::new(Arc::new(PanickingProvider), Arc::new(PanickingProvider), crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf()));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::Cache);
    }

    const SHARED: &str = "all the pretty girls in the foreground of my mind and the long way home at night with nobody near";
    const HEARD: &str = "bush salon chocolate pound soap contort";
    const SUNG: &str = "laundromat roulette melt pushbutton called crunch";

    /// `source`'s text of the song, under its names.
    fn worded(source: &str, lines: &[&str]) -> ProviderHit {
        let mut found = ProviderHit { exact: true, ..hit(source).unwrap() };
        for (i, line) in found.document.lines.iter_mut().enumerate() {
            line.text = lines.get(i).copied().unwrap_or("it will never be the cure").into();
        }
        found
    }

    fn sung(out: &crate::lyrics::Resolution) -> bool {
        out.document.as_ref().unwrap().text().contains("laundromat")
    }

    /// What was kept before the rule is looked for again, once: a text written wrong goes, and nothing good is lost to a source that
    /// does not answer, or that has the song no more.
    #[tokio::test(start_paused = true)]
    async fn what_an_older_rule_kept_is_looked_for_again_once() {
        let (heard, right) = (worded("lrclib", &[SHARED, HEARD]), worded("lrclib", &[SHARED, SUNG]));
        let both = || StaticProvider("lrclib", Some(ProviderHit { others: vec![right.clone()], ..heard.clone() }));
        let kept = || {
            let dir = tempfile::tempdir().unwrap();
            let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
            cache.put(&request(), &heard.document).unwrap();
            (cache, dir)
        };
        let again = |cache: &crate::lyrics::cache::LyricsCache| Resolver::new(Arc::new(PanickingProvider), Arc::new(PanickingProvider), cache.clone());

        let (cache, _dir) = kept();
        let out = Resolver::new(Arc::new(both()), Arc::new(StaticProvider("netease", Some(worded("netease", &[SHARED, SUNG])))), cache.clone()).resolve(&request()).await;
        assert_eq!((out.origin, sung(&out)), (ResolutionOrigin::Lrclib, true));
        let out = again(&cache).resolve(&request()).await;
        assert_eq!((out.origin, sung(&out)), (ResolutionOrigin::Cache, true), "and only once");

        // Nobody answers: what was kept, and it is asked for again the next time.
        let (cache, _dir) = kept();
        let out = Resolver::new(Arc::new(FailingProvider), Arc::new(FailingProvider), cache.clone()).resolve(&request()).await;
        assert_eq!((out.origin, out.document, out.provider_failed), (ResolutionOrigin::Cache, Some(heard.document.clone()), false));
        assert_eq!(cache.get(&request()).unwrap().chosen_by, 0);

        // They have it no more: what was kept stays, for good.
        let out = Resolver::new(Arc::new(StaticProvider("lrclib", None)), Arc::new(StaticProvider("netease", None)), cache.clone()).resolve(&request()).await;
        assert_eq!(out.document.as_ref(), Some(&heard.document));
        assert_eq!(again(&cache).resolve(&request()).await.document, Some(by_the_rule(heard.document.clone())));
    }

    /// NetEase's own text, where LRCLIB has only the one written wrong: YouTube Music's says so, and it is waited for only then.
    #[tokio::test(start_paused = true)]
    async fn youtube_musics_text_tells_which_is_written_right() {
        let resolve = |ytm: Option<ProviderHit>, after_ms: u64, netease: ProviderHit| async move {
            with_ytm(StaticProvider("lrclib", Some(worded("lrclib", &[SHARED, HEARD]))), StaticProvider("netease", Some(netease)), (ytm, after_ms), Some("lineaTest01")).await.0
        };
        let other = || worded("netease", &[SHARED, SUNG]);
        let out = resolve(Some(worded("ytm", &[SHARED, SUNG])), 900, other()).await;
        assert_eq!((out.origin, sung(&out), out.elapsed_ms), (ResolutionOrigin::NetEase, true, 900));
        let out = resolve(Some(worded("ytm", &[SHARED, HEARD])), 900, other()).await;
        assert_eq!((out.origin, sung(&out)), (ResolutionOrigin::Lrclib, false));
        // One that never comes holds nothing past what is left of the three seconds; one text needs nobody.
        let out = resolve(None, 60_000, other()).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::Lrclib, 2_300));
        let out = resolve(None, 60_000, worded("netease", &[SHARED, HEARD])).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::Lrclib, 0));
    }

    /// The times choose between two records of one text. NetEase's do not put a text written wrong in the place of LRCLIB's: the
    /// captions or the audio give the times, and nothing puts a text right.
    #[tokio::test(start_paused = true)]
    async fn a_text_written_wrong_does_not_win_by_its_times() {
        let of = |source: &str, line: &str, seconds: u64| {
            let mut found = worded(source, &[SHARED, line]);
            found.document.length_ms = Some(seconds * 1000);
            found
        };
        let resolve = |lrclib: ProviderHit, netease: ProviderHit, ytm: Option<ProviderHit>, after_ms: u64| async move {
            with_ytm(StaticProvider("lrclib", Some(lrclib)), StaticProvider("netease", Some(netease)), (ytm, after_ms), Some("lineaTest01")).await.0
        };
        // What plays is 214 s long.
        for ytm in [SUNG, HEARD] {
            let says = || Some(worded("ytm", &[SHARED, ytm]));
            let out = resolve(of("lrclib", SUNG, 190), of("netease", HEARD, 214), says(), 900).await;
            assert_eq!((sung(&out), out.elapsed_ms), (ytm == SUNG, 900), "{ytm}");
        }
        // Of two written right, the one with the times.
        let both = ProviderHit { others: vec![of("lrclib", SUNG, 190), of("lrclib", &format!("{SUNG} oh"), 214)], ..of("lrclib", HEARD, 214) };
        let out = resolve(both, of("netease", HEARD, 214), Some(worded("ytm", &[SHARED, SUNG])), 0).await;
        assert_eq!((sung(&out), out.document.unwrap().length_ms), (true, Some(214_000)));
        // "I AM" (2026-12-27): "stage" and "스테이지" are a dispute too, so the other texts do not take the place of one that has the times.
        let plain = |mut found: ProviderHit| {
            found.document = found.document.untimed();
            found
        };
        for other in [of("lrclib", SUNG, 190), plain(of("lrclib", SUNG, 214))] {
            let out = resolve(ProviderHit { others: vec![other], ..of("lrclib", HEARD, 214) }, of("netease", SUNG, 190), Some(worded("ytm", &[SHARED, SUNG])), 0).await;
            assert_eq!((sung(&out), out.document.unwrap().synced), (false, true));
        }
        // Nobody says which, or not in time: the times choose, as between two records of one text, which wait for nobody.
        let out = resolve(of("lrclib", SUNG, 190), of("netease", HEARD, 214), None, 60_000).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::NetEase, 2_300));
        let out = resolve(of("lrclib", SUNG, 190), of("netease", SUNG, 214), None, 60_000).await;
        assert_eq!((out.origin, out.elapsed_ms), (ResolutionOrigin::NetEase, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn only_lrclib_results_are_cached() {
        let (r, dir) = resolver(StaticProvider("lrclib", None), StaticProvider("netease", hit("netease")));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::NetEase);
        let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        assert_eq!(cache.get(&request()), None);

        let (r, dir) = resolver(StaticProvider("lrclib", hit("lrclib")), StaticProvider("netease", None));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::Lrclib);
        let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        assert!(cache.get(&request()).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn lyrics_are_foreseen_as_soon_as_lrclib_has_them() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let foreseen_at = |r: Resolver| async move {
            let (start, at) = (tokio::time::Instant::now(), AtomicU64::new(u64::MAX));
            let out = r.resolve_foreseen(&request(), || at.store(start.elapsed().as_millis() as u64, Ordering::SeqCst), |_| Box::pin(async {})).await;
            (at.load(Ordering::SeqCst), out)
        };
        // NetEase never answers, and might know the text better: the result waits for its budget, the word that there are lyrics does not.
        let another = ProviderHit { others: other_lyrics("lrclib", 4, false, true).into_iter().collect(), ..hit("lrclib").unwrap() };
        let (r, _dir) = resolver(StaticProvider("lrclib", Some(another)), HangingProvider);
        let (at, out) = foreseen_at(r).await;
        assert_eq!((at, out.origin), (0, ResolutionOrigin::Lrclib));
        assert!(out.elapsed_ms > 2_000);
        // Another artist's lyrics are not the track's, and NetEase's alone are only known with the result.
        let mut other = hit("lrclib");
        other.as_mut().unwrap().document.artist = "The Prodigy".into();
        for lrclib in [None, other] {
            let (r, _dir) = resolver(StaticProvider("lrclib", lrclib), StaticProvider("netease", hit("netease")));
            let (at, out) = foreseen_at(r).await;
            assert_eq!((at, out.origin), (u64::MAX, ResolutionOrigin::NetEase));
        }
    }

    /// What a lookup gives, with its time; and the text shown before it, if any, with its own.
    type Told = ((Option<LyricDocument>, u64), Option<(Option<LyricDocument>, u64)>);

    /// With NetEase's after `netease_ms` and, where the video is known, YouTube Music's after `ytm.1`. And what is kept.
    async fn told(lrclib: ProviderHit, netease: Option<ProviderHit>, netease_ms: u64, ytm: Option<(Option<ProviderHit>, u64)>) -> (Told, Option<LyricDocument>) {
        let dir = tempfile::tempdir().unwrap();
        let after = |hit, ms| Arc::new(After(hit, Duration::from_millis(ms), Default::default())) as Arc<dyn LyricsProvider>;
        let track = LyricsTrackRequest { video_id: ytm.as_ref().map(|_| "lineaTest01".into()), ..request() };
        let cache = crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf());
        let r = Resolver::with_ytm(after(Some(lrclib), 0), after(netease, netease_ms), cache.clone(), ytm.map(|(hit, ms)| after(hit, ms)));
        let shown = std::sync::Mutex::new(None);
        let text = |out: crate::lyrics::Resolution| {
            *shown.lock().unwrap() = Some((out.document, out.elapsed_ms));
            Box::pin(async {}) as _
        };
        let out = r.resolve_foreseen(&track, || {}, text).await;
        let shown = shown.lock().unwrap().take();
        (((out.document, out.elapsed_ms), shown), cache.get(&track))
    }

    /// The first lyrics after the app opened came in 3 s, all of them NetEase's (2026-12-29).
    #[tokio::test(start_paused = true)]
    async fn lyrics_nobody_may_change_wait_for_nobody() {
        let alone = hit("lrclib").unwrap();
        for (netease, ytm) in [(hit("netease"), None), (None, None), (None, Some((None, 0))), (hit("netease"), Some((Some(worded("ytm", &[&alone.document.lines[0].text, &alone.document.lines[1].text, &alone.document.lines[2].text])), 0)))] {
            let (((document, ms), shown), kept) = told(alone.clone(), netease, 2_000, ytm).await;
            assert_eq!((document.as_ref(), ms, shown), (Some(&by_the_rule(alone.document.clone())), 0, None));
            assert_eq!(kept, document, "for good");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn lyrics_with_another_text_somewhere_wait_for_netease() {
        let own = || hit("lrclib").unwrap();
        let with = |change: &dyn Fn(&mut ProviderHit)| {
            let mut changed = own();
            change(&mut changed);
            changed
        };
        let verses = |texts: [&str; 4]| with(&|hit| hit.document.lines.iter_mut().zip(texts).for_each(|(line, text)| line.text = text.into()));
        let cases = [
            ("names that only resemble", with(&|hit| hit.exact = false)),
            ("somebody else beside the artist", with(&|hit| hit.document.artist = "Olivia Rodrigo, Ana Luz".into())),
            ("a question with no answer", with(&|hit| hit.unanswered = true)),
            ("another text", with(&|hit| hit.others = other_lyrics("lrclib", 4, true, true).into_iter().collect())),
            ("a text that disputes it", ProviderHit { others: vec![worded("lrclib", &[SHARED, SUNG])], ..worded("lrclib", &[SHARED, HEARD]) }),
            ("its title is not sung", verses(["all pretty girls in a foreground of my mind", "i thought i found it this time", "my head is full of poison", "it will never be"])),
            ("how it reads", verses(["nanika ga tarite nai nichijou ni", "flash mitai na kimi datta the cure", "imada ni mada me ga itai kurai", "wasurerarenai yo kimi no koto the cure"])),
        ];
        for (name, lrclib) in cases {
            let (((document, ms), shown), _) = told(lrclib, None, 1_000, None).await;
            assert_eq!((document.is_some(), ms, shown), (true, 1_000, None), "{name}");
        }
        // The text of the very video is another, or did not come: it may side with NetEase's.
        for (ytm, name) in [(Some((Some(worded("ytm", &[SHARED, SUNG])), 0)), "against it"), (Some((None, 60_000)), "not heard yet")] {
            let (((_, ms), shown), _) = told(worded("lrclib", &[SHARED, HEARD]), None, 1_000, ytm).await;
            assert_eq!((ms, shown), (1_000, None), "{name}");
        }
    }

    /// The lyrics of the song under its clip: they can be read, and which line is lit comes after.
    #[tokio::test(start_paused = true)]
    async fn a_text_with_the_times_of_another_recording_is_shown_before_its_times_are_known() {
        let of = |source: &str, lines: &[&str], length_ms| {
            let mut found = worded(source, lines);
            found.document.length_ms = Some(length_ms);
            found
        };
        let (song, own_ms) = (of("lrclib", &[SHARED, HEARD], 190_000), 214_000);
        for (name, netease, takes_its_place) in [
            ("the times of what plays", Some(of("netease", &[&SHARED.to_uppercase(), HEARD], own_ms)), true),
            ("a text with other words", Some(of("netease", &[SHARED, SUNG], own_ms)), false),
            ("those of another recording too", Some(of("netease", &[SHARED, SUNG], 230_000)), false),
            ("another text", other_lyrics("netease", 9, true, true).map(|mut other| { other.document.length_ms = Some(own_ms); other }), false),
            ("nothing", None, false),
        ] {
            let ((last, shown), _) = told(song.clone(), netease.clone(), 1_000, None).await;
            assert_eq!(shown, Some((Some(song.document.clone()), 0)), "{name}");
            let expected = if takes_its_place { netease.unwrap().document } else { by_the_rule(song.document.clone()) };
            assert_eq!(last, (Some(expected), 1_000), "{name}");
        }
    }

    /// `hit`, with other lyrics: `lines` of them, which say the title or not.
    fn other_lyrics(source: &str, lines: usize, says_the_title: bool, exact: bool) -> Option<ProviderHit> {
        let mut other = hit(source).unwrap();
        other.exact = exact;
        other.document.lines = (0..lines)
            .map(|i| LyricLine { id: format!("o{i}"), text: (if says_the_title { "the cure again" } else { "nothing alike here" }).into(), timestamp_ms: Some(10_000 + i as u64 * 4_000), is_instrumental: false, words: vec![] })
            .collect();
        Some(other)
    }

    #[tokio::test(start_paused = true)]
    async fn lyrics_that_are_not_the_tracks_never_win_the_choice() {
        use std::sync::atomic::{AtomicBool, Ordering};
        // NetEase's are longer and tell of another song: they won the choice, and were dropped after it.
        let foreseen = AtomicBool::new(false);
        let (r, _dir) = resolver(StaticProvider("lrclib", hit("lrclib")), StaticProvider("netease", other_lyrics("netease", 9, false, false)));
        let out = r.resolve_foreseen(&request(), || foreseen.store(true, Ordering::SeqCst), |_| Box::pin(async {})).await;
        assert_eq!(out.origin, ResolutionOrigin::Lrclib);
        assert!(foreseen.load(Ordering::SeqCst), "foreseen, and there");
        // The other way round: LRCLIB's are a guess of a search, and NetEase has the track's.
        let (r, _dir) = resolver(StaticProvider("lrclib", other_lyrics("lrclib", 9, false, false)), StaticProvider("netease", hit("netease")));
        assert_eq!(r.resolve(&request()).await.origin, ResolutionOrigin::NetEase);
        // Two texts that may both be the track's: the one of the title and the artist asked for, however long the other is; and the
        // more complete of two as good.
        for (exact, netease_exact, longer, origin) in [
            (true, false, 9, ResolutionOrigin::Lrclib),
            (true, true, 9, ResolutionOrigin::NetEase),
            (true, true, 3, ResolutionOrigin::Lrclib),
        ] {
            let (r, _dir) = resolver(StaticProvider("lrclib", other_lyrics("lrclib", 4, false, exact)), StaticProvider("netease", other_lyrics("netease", longer, true, netease_exact)));
            assert_eq!(r.resolve(&request()).await.origin, origin, "{exact} {netease_exact} {longer}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn of_one_text_the_one_with_the_times_of_what_plays_wins() {
        let of_length = |source: &str, length_ms, exact| {
            let mut hit = hit(source).unwrap();
            hit.document.length_ms = length_ms;
            hit.exact = exact;
            Some(hit)
        };
        // The track is of 214 s.
        for (lrclib, netease, exact, origin) in [
            (Some(214_000), Some(214_000), true, ResolutionOrigin::Lrclib),
            (Some(198_000), Some(215_000), true, ResolutionOrigin::NetEase),
            (Some(198_000), Some(215_000), false, ResolutionOrigin::Lrclib), // it only resembles the track
            (Some(198_000), Some(240_000), true, ResolutionOrigin::Lrclib),
            (None, Some(214_000), true, ResolutionOrigin::Lrclib),
            (Some(198_000), None, true, ResolutionOrigin::Lrclib), // nobody says whose its times are
        ] {
            let (r, _dir) = resolver(StaticProvider("lrclib", of_length("lrclib", lrclib, true)), StaticProvider("netease", of_length("netease", netease, exact)));
            assert_eq!(r.resolve(&request()).await.origin, origin, "{lrclib:?} {netease:?} {exact}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn budget_is_configurable_for_tests() {
        let (r, _dir) = resolver(HangingProvider, StaticProvider("netease", hit("netease")));
        let r = r.with_budget(Duration::from_millis(100));
        let out = r.resolve(&request()).await;
        assert_eq!(out.origin, ResolutionOrigin::NetEase);
        assert!(out.elapsed_ms < 200);
    }

    #[test]
    #[ignore = "network: hits the real LRCLIB/NetEase"]
    fn resolve_real_track_smoke() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let r = Resolver::new(
            Arc::new(crate::lyrics::provider::LrclibProvider::default()),
            Arc::new(crate::lyrics::provider::NetEaseProvider::default()),
            crate::lyrics::cache::LyricsCache::open(dir.path().to_path_buf()),
        );
        let out = rt.block_on(r.resolve(&request()));
        assert!(matches!(out.origin, ResolutionOrigin::Lrclib | ResolutionOrigin::NetEase), "{:?}", out.origin);
        assert!(out.elapsed_ms < 3000, "elapsed {}", out.elapsed_ms);
    }
}
