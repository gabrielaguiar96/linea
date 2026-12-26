// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs (linhas 59-63, 84-136, 852-870, 2887-3074)
//! Content guards shared by the resolver: cross-validation overlap, wrong-track and
//! artist-mismatch checks, title recall, and the serve-or-evict decision for cached docs.
use crate::artist::same_artist;
use crate::text::{comparable, has_name, names_overlap};
use crate::track_normalization::same_title;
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
    crate::text::overlap(&left.text(), &right.text())
}

/// What is in the cache passed [`document_has_clear_artist_mismatch`] when it was kept: an artist in another script is no
/// reason to look for it again, nor is one that only the title names, on somebody else's channel, nor a long silence in its lines.
pub(crate) fn cached_document_matches_track(track: &LyricsTrackRequest, document: &LyricDocument) -> bool {
    let artist = artist_verdict(&track.artist, &document.artist) != Verdict::Different || request_title_vouches_for_doc_artist(&track.title, &document.artist);
    names_overlap(&track.title, &document.track_title) && artist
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
    crate::types::song_title_recall(&track.title, &track.artist, doc) < 0.5
}

/// Clear request-vs-doc artist mismatch (and title does not vouch for the doc
/// artist): a same-title/other-artist hit is another song
/// (synthetic scenario2 / owner 2026-08-02: Des Fleurs → Madonna "Bring Your Love").
pub(crate) fn document_has_clear_artist_mismatch(track: &LyricsTrackRequest, document: &LyricDocument, duration_ms: Option<u64>) -> bool {
    !document.lines.is_empty() && is_another_artists(track, &document.track_title, &document.artist, duration_ms)
}

/// How sure lyrics are the track's, by the names alone: 2 under its title and its artist, 1 with somebody the track does not
/// name beside the artist (a remix, a cover), and 0 when they only resemble.
pub(crate) fn evidence(track: &LyricsTrackRequest, artist: &str, exact: bool) -> u8 {
    let known: Vec<&str> = [track.artist.as_str()].into_iter().chain(track.featured_artists.iter().map(String::as_str)).collect();
    match exact {
        true if crate::artist::credits_another(artist, &track.title, &known) => 1,
        true => 2,
        false => 0,
    }
}

/// How far a song's length in a catalog may be from the player's and be the same recording.
const SAME_LENGTH_MS: u64 = 3_000;

/// Whether a catalog's song is another artist's. Two artists in different scripts ("IU" and "아이유") may be one, and their
/// names cannot say it: then it is the track's only with its title and its length, and another's without the two. The track's
/// own title may name the song's artist, whoever's channel it is on.
pub(crate) fn is_another_artists(track: &LyricsTrackRequest, title: &str, artist: &str, duration_ms: Option<u64>) -> bool {
    match artist_verdict(&track.artist, artist) {
        Verdict::Same => false,
        Verdict::Different => !request_title_vouches_for_doc_artist(&track.title, artist),
        Verdict::OtherScript => {
            let same_length = track.duration_ms.zip(duration_ms).is_some_and(|(own, other)| own.abs_diff(other) <= SAME_LENGTH_MS);
            !request_title_vouches_for_doc_artist(&track.title, artist) && !(same_length && same_title(&track.title, title, &[&track.artist, artist]))
        }
    }
}

/// What two artists' names say of each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Same,
    Different,
    /// They share no script: nothing can be told.
    OtherScript,
}

/// [`Verdict`] on the request's artist and a document's. Deliberately permissive, so benign churn keeps serving:
/// - polluted channel names are normalized on BOTH sides (`MadonnaVEVO`, `Madonna - Topic` → `Madonna`);
/// - an artist in common is the same (`Madonna, Sabrina Carpenter` and `Madonna`: [`same_artist`]);
/// - an empty or placeholder name cannot be judged, and is the same: the caller's lyric-content checks decide.
pub(crate) fn artist_verdict(request_artist: &str, cached_artist: &str) -> Verdict {
    use crate::types::normalize_youtube_artist;
    let req = normalize_youtube_artist(request_artist).unwrap_or_else(|| request_artist.to_string());
    let cached = normalize_youtube_artist(cached_artist).unwrap_or_else(|| cached_artist.to_string());
    let unknown = |name: &str| name.trim().is_empty() || artist_is_placeholder(name);
    if unknown(&req) || unknown(&cached) || same_artist(&req, &cached) {
        Verdict::Same
    } else if comparable(&req, &cached) {
        Verdict::Different
    } else {
        Verdict::OtherScript
    }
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
    // "NewJeans" is written so, and is no channel's "New Jeans".
    has_name(request_title, doc) || has_name(request_title, doc_artist)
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
    let title_recall = crate::types::song_title_recall(&track.title, &track.artist, document);
    if artist_verdict(&track.artist, &document.artist) == Verdict::Different
        && !request_title_vouches_for_doc_artist(&track.title, &document.artist)
    {
        // Clear artist mismatch: a same-title, different-artist song trivially
        // passes song_title_recall (its own title word appears in its own lyrics —
        // e.g. a reggae "vampire" whose lyrics say "vampire" served for Olivia
        // Rodrigo's "vampire"). Recall cannot vouch here. Don't serve — evict and
        // refetch (with the correct artist + duration this hits lrclib /api/get
        // exact for the right song). Benign churn keeps the consistent-artist path.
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
pub(crate) const LYRICS_MIN_LINES: usize = 4;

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
            && crate::types::song_title_recall(&track.title, &track.artist, cached) < 0.5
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
