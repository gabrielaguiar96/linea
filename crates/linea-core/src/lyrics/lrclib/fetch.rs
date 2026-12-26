// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/fetch.rs
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::Poll;

use super::super::guards::{artist_verdict, Verdict};
use super::super::provider::ProviderHit;
use super::super::LyricsTrackRequest;
use super::client::{search, song};
use super::conversion::response_to_document;
use super::normalizer::{artist_candidates, artists_together, cleaned_featured_artists, other_names, searches, title_candidates};
use super::scoring::best_search_response;
use super::types::{LrcLibError, LrcLibLyricsResponse};
use crate::artist::credits_another;
use crate::text::{has_name, has_other_letters, main_script};
use crate::track_normalization::same_title;

/// How many of the names the song may go by are asked for, the most specific first.
const MAX_TITLES: usize = 3;

/// The longest song LRCLIB takes a question about: a longer length is an error for it (HTTP 400), which would pass for an answer
/// that never comes.
const LONGEST_MS: u64 = 3_600_000;

/// Production LRCLIB.
pub const LRCLIB_BASE_URL: &str = "https://lrclib.net";

/// The track's lyrics in LRCLIB. Each name the song may go by is asked for with its artist (`/api/get`), and only when none
/// is there is it searched for. Found nothing with a question unanswered (network, HTTP 429 or 5xx, bad JSON) is an `Err`:
/// the lyrics may exist, so the caller can try again.
pub async fn fetch_lyrics(base_url: &str, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, LrcLibError> {
    let primary = artist_candidates(track).first().cloned().unwrap_or_default();
    let (mut failure, mut instrumental) = (None, false);
    let mut translated = None;
    if !primary.is_empty() {
        for (i, title) in title_candidates(&track.title, &track.artist).iter().take(MAX_TITLES).enumerate() {
            // The length is LRCLIB's own test of the recording (2 s either way), and the player's is a video's, which may
            // be longer than the song: it is asked with it and without it, and the one that agrees is preferred.
            let duration_ms = track.duration_ms.filter(|length| i == 0 && *length <= LONGEST_MS);
            let mut asked: Vec<_> = questions(track, title, &primary, duration_ms).into_iter().map(|(artist, length)| (artist, title.clone(), length)).collect();
            // The other names come after the likeliest of each length, and are asked for at the same time.
            for (artist, title) in other_names(track).into_iter().filter(|_| i == 0) {
                asked.push((artist.clone(), title.clone(), None));
                if duration_ms.is_some() {
                    let with_length = asked.iter().take_while(|(_, _, length)| length.is_some()).count();
                    asked.insert(with_length, (artist, title, duration_ms));
                }
            }
            let asked = asked.into_iter().map(|(artist, title, duration_ms)| {
                let answer = async move { song(base_url, track, &title, &artist, duration_ms).await };
                Box::pin(answer) as Pin<Box<dyn Future<Output = _> + Send>>
            });
            match first_found(asked.collect(), &mut failure, &mut instrumental).await {
                // Its title says the song is not in English: the search may have what is sung.
                Some(found) if has_other_letters(&found.track_name) && may_be_translated(&found) => {
                    translated = Some(found);
                    break;
                }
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
        let exact = same_title(&track.title, &song.track_name, &[&track.artist, &song.artist_name]) && artist_verdict(&track.artist, &song.artist_name) != Verdict::Different;
        hit(song, exact, failure.is_some())
    });
    if let Some(found) = translated.filter(|_| best.as_ref().is_none_or(|hit| main_script(&hit.document.text()) == main_script("a"))) {
        return Ok(hit(found, true, failure.is_some()));
    }
    // Under the very title and artist, it has no words: what else has some is another version, with who sings it.
    if instrumental && best.as_ref().is_none_or(|hit| !hit.exact || credits_another(&hit.document.artist, &[&track.artist, &track.title])) {
        return Ok(Some(ProviderHit { exact: true, instrumental, ..Default::default() }));
    }
    match (best, failure) {
        (None, Some(error)) => Err(error),
        (best, _) => Ok(best),
    }
}

fn hit(song: LrcLibLyricsResponse, exact: bool, unanswered: bool) -> Option<ProviderHit> {
    let duration_ms = song.duration_ms();
    Some(ProviderHit { document: response_to_document(song, "lrclib")?, exact, duration_ms, unanswered, instrumental: false })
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
/// it have none; one that may be a translation ([`may_be_translated`]) only when no other has. The error of one before it, or of any when none has lyrics, is kept in `failure`: a better answer may exist; and
/// that one is there with no words, in `instrumental`.
async fn first_found(mut asked: Vec<Asked<'_>>, failure: &mut Option<LrcLibError>, instrumental: &mut bool) -> Option<LrcLibLyricsResponse> {
    let mut answers: Vec<Option<Result<Option<LrcLibLyricsResponse>, LrcLibError>>> = asked.iter().map(|_| None).collect();
    poll_fn(|cx| {
        for (question, answer) in asked.iter_mut().zip(&mut answers).filter(|(_, answer)| answer.is_none()) {
            if let Poll::Ready(answered) = question.as_mut().poll(cx) {
                *instrumental |= matches!(&answered, Ok(Some(song)) if song.instrumental);
                *answer = Some(answered.map(|song| song.filter(has_lyrics)));
            }
        }
        let settled = |answer: &&Option<Result<Option<LrcLibLyricsResponse>, LrcLibError>>| match answer {
            Some(Ok(Some(song))) => !may_be_translated(song),
            Some(_) => false,
            None => true,
        };
        match answers.iter().find(settled) {
            Some(None) => Poll::Pending,
            _ => Poll::Ready(()),
        }
    })
    .await;
    let mut translated = None;
    for answer in answers.into_iter().flatten() {
        match answer {
            Ok(Some(song)) if may_be_translated(&song) => translated = translated.or(Some(song)),
            Ok(Some(song)) => return Some(song),
            Ok(None) => {}
            Err(error) => *failure = Some(error),
        }
    }
    translated
}

/// Lyrics in the Latin alphabet of a song whose title or artist is written in another: people send its translation, or how it
/// reads, under the same names ("Pretender" by "Official髭男dism"). It may also be a song they sing in English.
fn may_be_translated(song: &LrcLibLyricsResponse) -> bool {
    let lyrics = song.synced_lyrics.as_deref().or(song.plain_lyrics.as_deref()).unwrap_or_default();
    (has_other_letters(&song.track_name) || has_other_letters(&song.artist_name)) && main_script(lyrics) == main_script("a")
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
