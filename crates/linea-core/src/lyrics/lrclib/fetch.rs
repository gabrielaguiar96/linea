// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/fetch.rs
use super::super::{LyricDocument, LyricsTrackRequest};
use super::client::{fetch_exact_lyrics_for_title_and_artist, fetch_search_lyrics_for_query};
use super::normalizer::{artist_candidates, artists_together, search_query_candidates, title_candidates};
use super::types::LrcLibError;

/// Top-level LRCLIB lookup. Tries exact-match requests with up to 3
/// title candidates (most specific → most generic). Falls back to the
/// search endpoint only if all exact matches return nothing. When no attempt
/// finds a document and at least one failed (network, HTTP 5xx, bad JSON), the
/// lookup is an `Err`: the lyrics may exist, so the caller can try again.
///
/// The first candidate includes parenthetical qualifiers (e.g.
/// "obsessed (live from rehearsal)") and is tried with the full
/// duration flag. Subsequent candidates use the simplest variant
/// (no duration, no album) to keep latency reasonable.
const MAX_EXACT_CANDIDATES: usize = 3;

/// Production LRCLIB.
pub const LRCLIB_BASE_URL: &str = "https://lrclib.net";

/// How LRCLIB matched a returned document. An EXACT match comes from `/api/get`
/// (LRCLIB confirmed title+artist[+duration]), so the song identity is
/// authoritative; a SEARCH match comes from the fuzzy `/api/search` fallback and
/// is NOT authoritative. Downstream uses this to decide whether the content-recall
/// gate (which guards against wrong-song matches) may be safely bypassed — an
/// exact match must never be discarded just because its title isn't sung in the
/// lyrics (e.g. "honeybee").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LrclibMatchKind {
    Exact,
    Search,
}

pub async fn fetch_lyrics(
    base_url: &str,
    track: &LyricsTrackRequest,
) -> Result<Option<LyricDocument>, LrcLibError> {
    Ok(fetch_lyrics_with_match(base_url, track).await?.map(|(doc, _)| doc))
}

/// Like `fetch_lyrics`, but also reports whether the document was an EXACT
/// (`/api/get`) match or a SEARCH (fuzzy) one. See `LrclibMatchKind`.
pub async fn fetch_lyrics_with_match(
    base_url: &str,
    track: &LyricsTrackRequest,
) -> Result<Option<(LyricDocument, LrclibMatchKind)>, LrcLibError> {
    let titles = title_candidates(&track.title);
    let primary_artist = artist_candidates(track)
        .first()
        .cloned()
        .unwrap_or_default();

    if primary_artist.is_empty() {
        // No artist — skip exact, go straight to search.
        return Ok(search_fallback(base_url, track)
            .await?
            .map(|doc| (doc, LrclibMatchKind::Search)));
    }

    let mut failure = None;
    for (i, title) in titles.iter().take(MAX_EXACT_CANDIDATES).enumerate() {
        if title.is_empty() {
            continue;
        }
        // First candidate gets the full treatment (with duration flag);
        // subsequent candidates use the simplest variant to save latency.
        let include_duration = i == 0 && track.duration_ms.is_some();
        let ask = |artist: String| async move {
            fetch_exact_lyrics_for_title_and_artist(base_url, track, title, &artist, include_duration, false).await
        };
        // A song of several is kept under its artist as it came, or under all of them: both are asked at once, before
        // the title without its guests, which may be the song's version for one voice. The first one's answer wins.
        let together = if i == 0 { artists_together(track, &primary_artist) } else { None };
        let result = match together {
            Some(all) => match tokio::join!(ask(primary_artist.clone()), ask(all)) {
                (Ok(None) | Err(_), shared @ Ok(Some(_))) => shared,
                (Ok(None), Err(error)) => Err(error),
                (own, _) => own,
            },
            None => ask(primary_artist.clone()).await,
        };

        match result {
            Ok(Some(document)) => return Ok(Some((document, LrclibMatchKind::Exact))),
            Ok(None) => {}                       // try next candidate
            Err(error) => failure = Some(error), // try next candidate
        }
    }

    match search_fallback(base_url, track).await {
        Ok(Some(doc)) => Ok(Some((doc, LrclibMatchKind::Search))),
        Ok(None) => failure.map_or(Ok(None), Err),
        Err(error) => Err(error),
    }
}

async fn search_fallback(base_url: &str, track: &LyricsTrackRequest) -> Result<Option<LyricDocument>, LrcLibError> {
    let mut failure = None;
    for query in search_query_candidates(track).iter().take(2) {
        match fetch_search_lyrics_for_query(base_url, track, query).await {
            Ok(Some(document)) => return Ok(Some(document)),
            Ok(None) => {}
            Err(error) => failure = Some(error),
        }
    }
    failure.map_or(Ok(None), Err)
}

/// BACKGROUND-ONLY: search LRCLIB for a SYNCED version of the track, returning it
/// only when the best search result actually carries timestamps. The fast path's
/// `/api/get` can return an UNSYNCED entry (a live upload whose only exact match is
/// plain text) while the studio cut — reachable via `/api/search`, whose scoring
/// already prefers synced — is timed. This is the regression-safe way to recover
/// that synced cut WITHOUT the extra round-trips ever touching the <3s fast path.
pub async fn fetch_synced_via_search(base_url: &str, track: &LyricsTrackRequest) -> Option<LyricDocument> {
    match search_fallback(base_url, track).await {
        Ok(Some(document)) if document.synced => Some(document),
        _ => None,
    }
}
