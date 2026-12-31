// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/client.rs
use std::sync::OnceLock;
use std::time::Duration;

use super::super::LyricsTrackRequest;
use crate::http::{client_builder, read_json};
use super::types::{LrcLibAttemptDiagnostic, LrcLibError, LrcLibLyricsResponse};

// Shared HTTP client for all LRCLIB lookups. Building a reqwest::Client
// is expensive (TLS handshake, DNS cache, connection pool init). One
// per call paid 100+ ms of overhead per lookup, and a single track lookup
// asks several things (its titles, with and without its length, and the searches).
static LRCLIB_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

// Per-request cap. lrclib.net has slow days where TTFB alone reaches ~9-12s
// (measured 8.9s on 2026-07-02, when a 10s cap made EVERY background lookup
// die with "operation timed out" and a whole listening session lost its
// authoritative source). The fast first-paint path is bounded separately by
// its own 2800ms tokio timeout, so this cap only governs how patient the
// background/prefetch/upgrade lookups are — patience there converts a slow
// LRCLIB day into late lyrics instead of no lyrics.
const LRCLIB_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub(in crate::lyrics) fn lrclib_client() -> &'static reqwest::Client {
    LRCLIB_CLIENT.get_or_init(|| {
        client_builder()
            .timeout(LRCLIB_REQUEST_TIMEOUT)
            // The searches go on the connections the first questions opened (a new one costs 110 to 170 ms, 2026-12-25). Only
            // within a song: one left from before a sleep or a change of network hangs, and the lyrics' whole budget with it.
            .pool_idle_timeout(Duration::from_secs(5))
            .build()
            .expect("reqwest client builder should not fail")
    })
}

/// Asks `path`, and gives the answer; `None` when there is no such song (404).
async fn ask<T: serde::de::DeserializeOwned>(url: String) -> (Option<u16>, Result<Option<T>, LrcLibError>) {
    let response = match lrclib_client().get(url).header("User-Agent", "Linea/0.1.0").send().await {
        Ok(response) => response,
        Err(error) => return (None, Err(error.into())),
    };
    let status = response.status();
    let answer = match response.error_for_status() {
        _ if status == reqwest::StatusCode::NOT_FOUND => Ok(None),
        Ok(response) => read_json(response).await.map(Some).map_err(LrcLibError::from),
        Err(error) => Err(error.into()),
    };
    (Some(status.as_u16()), answer)
}

fn outcome<T>(answer: &Result<Option<T>, LrcLibError>) -> String {
    match answer {
        Ok(Some(_)) => "found".into(),
        Ok(None) => "not-found".into(),
        Err(error) => format!("error: {}", error_chain(error)),
    }
}

/// `/api/get`: the one song with this title and artist (LRCLIB compares them without case nor accents). With `duration_ms`,
/// only one within 2 s of it.
pub(super) async fn song(base_url: &str, track: &LyricsTrackRequest, title: &str, artist: &str, duration_ms: Option<u64>) -> Result<Option<LrcLibLyricsResponse>, LrcLibError> {
    let mut url = format!("{base_url}/api/get?track_name={}&artist_name={}", urlencoding::encode(title), urlencoding::encode(artist));
    if let Some(duration_ms) = duration_ms {
        url.push_str(&format!("&duration={}", duration_ms / 1000));
    }
    let (status, answer) = ask(url).await;
    log_attempt(track, title, artist, duration_ms, status, outcome(&answer));
    answer
}

/// What `/api/search` is asked: words that may be anywhere in a song's names, or a title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Search {
    Words(String),
    Title(String),
}

pub(super) async fn search(base_url: &str, track: &LyricsTrackRequest, search: &Search) -> Result<Vec<LrcLibLyricsResponse>, LrcLibError> {
    let (field, text) = match search {
        Search::Words(text) => ("q", text),
        Search::Title(text) => ("track_name", text),
    };
    let (status, answer) = ask(format!("{base_url}/api/search?{field}={}", urlencoding::encode(text))).await;
    log_attempt(track, text, "", None, status, format!("search {}", outcome(&answer)));
    Ok(answer?.unwrap_or_default())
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

fn log_attempt(track: &LyricsTrackRequest, title: &str, artist: &str, duration_ms: Option<u64>, status: Option<u16>, outcome: String) {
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
            duration_seconds: duration_ms.map(|value| value / 1000),
            status,
            outcome,
        },
    );
}
