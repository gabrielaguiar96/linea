// Origem: regra do caminho principal de lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs
// (resolve_lyrics_for_track, linhas 265-698), sem TTML, CC, QQ, emissão nem upgrades em background.
//! The one lyric resolution rule: cache, then LRCLIB and NetEase in parallel under a budget,
//! relevance, artist and title-recall guards on each one's lyrics, then the choice between them. When neither has any and the
//! track's video is known, YouTube Music's own for that video, asked at the same time. Only LRCLIB results are cached.
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, Instant};

use super::cache::LyricsCache;
use super::guards::*;
use super::provider::{LyricsProvider, ProviderHit};
use crate::disk;
use crate::track_normalization::{clean_youtube_title, same_title, says_instrumental, split_artist_title_parts};
use crate::types::{doc_relevance_score, sings_its_title, song_title_recall, LyricDocument, LyricsTrackRequest};

/// Per-provider budget: lyrics must reach the screen in < 3 s (spec goal 1).
pub const PROVIDER_BUDGET: Duration = Duration::from_millis(2800);

/// Two texts that share this much of their words are of one song, whoever wrote them down.
const SAME_TEXT: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResolutionOrigin {
    Cache,
    Lrclib,
    NetEase,
    /// YouTube Music's, by the video's id.
    Ytm,
    NotFound,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub document: Option<LyricDocument>,
    pub origin: ResolutionOrigin,
    pub elapsed_ms: u64,
    /// Neither LRCLIB nor NetEase gave lyrics, and one of them failed or ran out of budget: the miss may be the
    /// network's, so trying again can still find lyrics, better ones where YouTube Music's (`Ytm`) are the document.
    pub provider_failed: bool,
}

pub struct Resolver {
    lrclib: Arc<dyn LyricsProvider>,
    netease: Arc<dyn LyricsProvider>,
    ytm: Option<Arc<dyn LyricsProvider>>,
    cache: LyricsCache,
    budget: Duration,
}

impl Resolver {
    pub fn new(lrclib: Arc<dyn LyricsProvider>, netease: Arc<dyn LyricsProvider>, cache: LyricsCache) -> Self {
        Self::with_ytm(lrclib, netease, cache, None)
    }

    /// With `ytm`, the last layer for a track whose video is known.
    pub fn with_ytm(lrclib: Arc<dyn LyricsProvider>, netease: Arc<dyn LyricsProvider>, cache: LyricsCache, ytm: Option<Arc<dyn LyricsProvider>>) -> Self {
        Self { lrclib, netease, ytm, cache, budget: PROVIDER_BUDGET }
    }

    pub async fn resolve(&self, track: &LyricsTrackRequest) -> Resolution {
        self.resolve_foreseen(track, || {}).await
    }

    /// [`Self::resolve`], which calls `foreseen` as soon as LRCLIB or YouTube Music has lyrics that
    /// stand: they, or another's in their place, are the result, so that there are lyrics is known before all answers are.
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
        // Nothing is sung in it, and every source has the words of its sung version.
        if says_instrumental(&track.title, &track.artist) {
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
                tracing::debug!(source = %document.source, recall = song_title_recall(&track.title, &track.artist, &document), "dropped by title recall");
                return None;
            }
            let evidence = evidence(track, &document.artist, exact);
            Some((document, evidence))
        };
        // What LRCLIB said: whether nothing is sung in the track. YouTube Music's lyrics are promised only after that.
        let (says, mut said) = tokio::sync::watch::channel(None);
        let lrclib = async {
            let (hit, failed) = fetch(&self.lrclib).await;
            let unanswered = hit.as_ref().is_some_and(|hit| hit.unanswered);
            let instrumental = hit.as_ref().is_some_and(|hit| hit.instrumental);
            let standing = hit.filter(|hit| !hit.instrumental).and_then(stands);
            // Another song's, found where the question for this one got no answer: that is no miss.
            let failed = failed || standing.is_none() && unanswered && !instrumental;
            if standing.is_some() {
                foreseen();
            }
            says.send_replace(Some(instrumental));
            (standing, failed, unanswered, instrumental)
        };
        // By the video's own id, so there is no wrong song to guard against. Asked from the start, within the same budget, but
        // never waited for by lyrics the others have.
        let ytm = async {
            let provider = self.ytm.as_ref().filter(|_| track.video_id.is_some())?;
            let (hit, _) = fetch(provider).await; // its failure is no reason to try again: it is the last layer
            if hit.is_some() {
                let instrumental = said.wait_for(Option::is_some).await.is_ok_and(|said| *said == Some(true));
                if instrumental {
                    return None;
                }
                foreseen();
            }
            hit.map(|hit| hit.document)
        };
        let others = async { tokio::join!(lrclib, fetch(&self.netease)) };
        tokio::pin!(ytm, others);
        let mut last = None;
        let ((lrclib_doc, lrclib_failed, lrclib_unanswered, instrumental), (netease_hit, netease_failed)) = tokio::select! {
            answers = &mut others => answers,
            document = &mut ytm => {
                last = Some(document);
                others.await
            }
        };

        // People mark sung songs as instrumental in LRCLIB too. NetEase says otherwise only with the very song: its names, its
        // length, and words that sing its title. The artist may be the one the track's title names, on a label's channel.
        let sings = |(document, sure): &(LyricDocument, u8)| {
            let same_length = document.length_ms.is_some() && track.duration_ms.is_some() && document.times_are_of(track.duration_ms);
            let named = same_title(&track.title, &document.track_title, &[&track.artist, &document.artist]) && request_title_vouches_for_doc_artist(&track.title, &document.artist);
            (*sure == 2 || evidence(track, &document.artist, named) == 2) && same_length && sings_its_title(&track.title, &track.artist, document)
        };
        let selected = match (netease_hit.and_then(stands).filter(|standing| !instrumental || sings(standing)), lrclib_doc) {
            (Some((netease, netease_sure)), Some((lrclib, lrclib_sure))) => {
                let alike = lyrics_text_overlap_score(&netease, &lrclib);
                // Two texts: the surer one, and between two as sure the more complete.
                let better_text = alike < 0.3 && (netease_sure, netease.lines.len()) > (lrclib_sure, lrclib.lines.len());
                // One text, as sure: the one with the times of the recording that plays. The length chooses between two clocks,
                // never between two songs, and only when NetEase says its own. Otherwise LRCLIB's times are the better ones.
                let better_times = alike >= SAME_TEXT && netease_sure >= lrclib_sure && netease.length_ms.is_some() && netease.times_are_of(track.duration_ms) && !lrclib.times_are_of(track.duration_ms);
                Some(if better_text || better_times { netease } else { lrclib })
            }
            (netease, lrclib) => lrclib.or(netease).map(|(document, _)| document),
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
            None => {
                let document = if let Some(document) = last { document } else { ytm.await };
                let origin = if document.is_some() { ResolutionOrigin::Ytm } else { ResolutionOrigin::NotFound };
                Resolution { provider_failed: !instrumental && (lrclib_failed || netease_failed), ..done(document, origin) }
            }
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
