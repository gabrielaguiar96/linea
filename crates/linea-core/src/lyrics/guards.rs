// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 59-63, 84-136, 852-870, 2887-3074)
//! Content guards shared by the resolver: cross-validation overlap, wrong-track and
//! artist-mismatch checks, title recall, and the serve-or-evict decision for cached docs.
use std::collections::HashSet;

use crate::types::*;

/// Minimum `doc_relevance_score` a fetched/cached document must clear to be
/// trusted for the requested track. The main resolve path already gates every
/// provider result with this bar; prefetch and the same-video cache hatch share
/// it so a wrong song can't sneak through an ungated path.
pub(crate) const MIN_DOC_RELEVANCE: f64 = 0.15;

/// Compute text overlap between two lyric documents.
/// Returns a value between 0.0 (no overlap) and 1.0 (identical text).
/// Used for cross-validation between Netease and LRCLIB sources.
pub(crate) fn lyrics_text_overlap_score(left: &LyricDocument, right: &LyricDocument) -> f64 {
    let left_text: String = left
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let right_text: String = right
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let left_tokens: HashSet<String> = normalized_tokens(&left_text).into_iter().collect();
    let right_tokens: HashSet<String> = normalized_tokens(&right_text).into_iter().collect();

    if left_tokens.is_empty() || right_tokens.is_empty() {
        return 0.0;
    }

    let intersection = left_tokens.intersection(&right_tokens).count();
    let union = left_tokens.union(&right_tokens).count();

    intersection as f64 / union as f64
}

pub(crate) fn cached_document_matches_track(track: &LyricsTrackRequest, document: &LyricDocument) -> bool {
    normalized_tokens_overlap(&track.title, &document.track_title)
        && normalized_tokens_overlap(&track.artist, &document.artist)
        && !synced_document_has_suspicious_gap(track, document)
}

pub(crate) fn synced_document_has_suspicious_gap(
    track: &LyricsTrackRequest,
    document: &LyricDocument,
) -> bool {
    if track.duration_ms.is_none() || !document.synced {
        return false;
    }
    let timestamps = document
        .lines
        .iter()
        .filter_map(|line| line.timestamp_ms)
        .collect::<Vec<_>>();
    timestamps
        .windows(2)
        .filter_map(|window| window[1].checked_sub(window[0]))
        .any(|gap| gap >= 45_000)
}

/// Content-recall gate for an LRCLIB document. `song_title_recall` checks that
/// the requested title's words appear in the lyrics — a guard against wrong-song
/// matches caused by title pollution. But it FALSELY rejects a CORRECT document
/// whose title simply isn't sung in its own lyrics (e.g. "honeybee" by Olivia
/// Rodrigo, whose 40-line synced LRCLIB doc never says "honeybee"). An EXACT
/// `/api/get` match is authoritative — LRCLIB confirmed title+artist[+duration] —
/// so it bypasses the recall gate entirely. A SEARCH/fuzzy match is NOT
/// authoritative and still must clear the gate. Returns true when the doc should
/// be DISCARDED as wrong-content.
pub(crate) fn lrclib_doc_fails_content_recall(
    track: &LyricsTrackRequest,
    doc: &LyricDocument,
    was_exact_lrclib: bool,
) -> bool {
    if was_exact_lrclib {
        return false;
    }
    crate::types::song_title_recall(&track.title, doc) < 0.5
}

/// Whether a prefetched document is relevant enough to cache for `track`.
/// Empty documents (no lyrics) are never cached. Otherwise the doc must clear
/// the same `MIN_DOC_RELEVANCE` bar the main resolve path applies before
/// writing a fetched doc to the cache.
// Kept for prefetch (now-playing sources plan); only the wrong-track tests use it today.
#[allow(dead_code)]
pub(crate) fn prefetch_doc_passes_relevance_gate(
    track: &LyricsTrackRequest,
    document: &LyricDocument,
) -> bool {
    if document.lines.is_empty() {
        return false;
    }
    doc_relevance_score(&track.title, &track.artist, document) >= MIN_DOC_RELEVANCE
}

