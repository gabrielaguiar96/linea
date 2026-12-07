// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/client.rs
use std::sync::OnceLock;
use std::time::Duration;

use super::super::{LyricDocument, LyricsTrackRequest};
use super::conversion::response_to_document;
use super::scoring::best_search_response;
use super::types::{LrcLibAttemptDiagnostic, LrcLibError, LrcLibLyricsResponse};

// Shared HTTP client for all LRCLIB lookups. Building a reqwest::Client
// is expensive (TLS handshake, DNS cache, connection pool init). One
// per call paid 100+ ms of overhead per lookup, and a single track lookup
// can call fetch_exact_lyrics_for_title_and_artist + fetch_search_lyrics
// _for_query multiple times (several title candidates + search fallbacks).
static LRCLIB_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

// Per-request cap. lrclib.net has slow days where TTFB alone reaches ~9-12s
// (measured 8.9s on 2026-07-02, when a 10s cap made EVERY background lookup
// die with "operation timed out" and a whole listening session lost its
// authoritative source). The fast first-paint path is bounded separately by
// its own 2800ms tokio timeout, so this cap only governs how patient the
// background/prefetch/upgrade lookups are — patience there converts a slow
// LRCLIB day into late lyrics instead of no lyrics.
const LRCLIB_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

fn lrclib_client() -> &'static reqwest::Client {
    LRCLIB_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(LRCLIB_REQUEST_TIMEOUT)
            .pool_max_idle_per_host(0)
            .build()
            .expect("reqwest client builder should not fail")
    })
}

pub(super) async fn fetch_exact_lyrics_for_title_and_artist(
    base_url: &str,
    track: &LyricsTrackRequest,
    title: &str,
    artist: &str,
    include_duration: bool,
    include_album: bool,
) -> Result<Option<LyricDocument>, LrcLibError> {
    let duration_seconds = include_duration
        .then(|| track.duration_ms.map(|value| value / 1000))
        .flatten();
    let mut url = format!(
        "{base_url}/api/get?track_name={}&artist_name={}",
        urlencoding::encode(title),
        urlencoding::encode(artist)
    );

    if include_album {
        if let Some(album) = track
            .album
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            url.push_str("&album_name=");
            url.push_str(&urlencoding::encode(album));
        }
    }

    if let Some(duration_seconds) = duration_seconds {
        url.push_str("&duration=");
        url.push_str(&duration_seconds.to_string());
    }

    let response = match lrclib_client()
        .get(url)
        .header("User-Agent", "Linea/0.1.0")
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_attempt(
                track,
                title,
                artist,
                None,
                &format!("request-error: {}", error_chain(&error)),
            );
            return Err(error.into());
        }
    };
    let status = response.status();

    if status == reqwest::StatusCode::NOT_FOUND {
        log_lrclib_attempt(track, title, artist, Some(status.as_u16()), "not-found");
        return Ok(None);
    }

    let response = match response.error_for_status() {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_attempt(
                track,
                title,
                artist,
                Some(status.as_u16()),
                &format!("status-error: {error}"),
            );
            return Err(error.into());
        }
    };
    let response = match response.json::<LrcLibLyricsResponse>().await {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_attempt(
                track,
                title,
                artist,
                Some(status.as_u16()),
                &format!("json-error: {error}"),
            );
            return Err(error.into());
        }
    };
    let document = response_to_document(response, "lrclib");
    log_lrclib_attempt(
        track,
        title,
        artist,
        Some(status.as_u16()),
        if document.is_some() {
            "document"
        } else {
            "empty"
        },
    );
    Ok(document)
}

pub(super) async fn fetch_search_lyrics_for_query(
    base_url: &str,
    track: &LyricsTrackRequest,
    query: &str,
) -> Result<Option<LyricDocument>, LrcLibError> {
    let url = format!(
        "{base_url}/api/search?q={}",
        urlencoding::encode(query)
    );

    let response = match lrclib_client()
        .get(url)
        .header("User-Agent", "Linea/0.1.0")
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_query_attempt(
                track,
                query,
                None,
                &format!("query-search-request-error: {}", error_chain(&error)),
            );
            return Err(error.into());
        }
    };
    let status = response.status();
    let response = match response.error_for_status() {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_query_attempt(
                track,
                query,
                Some(status.as_u16()),
                &format!("query-search-status-error: {error}"),
            );
            return Err(error.into());
        }
    };
    let responses = match response.json::<Vec<LrcLibLyricsResponse>>().await {
        Ok(response) => response,
        Err(error) => {
            log_lrclib_query_attempt(
                track,
                query,
                Some(status.as_u16()),
                &format!("query-search-json-error: {error}"),
            );
            return Err(error.into());
        }
    };
    let document = best_search_response(track, responses)
        .and_then(|response| response_to_document(response, "lrclib"));

    log_lrclib_query_attempt(
        track,
        query,
        Some(status.as_u16()),
        if document.is_some() {
            "query-search-document"
        } else {
            "query-search-empty"
        },
    );
    Ok(document)
}

fn error_chain(error: &dyn std::error::Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();

    while let Some(error) = source {
        parts.push(error.to_string());
        source = error.source();
    }

    parts.join(" | ")
}

fn log_lrclib_query_attempt(
    track: &LyricsTrackRequest,
    query: &str,
    status: Option<u16>,
    outcome: &str,
) {
    crate::diag::log_event(
        "lyrics.lrclib_attempt",
        &LrcLibAttemptDiagnostic {
            cache_key: super::super::track_log_key(track),
            requested_title: track.title.clone(),
            requested_artist: track.artist.clone(),
            video_id: track.video_id.clone(),
            source_url: track.source_url.clone(),
            title: query.to_string(),
            artist: String::new(),
            duration_seconds: track.duration_ms.map(|value| value / 1000),
            status,
            outcome: outcome.to_string(),
        },
    );
}

fn log_lrclib_attempt(
    track: &LyricsTrackRequest,
    title: &str,
    artist: &str,
    status: Option<u16>,
    outcome: &str,
) {
    crate::diag::log_event(
        "lyrics.lrclib_attempt",
        &LrcLibAttemptDiagnostic {
            cache_key: super::super::track_log_key(track),
            requested_title: track.title.clone(),
            requested_artist: track.artist.clone(),
            video_id: track.video_id.clone(),
            source_url: track.source_url.clone(),
            title: title.to_string(),
            artist: artist.to_string(),
            duration_seconds: track.duration_ms.map(|value| value / 1000),
            status,
            outcome: outcome.to_string(),
        },
    );
}
