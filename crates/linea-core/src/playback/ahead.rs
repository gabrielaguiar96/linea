//! The next song of Linea's own player, made ready before it begins: its lyrics, which go in the cache they are always looked
//! for in, its cover, and what the lyrics say in the person's language. Only that: its audio and its words are its session's, once it plays. No other player says what
//! comes next, so nothing is made ready of theirs.
//!
//! It never changes what is on the screen: the track's change has one owner ([`super::PlaybackHub::tick`]), which finds here
//! only answers that come sooner.
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::hub::{request_of, since, CoverOwner, SyncTask};
use super::translation::{Target, TranslationProvider, TranslationRequest};
use crate::artwork::{ArtworkProvider, PictureAhead};
use crate::lyrics::Resolver;
use crate::player::NextUp;
use crate::types::LyricsTrackRequest;

/// How long the song that plays has had all it needs before the next one is looked for: its picture is still on its way to
/// the page, and a person going from song to song asks for none of the ones in between.
pub(crate) const AHEAD_AFTER: Duration = Duration::from_secs(1);

/// What is to be ready of a song: exactly what will be asked for once it plays, or it would be ready for nobody.
#[derive(Clone, PartialEq)]
pub(super) struct Wanted {
    request: LyricsTrackRequest,
    title: String,
    artist: String,
    cover: CoverOwner,
    translate: Option<Target>,
}

impl Wanted {
    /// `None` for a song that does not say yet all its lyrics are looked for with: without its length, nothing says whether the
    /// times found are its own, and what is kept is never asked for again.
    pub(super) fn of(next: NextUp, translate: Option<Target>) -> Option<Self> {
        let NextUp { track, pair, picture } = next;
        let request = request_of(&track, pair.as_ref());
        if track.artist.trim().is_empty() || request.duration_ms.is_none_or(|length| length == 0) {
            return None;
        }
        Some(Self { request, title: track.title, artist: track.artist, cover: CoverOwner::of(picture), translate })
    }
}

/// Who gives what is made ready: the ones the hub asks for the song that plays.
#[derive(Clone)]
pub(super) struct Givers {
    pub(super) resolver: Arc<Resolver>,
    pub(super) artwork: Option<Arc<dyn ArtworkProvider>>,
    pub(super) pictures: Option<Arc<dyn PictureAhead>>,
    pub(super) translation: Option<Arc<dyn TranslationProvider>>,
}

/// The one song that is made ready, or was.
#[derive(Default)]
pub(super) struct Ahead {
    wanted: Option<Wanted>,
    /// Dropped, it stops where it is.
    task: Option<SyncTask>,
}

impl Ahead {
    /// `wanted` is the song to have ready now, if any. The same one as before goes on, or is ready; what was on its way for
    /// any other stops.
    pub(super) fn wants(&mut self, wanted: Option<Wanted>, givers: &Givers) {
        if self.wanted == wanted {
            return;
        }
        self.task = None;
        self.task = wanted.clone().map(|wanted| SyncTask::of(tokio::spawn(get_ready(wanted, givers.clone()))));
        self.wanted = wanted;
    }
}

/// Once, whatever comes of it: a song whose lyrics did not come is looked for again as it plays, as any other.
async fn get_ready(wanted: Wanted, givers: Givers) {
    tokio::time::sleep(AHEAD_AFTER).await;
    let started = Instant::now();
    let lyrics = givers.resolver.resolve(&wanted.request).await;
    let url = match (wanted.cover, &givers.artwork) {
        (CoverOwner::Song(art), _) => Some(art),
        (CoverOwner::Catalog { or }, Some(artwork)) => artwork.cover(&wanted.title, &wanted.artist).await.ok().and_then(|cover| cover.or(or)),
        (CoverOwner::Catalog { .. }, None) => None,
    };
    if let Some((pictures, url)) = givers.pictures.as_ref().zip(url.as_ref()) {
        pictures.get_ready(url).await;
    }
    tracing::info!(ms = since(started), lyrics = ?lyrics.origin, cover = url.is_some(), "the next song was looked for");
    // The last: it may take seconds, and the song has all it needs to begin without it.
    if let (Some(provider), Some(target), Some(document)) = (&givers.translation, wanted.translate, &lyrics.document) {
        if let Some(request) = TranslationRequest::of(document, target).ok().filter(|request| provider.speaks(request.language, target)) {
            provider.translate(&request).await;
        }
    }
}