/// Clear request-vs-doc artist mismatch (and title does not vouch for the doc
/// artist). Shared by prefetch, concurrent fetch, and background upgrades so
/// a same-title/other-artist LRCLIB hit cannot leak after prefetch discarded it
/// (synthetic scenario2 / owner 2026-08-02: Des Fleurs → Madonna "Bring Your Love").
pub(crate) fn document_has_clear_artist_mismatch(
    track: &LyricsTrackRequest,
    document: &LyricDocument,
) -> bool {
    if document.lines.is_empty() {
        return false;
    }
    !cached_artist_is_consistent(&track.artist, &document.artist)
        && !request_title_vouches_for_doc_artist(&track.title, &document.artist)
}

/// Whether the incoming request artist is *consistent* with a cached doc's
/// artist. Deliberately permissive so benign churn keeps serving — only a
/// genuinely different artist is "inconsistent":
/// - normalizes polluted channel names on BOTH sides (`MadonnaVEVO`,
///   `Madonna - Topic` → `Madonna`) so VEVO/Topic suffixes never evict;
/// - accepts substantial token overlap OR a subset relationship (so a collab
///   superset like `Madonna, Sabrina Carpenter` matches `Madonna`, and feat./
///   `&`/comma/case differences are tolerated).
///
/// Empty artists on either side are treated as consistent (cannot judge — the
/// caller's lyric-content checks decide).
pub(crate) fn cached_artist_is_consistent(request_artist: &str, cached_artist: &str) -> bool {
    use crate::types::normalize_youtube_artist;
    let req =
        normalize_youtube_artist(request_artist).unwrap_or_else(|| request_artist.to_string());
    let cached =
        normalize_youtube_artist(cached_artist).unwrap_or_else(|| cached_artist.to_string());
    if req.trim().is_empty() || cached.trim().is_empty() {
        return true;
    }
    // Placeholder não é DISCORDÂNCIA de artista — é ausência de metadata
    // (docs corretos com "Various Artists"/"Unknown" eram evictados e a faixa
    // re-resolvia toda vez; a validação por CONTEÚDO — relevance/title_recall —
    // é quem decide nesses casos).
    if artist_is_placeholder(&req) || artist_is_placeholder(&cached) {
        return true;
    }
    normalized_tokens_overlap(&req, &cached)
}

pub(crate) fn artist_is_placeholder(normalized_artist: &str) -> bool {
    matches!(
        normalized_artist.trim().to_lowercase().as_str(),
        "various artists" | "various" | "unknown" | "unknown artist" | "vários artistas" | "va"
    )
}

/// O TÍTULO do pedido vouching pelo artista do doc: em troca de faixa o campo
/// artist da media session atrasa um track (pedido da RAYE saiu com
/// artist="Adela", live 2026-07-07) e o guard de artista descartava um doc
/// CORRETO. Se o artista do doc aparece no título do pedido ("RAYE - Click
/// Clack Symphony" contém "RAYE"), o mismatch é culpa do PEDIDO — tolera.
/// O caso same-title/outro-artista (vampire reggae) segue morrendo: o artista
/// do doc não está no título.
pub(crate) fn request_title_vouches_for_doc_artist(request_title: &str, doc_artist: &str) -> bool {
    use crate::types::normalize_youtube_artist;
    let doc = normalize_youtube_artist(doc_artist).unwrap_or_else(|| doc_artist.to_string());
    let doc = doc.trim();
    if doc.is_empty() || artist_is_placeholder(doc) {
        return false;
    }
    let title = request_title.to_lowercase();
    let doc = doc.to_lowercase();
    title.contains(&doc)
}

