// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/fetch.rs
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::Poll;

use super::super::guards::{artist_verdict, Verdict};
use super::super::provider::ProviderHit;
use super::super::LyricsTrackRequest;
use super::client::{search, song};
use super::conversion::response_to_document;
use super::normalizer::{artist_candidates, artists_together, cleaned_featured_artists, searches, title_candidates};
use super::scoring::best_search_response;
use super::types::{LrcLibError, LrcLibLyricsResponse};
use crate::text::has_name;
use crate::track_normalization::same_title;

/// How many of the names the song may go by are asked for, the most specific first.
const MAX_TITLES: usize = 3;

/// Production LRCLIB.
pub const LRCLIB_BASE_URL: &str = "https://lrclib.net";

/// The track's lyrics in LRCLIB. Each name the song may go by is asked for with its artist (`/api/get`), and only when none
/// is there is it searched for. Found nothing with a question unanswered (network, HTTP 429 or 5xx, bad JSON) is an `Err`:
/// the lyrics may exist, so the caller can try again.
pub async fn fetch_lyrics(base_url: &str, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, LrcLibError> {
    let primary = artist_candidates(track).first().cloned().unwrap_or_default();
    let mut failure = None;
    if !primary.is_empty() {
        for (i, title) in title_candidates(&track.title).iter().take(MAX_TITLES).enumerate() {
            // The length is LRCLIB's own test of the recording (2 s either way), and the player's is a video's, which may
            // be longer than the song: it is asked with it and without it, and the one that agrees is preferred.
            let duration_ms = track.duration_ms.filter(|_| i == 0);
            let asked = questions(track, title, &primary, duration_ms).into_iter().map(|(artist, duration_ms)| {
                let answer = async move { song(base_url, track, title, &artist, duration_ms).await };
                Box::pin(answer) as Pin<Box<dyn Future<Output = _> + Send>>
            });
            match first_found(asked.collect(), &mut failure).await {
                Some(found) => return Ok(hit(found, true, failure.is_some())),
                None => continue,
            }
        }
    }

    let asked = searches(track);
    let mut answers = asked.iter().map(|asked| Box::pin(search(base_url, track, asked))).collect::<Vec<_>>();
    let mut found: Vec<LrcLibLyricsResponse> = Vec::new();
    for answer in join_all(&mut answers).await {
        match answer {
            Ok(songs) => found.extend(songs.into_iter().filter(|song| !found.iter().any(|other| other.id == song.id)).collect::<Vec<_>>()),
            Err(error) => failure = Some(error),
        }
    }
    let best = best_search_response(track, found).and_then(|song| {
        // The title and the artist asked for, as in `/api/get`, whatever else the names say.
        let exact = same_title(&track.title, &song.track_name) && artist_verdict(&track.artist, &song.artist_name) != Verdict::Different;
        hit(song, exact, failure.is_some())
    });
    match (best, failure) {
        (None, Some(error)) => Err(error),
        (best, _) => Ok(best),
    }
}

fn hit(song: LrcLibLyricsResponse, exact: bool, unanswered: bool) -> Option<ProviderHit> {
    let duration_ms = song.duration_ms();
    Some(ProviderHit { document: response_to_document(song, "lrclib")?, exact, duration_ms, unanswered })
}

/// The artist and the length `title` is asked for with, the preferred first. A song of several is kept under its artist as it
/// came, or under all of them. A title that does not say the guests may be the song's version for one voice: then who is
/// under all of them comes first, whatever the length.
fn questions(track: &LyricsTrackRequest, title: &str, artist: &str, duration_ms: Option<u64>) -> Vec<(String, Option<u64>)> {
    let guests = cleaned_featured_artists(track);
    let lengths: Vec<Option<u64>> = duration_ms.map(Some).into_iter().chain([None]).collect();
    let mut artists = vec![artist.to_string()];
    artists.extend(artists_together(track, artist));
    if !guests.is_empty() && !guests.iter().any(|guest| has_name(title, guest)) {
        artists.reverse();
        return artists.iter().flat_map(|artist| lengths.iter().map(|length| (artist.clone(), *length))).collect();
    }
    lengths.iter().flat_map(|length| artists.iter().map(|artist| (artist.clone(), *length))).collect()
}

/// One question, on its way.
type Asked<'a> = Pin<Box<dyn Future<Output = Result<Option<LrcLibLyricsResponse>, LrcLibError>> + Send + 'a>>;

/// Asks everything at once, and gives the first answer in the order of the questions that has lyrics, as soon as those before
/// it have none. The error of one before it, or of any when none has lyrics, is kept in `failure`: a better answer may exist.
async fn first_found(mut asked: Vec<Asked<'_>>, failure: &mut Option<LrcLibError>) -> Option<LrcLibLyricsResponse> {
    let mut answers: Vec<Option<Result<Option<LrcLibLyricsResponse>, LrcLibError>>> = asked.iter().map(|_| None).collect();
    poll_fn(|cx| {
        for (question, answer) in asked.iter_mut().zip(&mut answers).filter(|(_, answer)| answer.is_none()) {
            if let Poll::Ready(answered) = question.as_mut().poll(cx) {
                *answer = Some(answered.map(|song| song.filter(has_lyrics)));
            }
        }
        match answers.iter().find(|answer| !matches!(answer, Some(Ok(None) | Err(_)))) {
            Some(None) => Poll::Pending,
            _ => Poll::Ready(()),
        }
    })
    .await;
    for answer in answers.into_iter().flatten() {
        match answer {
            Ok(Some(song)) => return Some(song),
            Ok(None) => {}
            Err(error) => *failure = Some(error),
        }
    }
    None
}

fn has_lyrics(song: &LrcLibLyricsResponse) -> bool {
    response_to_document(song.clone(), "lrclib").is_some()
}

/// Every answer, all asked at once.
async fn join_all<T, F: Future<Output = T>>(asked: &mut [Pin<Box<F>>]) -> Vec<T> {
    let mut answers: Vec<Option<T>> = asked.iter().map(|_| None).collect();
    poll_fn(|cx| {
        for (question, answer) in asked.iter_mut().zip(&mut answers).filter(|(_, answer)| answer.is_none()) {
            if let Poll::Ready(answered) = question.as_mut().poll(cx) {
                *answer = Some(answered);
            }
        }
        if answers.iter().all(Option::is_some) { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    answers.into_iter().flatten().collect()
}
