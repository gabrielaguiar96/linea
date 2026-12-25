// Origem: regra do caminho principal de lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs
// (resolve_lyrics_for_track, linhas 265-698), sem TTML, CC, QQ, YTM, emissão nem upgrades em background.
//! The one lyric resolution rule: cache, then LRCLIB and NetEase in parallel under a budget,
//! relevance, artist and title-recall guards on each one's lyrics, then the choice between them. Only LRCLIB results are cached.
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, Instant};

use super::cache::LyricsCache;
use super::guards::*;
use super::provider::{LyricsProvider, ProviderHit};
use crate::disk;
use crate::track_normalization::{clean_youtube_title, split_artist_title_parts};
use crate::types::{doc_relevance_score, song_title_recall, LyricDocument, LyricsTrackRequest};

/// Per-provider budget: lyrics must reach the screen in < 3 s (spec goal 1).
pub const PROVIDER_BUDGET: Duration = Duration::from_millis(2800);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResolutionOrigin {
    Cache,
    Lrclib,
    NetEase,
    NotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub document: Option<LyricDocument>,
    pub origin: ResolutionOrigin,
    pub elapsed_ms: u64,
    /// No document, and a source failed or ran out of budget: the miss may be the network's,
    /// so trying again can still find the lyrics.
    pub provider_failed: bool,
}

pub struct Resolver {
    lrclib: Arc<dyn LyricsProvider>,
    netease: Arc<dyn LyricsProvider>,
    cache: LyricsCache,
    budget: Duration,
}

impl Resolver {
    pub fn new(lrclib: Arc<dyn LyricsProvider>, netease: Arc<dyn LyricsProvider>, cache: LyricsCache) -> Self {
        Self { lrclib, netease, cache, budget: PROVIDER_BUDGET }
    }

    pub async fn resolve(&self, track: &LyricsTrackRequest) -> Resolution {
        self.resolve_foreseen(track, || {}).await
    }

    /// [`Self::resolve`], which calls `foreseen` as soon as LRCLIB has lyrics that stand: they, or NetEase's in their
    /// place, are the result, so that there are lyrics is known before both answers are.
    pub async fn resolve_foreseen(&self, track: &LyricsTrackRequest, foreseen: impl Fn() + Send + Sync) -> Resolution {
        let start = Instant::now();
        let done = |document: Option<LyricDocument>, origin| Resolution {
            document,
            origin,
            elapsed_ms: start.elapsed().as_millis() as u64,
            provider_failed: false,
        };
        let track = &with_artist(track);
        if track.title.trim().is_empty() || track.artist.trim().is_empty() {
            return done(None, ResolutionOrigin::NotFound);
        }

        let cached = {
            let (cache, track) = (self.cache.clone(), track.clone());
            disk::off_thread(move || cache.get(&track)).await.flatten()
        };
        if let Some(cached) = cached {
            let key = super::cache::cache_key_for_track(track);
            match cache_serve_decision(track, &key, &cached) {
                CacheServeDecision::Serve { .. } => return done(Some(cached), ResolutionOrigin::Cache),
                CacheServeDecision::Evict { .. } => {
                    let (cache, track) = (self.cache.clone(), track.clone());
                    disk::off_thread(move || cache.remove(&track)).await;
                }
            }
        }

        let fetch = |provider: &Arc<dyn LyricsProvider>| {
            let provider = provider.clone();
            let track = track.clone();
            let budget = self.budget;
            async move {
                match timeout(budget, provider.fetch(&track)).await {
                    Ok(Ok(hit)) => (hit, false),
                    Ok(Err(error)) => {
                        tracing::debug!(provider = provider.name(), %error, "provider failed");
                        (None, true)
                    }
                    Err(_) => {
                        tracing::debug!(provider = provider.name(), "provider over budget");
                        (None, true)
                    }
                }
            }
        };
        // Each source's lyrics are judged on their own, before the choice: lyrics that are not the track's never win it
        // over the ones that are, only to be dropped after.
        let stands = |ProviderHit { document, exact, duration_ms, .. }: ProviderHit| {
            let unlike = !exact && doc_relevance_score(&track.title, &track.artist, &document) < MIN_DOC_RELEVANCE;
            if unlike || document_has_clear_artist_mismatch(track, &document, duration_ms) {
                return None;
            }
            if lrclib_doc_fails_content_recall(track, &document, exact) {
                tracing::debug!(source = %document.source, recall = song_title_recall(&track.title, &document), "dropped by title recall");
                return None;
            }
            Some(document)
        };
        let lrclib = async {
            let (hit, failed) = fetch(&self.lrclib).await;
            let unanswered = hit.as_ref().is_some_and(|hit| hit.unanswered);
            let document = hit.and_then(stands);
            // Another song's, found where the question for this one got no answer: that is no miss.
            let failed = failed || document.is_none() && unanswered;
            if document.is_some() {
                foreseen();
            }
            (document, failed, unanswered)
        };
        let ((lrclib_doc, lrclib_failed, lrclib_unanswered), (netease_hit, netease_failed)) = tokio::join!(lrclib, fetch(&self.netease));

        let selected = match (netease_hit.and_then(stands), lrclib_doc) {
            (Some(netease), Some(lrclib)) => {
                let overlap = lyrics_text_overlap_score(&netease, &lrclib);
                if overlap < 0.3 && netease.lines.len() > lrclib.lines.len() {
                    Some(netease) // sources disagree: the more complete one
                } else {
                    Some(lrclib) // agreement or partial agreement: LRCLIB has the better timing
                }
            }
            (netease, lrclib) => lrclib.or(netease),
        };

        match selected {
            Some(doc) if doc.source == "lrclib" => {
                // Shown, and asked for again the next time, when better ones may exist: what is kept is never asked for again.
                if !lrclib_unanswered {
                    let (cache, track, kept) = (self.cache.clone(), track.clone(), doc.clone());
                    if let Some(Err(error)) = disk::off_thread(move || cache.put(&track, &kept)).await {
                        tracing::warn!(%error, "cannot keep the lyrics");
                    }
                }
                done(Some(doc), ResolutionOrigin::Lrclib)
            }
            Some(doc) => done(Some(doc), ResolutionOrigin::NetEase),
            None => Resolution { provider_failed: lrclib_failed || netease_failed, ..done(None, ResolutionOrigin::NotFound) },
        }
    }
}

/// A player may report no artist, and have it in the title ("Artist - Title").
fn with_artist(track: &LyricsTrackRequest) -> LyricsTrackRequest {
    let mut track = track.clone();
    if track.artist.trim().is_empty() {
        let cleaned = clean_youtube_title(&track.title);
        if let Some((artist, title)) = split_artist_title_parts(&cleaned) {
            (track.artist, track.title) = (artist.trim().to_string(), title.trim().to_string());
        }
    }
    track
}

#[cfg(test)]
impl Resolver {
    pub(crate) fn with_budget(mut self, budget: Duration) -> Self {
        self.budget = budget;
        self
    }
}
