// Origem: regra do caminho principal de lyric-overlay-plus f31057fe:src-tauri/src/lyrics/mod.rs
// (resolve_lyrics_for_track, linhas 265-698), sem TTML, CC, QQ, emissão nem upgrades em background.
//! The one lyric resolution rule: cache, then LRCLIB and NetEase in parallel under a budget,
//! relevance, artist and title-recall guards on each one's lyrics, then the choice between them, and between the texts of that one
//! song ([`super::wording`]). When neither has any and the
//! track's video is known, YouTube Music's own for that video, asked at the same time. Only what LRCLIB gave, or what was chosen
//! among its texts, is cached.
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout, timeout_at, Instant};

use super::cache::LyricsCache;
use super::guards::*;
use super::provider::{LyricsProvider, ProviderHit};
use super::wording::{self, Sources, SAME_TEXT};
use crate::disk;
use crate::track_normalization::{clean_youtube_title, same_title, says_instrumental, split_artist_title_parts};
use crate::types::{doc_relevance_score, sings_its_title, song_title_recall, LyricDocument, LyricsTrackRequest};

/// Per-provider budget: lyrics must reach the screen in < 3 s (spec goal 1).
pub const PROVIDER_BUDGET: Duration = Duration::from_millis(2800);

/// How long before the end of the budget the lyrics that were found stop waiting for one more source to say how they are written.
const TO_BE_SHOWN: Duration = Duration::from_millis(500);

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
        // Chosen by an older rule: asked for again, once, and shown when nothing better comes of it.
        let mut before = None;
        if let Some(cached) = cached {
            let key = super::cache::cache_key_for_track(track);
            match cache_serve_decision(track, &key, &cached) {
                CacheServeDecision::Serve { .. } if cached.chosen_by >= wording::RULE => return done(Some(cached), ResolutionOrigin::Cache),
                CacheServeDecision::Serve { .. } => {
                    foreseen();
                    before = Some(cached);
                }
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
            let mut hit = hit.filter(|hit| !hit.instrumental);
            let others: Vec<_> = hit.iter_mut().flat_map(|hit| std::mem::take(&mut hit.others)).filter_map(stands).collect();
            let standing = hit.and_then(stands).map(|found| (found, others));
            // Another song's, found where the question for this one got no answer: that is no miss.
            let failed = failed || standing.is_none() && unanswered && !instrumental;
            if standing.is_some() {
                foreseen();
            }
            says.send_replace(Some(instrumental));
            (standing, failed, unanswered, instrumental)
        };
        // By the video's own id, so there is no wrong song to guard against. Asked from the start, within the same budget, but
        // waited for by lyrics the others have only where their texts dispute what is sung.
        let ytm = async {
            let Some(provider) = self.ytm.as_ref().filter(|_| track.video_id.is_some()) else { return (None, false) };
            // Its failure is no reason to try again when nobody has lyrics: it is the last layer.
            let (hit, failed) = fetch(provider).await;
            if hit.is_some() {
                let instrumental = said.wait_for(Option::is_some).await.is_ok_and(|said| *said == Some(true));
                if instrumental {
                    return (None, false);
                }
                foreseen();
            }
            (hit.map(|hit| hit.document), failed)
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
        let is_the_song = |document: &LyricDocument, sure: u8| {
            let named = same_title(&track.title, &document.track_title, &[&track.artist, &document.artist]) && request_title_vouches_for_doc_artist(&track.title, &document.artist);
            sure == 2 || evidence(track, &document.artist, named) == 2
        };
        let sings = |(document, sure): &(LyricDocument, u8)| {
            let same_length = document.length_ms.is_some() && track.duration_ms.is_some() && document.times_are_of(track.duration_ms);
            is_the_song(document, *sure) && same_length && sings_its_title(&track.title, &track.artist, document)
        };
        let netease = netease_hit.and_then(stands).filter(|standing| !instrumental || sings(standing));
        // Whether the text was chosen among several, and whether who was yet to speak of them did.
        let (mut among, mut open) = (false, false);
        let selected = match (netease, lrclib_doc) {
            // Two texts: the surer one, and between two as sure the more complete.
            (Some((netease, netease_sure)), Some(((lrclib, lrclib_sure), _)))
                if lyrics_text_overlap_score(&netease, &lrclib) < 0.3 && (netease_sure, netease.lines.len()) > (lrclib_sure, lrclib.lines.len()) =>
            {
                Some(netease)
            }
            (netease, Some(((lrclib, lrclib_sure), others))) => {
                let timed = |document: &LyricDocument| document.times_are_of(track.duration_ms);
                // One text, as sure: the one with the times of the recording that plays. The length chooses between two clocks,
                // never between two songs, and only when NetEase says its own. Otherwise LRCLIB's times are the better ones.
                let better_times = netease.as_ref().is_some_and(|(netease, sure)| {
                    *sure >= lrclib_sure && netease.length_ms.is_some() && timed(netease) && !timed(&lrclib) && lyrics_text_overlap_score(netease, &lrclib) >= SAME_TEXT
                });
                let witness = netease.as_ref().map(|(document, _)| document.clone());
                let sure = others.into_iter().filter(|(_, sure)| *sure >= lrclib_sure).map(|(document, _)| document);
                let mut others: Vec<LyricDocument> = sure.collect();
                let (shown, untimed) = match netease {
                    Some((netease, _)) if better_times => (netease, Some(lrclib)),
                    netease => {
                        others.extend(netease.filter(|(document, sure)| is_the_song(document, *sure)).map(|(document, _)| document));
                        (lrclib, None)
                    }
                };
                // The other texts with times as good. LRCLIB's come first, whose times are the better ones.
                others.retain(|document| document.synced >= shown.synced && (timed(document) || !timed(&shown)));
                // The times alone do not put a text written wrong in the place of LRCLIB's: the captions or the audio give it the times.
                others.extend(untimed);
                let told = |ytm: &Option<(Option<LyricDocument>, bool)>| {
                    let sources = Sources { ytm: ytm.as_ref().and_then(|(document, _)| document.as_ref()), netease: witness.as_ref() };
                    wording::best(track, &shown, &others.iter().collect::<Vec<_>>(), sources)
                };
                let mut best = told(&last);
                if best.disputed && last.is_none() {
                    // YouTube Music's text of this very video is asked for already: only now is it waited for.
                    last = timeout_at(start + self.budget.saturating_sub(TO_BE_SHOWN), &mut ytm).await.ok();
                    best = told(&last);
                }
                open = best.disputed && (netease_failed || last.as_ref().is_none_or(|(_, failed)| *failed));
                among = best.better.is_some();
                Some(best.better.map(|at| others.swap_remove(at)).unwrap_or(shown))
            }
            (netease, None) => netease.map(|(document, _)| document),
        };

        // What was kept stands where the sources did not all answer now, or have nothing any more: that they had it is no less true.
        let complete = !lrclib_unanswered && !lrclib_failed && !netease_failed && !open;
        if let Some(before) = before.filter(|_| !instrumental && (selected.is_none() || !complete)) {
            if complete {
                self.keep(track, &LyricDocument { chosen_by: wording::RULE, ..before.clone() }).await;
            }
            return done(Some(before), ResolutionOrigin::Cache);
        }
        match selected {
            Some(doc) if doc.source == "lrclib" || among => {
                let doc = LyricDocument { chosen_by: wording::RULE, ..doc };
                let origin = if doc.source == "lrclib" { ResolutionOrigin::Lrclib } else { ResolutionOrigin::NetEase };
                // Shown, and asked for again the next time, when better ones may exist: what is kept is never asked for again.
                if !lrclib_unanswered && !open {
                    self.keep(track, &doc).await;
                }
                done(Some(doc), origin)
            }
            Some(doc) => done(Some(doc), ResolutionOrigin::NetEase),
            None => {
                let (document, _) = if let Some(last) = last { last } else { ytm.await };
                let origin = if document.is_some() { ResolutionOrigin::Ytm } else { ResolutionOrigin::NotFound };
                Resolution { provider_failed: !instrumental && (lrclib_failed || netease_failed), ..done(document, origin) }
            }
        }
    }

    async fn keep(&self, track: &LyricsTrackRequest, document: &LyricDocument) {
        let (cache, track, document) = (self.cache.clone(), track.clone(), document.clone());
        if let Some(Err(error)) = disk::off_thread(move || cache.put(&track, &document)).await {
            tracing::warn!(%error, "cannot keep the lyrics");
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