/// Whether a cached document found under the *same video id* but mismatched
/// title/artist is genuinely the right song (stale-but-correct metadata) or a
/// real content mismatch that must be evicted and refetched.
///
/// The `same_video` cache hatch exists to tolerate metadata churn for one video
/// (the extension may report a slightly different title/artist between plays).
/// But it must not serve *wrong content*: re-validate the cached lyrics against
/// the request with the same relevance bar plus the song-title recall check the
/// background LRCLIB upgrade uses. Empty docs (no lyrics) carry no content to
/// validate and are kept (an ASR/refetch fallback handles them downstream).
///
/// Artist guard (metadata-churn fix): a track transition can leave the ARTIST
/// lagging on the previous track for a beat, so lyrics get fetched + cached
/// under the new video id with the *wrong* artist's content. Because the cached
/// doc's `track_title` echoes the request title, `doc_relevance_score` is
/// inflated and a title-only gate would serve the wrong song forever. So when
/// the request artist is *clearly inconsistent* with the cached doc's artist,
/// require independent lyric-content proof (`song_title_recall`) — relevance
/// alone (which the bug fools) is not enough. A consistent/benign artist keeps
/// the original relevance-or-recall behavior.
pub(crate) fn same_video_cache_doc_is_trustworthy(
    track: &LyricsTrackRequest,
    document: &LyricDocument,
) -> bool {
    if document.lines.is_empty() {
        return true;
    }
    let relevance = doc_relevance_score(&track.title, &track.artist, document);
    let title_recall = crate::types::song_title_recall(&track.title, document);
    if !cached_artist_is_consistent(&track.artist, &document.artist)
        && !request_title_vouches_for_doc_artist(&track.title, &document.artist)
    {
        // Clear artist mismatch: a same-title, different-artist song trivially
        // passes song_title_recall (its own title word appears in its own lyrics —
        // e.g. a reggae "vampire" whose lyrics say "vampire" served for Olivia
        // Rodrigo's "vampire"). Recall cannot vouch here. Don't serve — evict and
        // refetch (with the correct artist + duration this hits lrclib /api/get
        // exact for the right song). Benign churn keeps the consistent-artist path.
        let _ = title_recall;
        return false;
    }
    relevance >= MIN_DOC_RELEVANCE || title_recall >= 0.5
}

/// Tier-3 cache outcome: whether `resolve_lyrics_for_track` should serve a
/// cached document or evict it and refetch. Extracted as a pure function so the
/// serve-vs-evict policy (the wrong-track guard) is unit-tested directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CacheServeDecision {
    /// Serve the cached doc. `same_video_metadata_diff` is true when the cache
    /// key matched on video id but title/artist metadata differs (a tolerated
    /// stale-but-correct hit), only used for diagnostics.
    Serve { same_video_metadata_diff: bool },
    /// Evict the cached doc and refetch. `content_mismatch` distinguishes a
    /// same-video wrong-song eviction from an ordinary metadata mismatch.
    Evict { content_mismatch: bool },
}

/// Fewer lines than this are no song's lyrics by themselves: the title has to be in them.
const LYRICS_MIN_LINES: usize = 4;

pub(crate) fn cache_serve_decision(
    track: &LyricsTrackRequest,
    cache_key: &str,
    cached: &LyricDocument,
) -> CacheServeDecision {
    let title_artist_match = cached_document_matches_track(track, cached);
    if title_artist_match {
        // Metadados batem mas o CONTEÚDO prova que não é a faixa: mesma régua
        // do `lyrics.discard_bad_prefetch` (recall do título no texto ≥50%).
        // Sem a trava, um doc degenerado persistido sob a chave certa era
        // servido primeiro a cada sessão e trancava a tela contra o doc bom
        // — o registro "probe" de 1 linha do LRCLIB, medido 2026-09-23.
        // Só vale para um texto curto demais para ser a letra: o que não canta o
        // próprio título ("Exhibitionism") entrou aqui por um acerto exato do
        // LRCLIB (`lrclib_doc_fails_content_recall`), e era buscado de novo a
        // cada vez que a música voltava (medido 2026-12-24).
        if !cached.lines.is_empty()
            && cached.lines.len() < LYRICS_MIN_LINES
            && crate::types::song_title_recall(&track.title, cached) < 0.5
        {
            return CacheServeDecision::Evict {
                content_mismatch: true,
            };
        }
        return CacheServeDecision::Serve {
            same_video_metadata_diff: false,
        };
    }
    let same_video = track
        .video_id
        .as_ref()
        .is_some_and(|vid| cache_key.contains(vid));
    if !same_video {
        // Different video AND mismatched metadata: ordinary cache mismatch.
        return CacheServeDecision::Evict {
            content_mismatch: false,
        };
    }
    // Same video, mismatched metadata: tolerate stale-but-correct metadata, but
    // evict a wrong song cached under this video id (the BUG A failure mode).
    if same_video_cache_doc_is_trustworthy(track, cached) {
        CacheServeDecision::Serve {
            same_video_metadata_diff: true,
        }
    } else {
        CacheServeDecision::Evict {
            content_mismatch: true,
        }
    }
}
