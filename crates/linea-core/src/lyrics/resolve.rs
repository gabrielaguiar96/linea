// Origem: regra do caminho principal de lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs
// (resolve_lyrics_for_track, linhas 265-698), sem TTML, CC, QQ, YTM, emissão nem upgrades em background.
//! The one lyric resolution rule: cache, then LRCLIB and NetEase in parallel under a budget,
//! relevance and artist guards, cross-validation, title-recall cut. Only LRCLIB results are cached.
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, Instant};

use super::cache::LyricsCache;
use super::guards::*;
use super::provider::{LyricsProvider, ProviderHit};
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
        if track.title.trim().is_empty() || track.artist.trim().is_empty() {
            return done(None, ResolutionOrigin::NotFound);
        }

        if let Some(cached) = self.cache.get(track) {
            let key = super::cache::cache_key_for_track(track);
            match cache_serve_decision(track, &key, &cached) {
                CacheServeDecision::Serve { .. } => return done(Some(cached), ResolutionOrigin::Cache),
                CacheServeDecision::Evict { .. } => {
                    let _ = self.cache.remove(track);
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
        let is_kept = |doc: &LyricDocument| {
            doc_relevance_score(&track.title, &track.artist, doc) >= MIN_DOC_RELEVANCE && !document_has_clear_artist_mismatch(track, doc)
        };
        let lrclib = async {
            let (hit, failed) = fetch(&self.lrclib).await;
            if hit.as_ref().is_some_and(|hit| is_kept(&hit.document) && !lrclib_doc_fails_content_recall(track, &hit.document, hit.exact)) {
                foreseen();
            }
            (hit, failed)
        };
        let ((lrclib_hit, lrclib_failed), (netease_hit, netease_failed)) = tokio::join!(lrclib, fetch(&self.netease));
        let lrclib_was_exact = lrclib_hit.as_ref().is_some_and(|hit| hit.exact);
        let keep = |hit: Option<ProviderHit>| hit.map(|h| h.document).filter(is_kept);
        let lrclib_doc = keep(lrclib_hit);
        let netease_doc = keep(netease_hit);

        let selected = match (netease_doc, lrclib_doc) {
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

        let selected = selected.filter(|doc| {
            let exact_lrclib = doc.source == "lrclib" && lrclib_was_exact;
            let fails = lrclib_doc_fails_content_recall(track, doc, exact_lrclib);
            if fails {
                tracing::debug!(source = %doc.source, recall = song_title_recall(&track.title, doc), "dropped by title recall");
            }
            !fails
        });

        match selected {
            Some(doc) if doc.source == "lrclib" => {
                let _ = self.cache.put(track, &doc);
                done(Some(doc), ResolutionOrigin::Lrclib)
            }
            Some(doc) => done(Some(doc), ResolutionOrigin::NetEase),
            None => Resolution { provider_failed: lrclib_failed || netease_failed, ..done(None, ResolutionOrigin::NotFound) },
        }
    }
}

#[cfg(test)]
impl Resolver {
    pub(crate) fn with_budget(mut self, budget: Duration) -> Self {
        self.budget = budget;
        self
    }
}
