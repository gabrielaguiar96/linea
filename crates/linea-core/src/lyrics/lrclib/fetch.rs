// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/fetch.rs
use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::Poll;
use std::time::Duration;

use tokio::time::Instant;

use super::super::guards::{artist_verdict, Verdict};
use super::super::netease::filter_metadata_lines;
use super::super::provider::ProviderHit;
use super::super::resolve::PROVIDER_BUDGET;
use super::super::{parse_lrc_lines, LyricDocument, LyricsTrackRequest};
use super::client::{search, song, Search};
use super::conversion::response_to_document;
use super::normalizer::{artist_candidates, as_it_came, artists_together, cleaned_featured_artists, other_names, searches, title_candidates};
use super::scoring::best_search_response;
use super::types::{LrcLibError, LrcLibLyricsResponse};
use crate::artist::credits_another;
use crate::text::{has_name, has_other_letters, main_script, words};
use crate::track_normalization::same_title;
use crate::types::strip_parenthetical_feature;

/// How many of the names the song may go by are asked for, the most specific first.
const MAX_TITLES: usize = 3;

/// The longest song LRCLIB takes a question about: a longer length is an error for it (HTTP 400), which would pass for an answer
/// that never comes.
const LONGEST_MS: u64 = 3_600_000;
/// A shorter one is no song's: the player has not read it yet.
const SHORTEST_MS: u64 = 1_000;

/// How long lyrics that were found wait, at most, for the other answers under the same names: they were all asked at once.
/// Lyrics that came late wait less, or nothing ([`LATEST`]). The search comes 300 to 400 ms after the names on a good day (2026-12-29),
/// and without it NetEase is waited for (`super::super::resolve`), which takes longer than this.
const OTHER_WAIT: Duration = Duration::from_millis(1_000);

/// Since the first question, the last moment for lyrics that were found to wait for anything: past [`PROVIDER_BUDGET`] they are lost.
const LATEST: Duration = PROVIDER_BUDGET.saturating_sub(Duration::from_millis(500));

/// Two lines that start this near do so at the same time.
const SAME_TIME_MS: u64 = 1_000;

/// Production LRCLIB.
pub const LRCLIB_BASE_URL: &str = "https://lrclib.net";

/// The track's lyrics in LRCLIB. Each name the song may go by is asked for with its artist (`/api/get`), and only when none
/// is there is it searched for. Found nothing with a question unanswered (network, HTTP 429 or 5xx, bad JSON) is an `Err`:
/// the lyrics may exist, so the caller can try again.
pub async fn fetch_lyrics(base_url: &str, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, LrcLibError> {
    let primary = artist_candidates(track).first().cloned().unwrap_or_default();
    let started = Instant::now();
    let (mut failure, mut instrumental) = (None, false);
    let mut translated = None;
    // The songs its names had, where the search is to choose.
    let mut by_name: Vec<LrcLibLyricsResponse> = Vec::new();
    // The other texts the song has there, which its names alone may not find: asked for along with it. Where there is no song by its
    // names it is the first of the searches, when they are the same.
    let mut asked = searches(track);
    let beside = asked.first().map(without_guests);
    let mut texts = beside.as_ref().map(|beside| Later::new(search(base_url, track, beside)));
    if !primary.is_empty() {
        for (i, title) in title_candidates(&track.title, &track.artist).iter().take(MAX_TITLES).enumerate() {
            // The length is LRCLIB's own test of the recording (2 s either way), and the player's is a video's, which may
            // be longer than the song: it is asked with it and without it, and the one that agrees is preferred.
            let duration_ms = track.duration_ms.filter(|length| i == 0 && (SHORTEST_MS..=LONGEST_MS).contains(length));
            let mut asked: Vec<_> = questions(track, title, &primary, duration_ms).into_iter().map(|(artist, length)| (artist, title.clone(), length)).collect();
            if i == 0 {
                // The other names come after the likeliest of each length, and are asked for at the same time.
                for (artist, title) in other_names(track) {
                    asked.push((artist.clone(), title.clone(), None));
                    if duration_ms.is_some() {
                        let with_length = asked.iter().take_while(|(_, _, length)| length.is_some()).count();
                        asked.insert(with_length, (artist, title, duration_ms));
                    }
                }
                // What the player says comes before what its title may say.
                if let Some((artist, title)) = as_it_came(track) {
                    let lengths = duration_ms.map(Some).into_iter().chain([None]);
                    asked.splice(0..0, lengths.map(|length| (artist.clone(), title.clone(), length)).collect::<Vec<_>>());
                }
                let mut once = Vec::new();
                asked.retain(|question| !once.contains(question) && { once.push(question.clone()); true });
            }
            let lengths: Vec<Option<u64>> = asked.iter().map(|(_, _, length)| *length).collect();
            let asked = asked.into_iter().map(|(artist, title, duration_ms)| {
                let answer = async move { song(base_url, track, &title, &artist, duration_ms).await };
                Box::pin(answer) as Pin<Box<dyn Future<Output = _> + Send>>
            });
            let mut round = Round { beside: texts.take(), ..Round::new(asked.collect()) };
            match round.first(&mut failure, &mut instrumental).await {
                Some(found) => {
                    let by = (Instant::now() + OTHER_WAIT).min(started + LATEST);
                    let (own_ms, told) = round.own_length(&found, &lengths, by).await;
                    let (disputed, heard) = round.disputes(&found, by).await;
                    let told = told && heard;
                    // Its title says the song is not in English, or it is there in two scripts under these names: the search
                    // knows what is sung.
                    if has_other_letters(&found.track_name) && may_be_translated(&found) || disputed {
                        translated = Some((found, own_ms, told));
                        by_name = round.songs().cloned().collect();
                        texts = round.beside.take();
                        break;
                    }
                    let (searched, all) = round.searched(by).await;
                    let named = |song: &LrcLibLyricsResponse| round.songs().any(|asked| asked.id == song.id);
                    let songs = round.songs().chain(searched.iter().filter(|song| of_the_song(track, &found, song)));
                    let others = other_texts(&found, songs, |song| own_length(song, round.songs()), |song| named(song) || is_exact(track, song));
                    return Ok(hit(found, own_ms, true, failure.is_some() || !told || !all).map(|hit| ProviderHit { others, ..hit }));
                }
                None => texts = round.beside.take(),
            }
        }
    }

    // The one beside the names is on its way, or was answered.
    let first = texts.filter(|_| asked.first() == beside.as_ref()).inspect(|_| drop(asked.remove(0)));
    let first = first.into_iter().map(|texts| Box::pin(texts.answer()) as Pin<Box<dyn Future<Output = _> + Send>>);
    let others = asked.iter().map(|asked| Box::pin(search(base_url, track, asked)) as Pin<Box<dyn Future<Output = _> + Send>>);
    let mut answers: Vec<Pin<Box<dyn Future<Output = Songs> + Send>>> = first.chain(others).collect();
    let mut found: Vec<LrcLibLyricsResponse> = Vec::new();
    // Lyrics already found are not lost to a slow search: what is there in time decides, and is asked for again the next time.
    let answers = answers_by(&mut answers, translated.is_some().then_some(started + LATEST)).await;
    let searched = answers.iter().all(Option::is_some);
    for answer in answers.into_iter().flatten() {
        match answer {
            Ok(songs) => found.extend(songs.into_iter().filter(|song| !found.iter().any(|other| other.id == song.id)).collect::<Vec<_>>()),
            Err(error) => failure = Some(error),
        }
    }
    // Of either answer, the other texts of its song are in both.
    let others_of = |song: &LrcLibLyricsResponse| {
        let named = |song: &LrcLibLyricsResponse| by_name.iter().any(|asked| asked.id == song.id);
        let same_song = || by_name.iter().chain(found.iter().filter(|other| !named(other))).filter(|other| of_the_song(track, song, other));
        other_texts(song, same_song(), |song| own_length(song, same_song()), |song| named(song) || is_exact(track, song))
    };
    let best = best_search_response(track, found.clone()).and_then(|song| {
        let own_ms = own_length(&song, found.iter().filter(|other| of_the_song(track, &song, other)));
        let exact = is_exact(track, &song);
        hit(song.clone(), own_ms, exact, failure.is_some() || !searched).map(|hit| (song, hit))
    });
    if let Some((found, own_ms, told)) = translated.filter(|(found, ..)| best.as_ref().is_none_or(|(_, hit)| !hit.exact || main_script(&hit.document.text()) == script_of(found))) {
        let others = others_of(&found);
        return Ok(hit(found, own_ms, true, failure.is_some() || !told || !searched).map(|hit| ProviderHit { others, ..hit }));
    }
    // Under the very title and artist, it has no words: what else has some is another version, with who sings it.
    if instrumental && best.as_ref().is_none_or(|(_, hit)| !hit.exact || credits_another(&hit.document.artist, &track.title, &[&track.artist])) {
        return Ok(Some(ProviderHit { exact: true, instrumental, ..Default::default() }));
    }
    match (best, failure) {
        (None, Some(error)) => Err(error),
        (best, _) => Ok(best.map(|(song, hit)| ProviderHit { others: others_of(&song), ..hit })),
    }
}

/// `asked` without the guests a title credits, which only some of a song's records do.
fn without_guests(asked: &Search) -> Search {
    match asked {
        Search::Words(text) => Search::Words(strip_parenthetical_feature(text)),
        title => title.clone(),
    }
}

/// Whether `other`, which a search found along with `song`, is the same one: a search finds other artists' songs too.
fn of_the_song(track: &LyricsTrackRequest, song: &LrcLibLyricsResponse, other: &LrcLibLyricsResponse) -> bool {
    let artists = [song.artist_name.as_str(), &other.artist_name, &track.artist];
    artist_verdict(artists[0], artists[1]) != Verdict::Different && same_title(&song.track_name, &other.track_name, &artists)
}

/// The title and the artist asked for, as in `/api/get`, whatever else the names say.
fn is_exact(track: &LyricsTrackRequest, song: &LrcLibLyricsResponse) -> bool {
    same_title(&track.title, &song.track_name, &[&track.artist, &song.artist_name]) && artist_verdict(&track.artist, &song.artist_name) != Verdict::Different
}

/// `own_ms` is the length of the recording the times of `song` are of ([`own_length`]).
fn hit(song: LrcLibLyricsResponse, own_ms: Option<u64>, exact: bool, unanswered: bool) -> Option<ProviderHit> {
    let duration_ms = song.duration_ms();
    let document = LyricDocument { length_ms: own_ms, ..response_to_document(song, "lrclib")? };
    Some(ProviderHit { document, exact, duration_ms, unanswered, instrumental: false, others: Vec::new() })
}

/// The texts of `found`'s song among `songs` that are not its own, each once, however many times it was sent: in its record whose
/// length is the nearest to `found`'s. `own_ms` is told of them by the same songs as of `found`.
fn other_texts<'a>(
    found: &LrcLibLyricsResponse,
    songs: impl Iterator<Item = &'a LrcLibLyricsResponse>,
    own_ms: impl Fn(&LrcLibLyricsResponse) -> Option<u64>,
    exact: impl Fn(&LrcLibLyricsResponse) -> bool,
) -> Vec<ProviderHit> {
    let wording = |hit: &ProviderHit| words(&hit.document.text());
    let mut said: Vec<Vec<String>> = hit(found.clone(), None, true, false).iter().map(wording).collect();
    let mut others = Vec::new();
    let mut songs: Vec<_> = songs.filter(|song| song.id != found.id).collect();
    songs.sort_by_key(|song| song.duration_ms().zip(found.duration_ms()).map_or(u64::MAX, |(own, other)| own.abs_diff(other)));
    for song in songs {
        let Some(mut other) = hit(song.clone(), None, exact(song), false) else { continue };
        let words = wording(&other);
        if !said.contains(&words) {
            said.push(words);
            other.document.length_ms = own_ms(song);
            others.push(other);
        }
    }
    others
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

type Answer = Result<Option<LrcLibLyricsResponse>, LrcLibError>;

/// What `/api/search` answers.
type Songs = Result<Vec<LrcLibLyricsResponse>, LrcLibError>;

/// A question whose answer is for later: it goes on while others are waited for.
struct Later<'a> {
    asked: Pin<Box<dyn Future<Output = Songs> + Send + 'a>>,
    answer: Option<Songs>,
}

impl<'a> Later<'a> {
    fn new(asked: impl Future<Output = Songs> + Send + 'a) -> Self {
        Self { asked: Box::pin(asked), answer: None }
    }

    fn poll(&mut self, cx: &mut std::task::Context) {
        if self.answer.is_none() {
            if let Poll::Ready(answer) = self.asked.as_mut().poll(cx) {
                self.answer = Some(answer);
            }
        }
    }

    async fn answer(self) -> Songs {
        match self.answer {
            Some(answer) => answer,
            None => self.asked.await,
        }
    }
}

/// Questions asked all at once, in the order their answers are preferred.
struct Round<'a> {
    asked: Vec<Asked<'a>>,
    answers: Vec<Option<Answer>>,
    /// Asked along with them, and waited for only by who asks for it ([`Self::searched`]).
    beside: Option<Later<'a>>,
}

impl<'a> Round<'a> {
    fn new(asked: Vec<Asked<'a>>) -> Self {
        let answers = asked.iter().map(|_| None).collect();
        Self { asked, answers, beside: None }
    }

    /// Waits until the answers there are will `do`, or are all there.
    async fn until(&mut self, will_do: impl Fn(&[Option<Answer>]) -> bool) {
        let Self { asked, answers, beside } = self;
        poll_fn(|cx| {
            for (question, answer) in asked.iter_mut().zip(answers.iter_mut()).filter(|(_, answer)| answer.is_none()) {
                if let Poll::Ready(answered) = question.as_mut().poll(cx) {
                    *answer = Some(answered);
                }
            }
            if let Some(beside) = beside {
                beside.poll(cx);
            }
            if answers.iter().all(Option::is_some) || will_do(answers) { Poll::Ready(()) } else { Poll::Pending }
        })
        .await
    }

    /// The first answer in the order of the questions that has lyrics, as soon as those before it have none; one that may be a
    /// translation ([`may_be_translated`]) only when no other has. The error of one before it, or of any when none has lyrics,
    /// is kept in `failure`: a better answer may exist; and that one is there with no words, in `instrumental`.
    async fn first(&mut self, failure: &mut Option<LrcLibError>, instrumental: &mut bool) -> Option<LrcLibLyricsResponse> {
        let sung = |answer: &Option<Answer>| matches!(answer, Some(Ok(Some(song))) if has_lyrics(song) && !may_be_translated(song));
        self.until(|answers| answers.iter().find(|answer| answer.is_none() || sung(answer)).is_none_or(Option::is_some)).await;
        *instrumental |= self.songs().any(|song| song.instrumental);
        let first = self.answers.iter().position(sung);
        let before = first.unwrap_or(self.answers.len());
        if let Some(at) = self.answers[..before].iter().rposition(|answer| matches!(answer, Some(Err(_)))) {
            if let Some(Err(error)) = self.answers[at].replace(Ok(None)) {
                *failure = Some(error);
            }
        }
        match first {
            Some(at) => self.answers[at].as_ref()?.as_ref().ok()?.clone(),
            None => self.songs().find(|song| has_lyrics(song)).cloned(),
        }
    }

    /// What the search beside them found, waited for until `by`, and whether it was answered.
    async fn searched(&mut self, by: Instant) -> (Vec<LrcLibLyricsResponse>, bool) {
        let Some(beside) = &mut self.beside else { return (Vec::new(), true) };
        let answered = poll_fn(|cx| {
            beside.poll(cx);
            if beside.answer.is_some() { Poll::Ready(()) } else { Poll::Pending }
        });
        let _ = tokio::time::timeout_at(by, answered).await;
        match beside.answer.take() {
            Some(Ok(songs)) => (songs, true),
            _ => (Vec::new(), false),
        }
    }

    fn songs(&self) -> impl Iterator<Item = &LrcLibLyricsResponse> + Clone {
        self.answers.iter().flatten().filter_map(|answer| answer.as_ref().ok()?.as_ref())
    }

    /// Whether the song `found` is there in another script too, under the same names: one of the two is a translation, or how it
    /// reads ("Zenzenzense" by RADWIMPS). What a title in another alphabet has in that alphabet is what is sung.
    /// The others were asked at the same time, and are waited for until `by`; and whether they were all heard.
    async fn disputes(&mut self, found: &LrcLibLyricsResponse, by: Instant) -> (bool, bool) {
        if has_other_letters(&found.track_name) && script_of(found) != main_script("a") {
            return (false, true);
        }
        let artists = [found.artist_name.as_str()];
        let another = |answer: &Option<Answer>| matches!(answer, Some(Ok(Some(other))) if has_lyrics(other) && script_of(other) != script_of(found) && same_title(&found.track_name, &other.track_name, &artists));
        let _ = tokio::time::timeout_at(by, self.until(|answers| answers.iter().any(another))).await;
        let disputed = self.answers.iter().any(another);
        (disputed, disputed || self.answers.iter().all(|answer| matches!(answer, Some(Ok(_)))))
    }

    /// [`own_length`] of `found` against the same song asked for without its length, and whether that was answered: `by`
    /// then, or it is as `found` says, for now.
    async fn own_length(&mut self, found: &LrcLibLyricsResponse, lengths: &[Option<u64>], by: Instant) -> (Option<u64>, bool) {
        if times_of(found).is_none() {
            return (found.duration_ms(), true);
        }
        let told = |answers: &[Option<Answer>]| {
            let mut of_any_length = answers.iter().zip(lengths).filter(|(_, length)| length.is_none()).map(|(answer, _)| answer);
            // The very song found says nothing new: only a shorter one with its times does.
            let shorter = |answer: &Option<Answer>| matches!(answer, Some(Ok(Some(song))) if song.duration_ms() < found.duration_ms() && own_length(found, [song].into_iter()) != found.duration_ms());
            of_any_length.clone().any(shorter) || of_any_length.all(|answer| matches!(answer, Some(Ok(_))))
        };
        let _ = tokio::time::timeout_at(by, self.until(told)).await;
        (own_length(found, self.songs()), told(&self.answers))
    }
}

/// The length of the recording the times of `found` are of. People send one song's lyrics again under the length of each clip
/// of it, with the times as they were: of the songs of `others` with those very times, they are of the shortest one that has
/// room for them.
fn own_length<'a>(found: &LrcLibLyricsResponse, others: impl Iterator<Item = &'a LrcLibLyricsResponse>) -> Option<u64> {
    let (Some(times), Some(length)) = (times_of(found), found.duration_ms()) else { return found.duration_ms() };
    let with_those_times = others.filter(|other| times_of(other).is_some_and(|other| same_times(&times, &other)));
    with_those_times.filter_map(LrcLibLyricsResponse::duration_ms).filter(|length| *length >= times[times.len() - 1]).chain([length]).min()
}

/// Whether two songs' lines start together: the first, the middle and the last. Neither is empty ([`times_of`]).
fn same_times(times: &[u64], other: &[u64]) -> bool {
    [0, 1, 2].iter().all(|half| times[(times.len() - 1) * half / 2].abs_diff(other[(other.len() - 1) * half / 2]) <= SAME_TIME_MS)
}

/// When the lines of `song` start; `None` when it has no times.
fn times_of(song: &LrcLibLyricsResponse) -> Option<Vec<u64>> {
    // Who wrote it is told before the first line, in some of them.
    let times: Vec<u64> = filter_metadata_lines(parse_lrc_lines(song.synced_lyrics.as_deref()?)).iter().filter_map(|line| line.timestamp_ms).collect();
    (!times.is_empty()).then_some(times)
}

/// Lyrics in the Latin alphabet of a song whose title or artist is written in another: people send its translation, or how it
/// reads, under the same names ("Pretender" by "Official髭男dism"). It may also be a song they sing in English.
fn may_be_translated(song: &LrcLibLyricsResponse) -> bool {
    (has_other_letters(&song.track_name) || has_other_letters(&song.artist_name)) && script_of(song) == main_script("a")
}

/// The script most of its lyrics are in.
fn script_of(song: &LrcLibLyricsResponse) -> Option<u32> {
    main_script(song.synced_lyrics.as_deref().or(song.plain_lyrics.as_deref()).unwrap_or_default())
}

fn has_lyrics(song: &LrcLibLyricsResponse) -> bool {
    response_to_document(song.clone(), "lrclib").is_some()
}

/// Every answer, all asked at once; `by` a moment, when there is one, those there are.
async fn answers_by<T, F: Future<Output = T> + ?Sized>(asked: &mut [Pin<Box<F>>], by: Option<Instant>) -> Vec<Option<T>> {
    let mut answers: Vec<Option<T>> = asked.iter().map(|_| None).collect();
    let all = poll_fn(|cx| {
        for (question, answer) in asked.iter_mut().zip(&mut answers).filter(|(_, answer)| answer.is_none()) {
            if let Poll::Ready(answered) = question.as_mut().poll(cx) {
                *answer = Some(answered);
            }
        }
        if answers.iter().all(Option::is_some) { Poll::Ready(()) } else { Poll::Pending }
    });
    match by {
        Some(by) => drop(tokio::time::timeout_at(by, all).await),
        None => all.await,
    }
    answers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(id: i64, seconds: f64) -> LrcLibLyricsResponse {
        serde_json::from_value(serde_json::json!({ "id": id, "trackName": "Glass Bee", "artistName": "Mara Vale", "duration": seconds, "syncedLyrics": "[00:10.00] walking\n[00:50.00] home" })).unwrap()
    }

    fn by(started: Instant) -> Instant {
        (Instant::now() + OTHER_WAIT).min(started + LATEST)
    }

    fn after(ms: u64, answer: Answer) -> Asked<'static> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            answer
        })
    }

    /// The song as long as what plays (217 s) comes `first` ms after it was asked for, and `other`, asked for without a length,
    /// `then`: the length of the recording the times are said to be of, whether that is told, and when.
    async fn told(first: u64, then: u64, other: Answer) -> (Option<u64>, bool, u64) {
        let started = Instant::now();
        let mut round = Round::new(vec![after(first, Ok(Some(kept(1, 217.0)))), after(then, other)]);
        let found = round.first(&mut None, &mut false).await.unwrap();
        assert_eq!(found.id, 1);
        let (own, told) = round.own_length(&found, &[Some(217_000), None], by(started)).await;
        (own, told, started.elapsed().as_millis() as u64)
    }

    #[tokio::test(start_paused = true)]
    async fn lyrics_wait_little_to_know_whose_their_times_are_and_never_too_late_to_be_shown() {
        let song = || Ok(Some(kept(2, 198.0)));
        assert_eq!(told(300, 100, song()).await, (Some(198_000), true, 300));
        assert_eq!(told(300, 600, song()).await, (Some(198_000), true, 600));
        assert_eq!(told(300, 600, Ok(None)).await, (Some(217_000), true, 600));
        assert_eq!(told(300, 5_000, song()).await, (Some(217_000), false, 1_300));
        assert_eq!(told(2_200, 5_000, song()).await, (Some(217_000), false, 2_300));
        assert_eq!(told(2_700, 5_000, song()).await, (Some(217_000), false, 2_700));
        let error = serde_json::from_str::<i64>("").unwrap_err();
        assert_eq!(told(300, 600, Err(LrcLibError::Request(crate::http::ReadError::Json(error)))).await, (Some(217_000), false, 600));
    }

    /// Of several questions with no length, one may have the very song found, and the next the shorter one its times are of.
    #[tokio::test(start_paused = true)]
    async fn the_same_song_again_says_nothing_of_whose_the_times_are() {
        let started = Instant::now();
        let mut round = Round::new(vec![after(100, Ok(Some(kept(1, 217.0)))), after(100, Ok(Some(kept(1, 217.0)))), after(300, Ok(Some(kept(2, 198.0))))]);
        let found = round.first(&mut None, &mut false).await.unwrap();
        assert_eq!(round.own_length(&found, &[Some(217_000), None, None], by(started)).await, (Some(198_000), true));
    }

    /// Who wrote the song is told before its first line, in some of them.
    #[test]
    fn the_credits_are_no_lines_of_the_song() {
        let mut credited = kept(2, 198.0);
        credited.synced_lyrics = Some(format!("[00:00.00] 作词 : Mara Vale\n[00:01.00] 作曲 : Mara Vale\n{}", credited.synced_lyrics.unwrap()));
        assert_eq!(own_length(&kept(1, 217.0), [credited].iter()), Some(198_000));
    }

    /// What may be a translation is only taken for the song's when every question is answered: to know whose its times are takes
    /// nothing more, and the search is not held.
    #[tokio::test(start_paused = true)]
    async fn a_translation_does_not_wait_to_know_whose_its_times_are() {
        let translated = |id, seconds| LrcLibLyricsResponse { track_name: "青い海".into(), ..kept(id, seconds) };
        let error = serde_json::from_str::<i64>("").unwrap_err();
        for last in [Ok(Some(translated(2, 198.0))), Ok(None), Err(LrcLibError::Request(crate::http::ReadError::Json(error)))] {
            let started = Instant::now();
            let mut round = Round::new(vec![after(100, Ok(Some(translated(1, 217.0)))), after(400, last)]);
            let found = round.first(&mut None, &mut false).await.unwrap();
            assert!(may_be_translated(&found));
            assert_eq!(started.elapsed().as_millis(), 400);
            round.own_length(&found, &[Some(217_000), None], by(started)).await;
            assert_eq!(started.elapsed().as_millis(), 400);
        }
    }
    /// How it reads may come first, and with no times: what is sung is on its way.
    #[tokio::test(start_paused = true)]
    async fn another_script_on_its_way_is_waited_for_a_little() {
        let reads = || LrcLibLyricsResponse { synced_lyrics: None, plain_lyrics: Some("umi made aruita".into()), ..kept(1, 217.0) };
        let sung = || LrcLibLyricsResponse { synced_lyrics: None, plain_lyrics: Some("海まで歩いた道".into()), ..kept(2, 198.0) };
        for (then, answer, disputed, ms) in [(300, Some(sung()), (true, true), 300), (300, None, (false, true), 300), (300, Some(reads()), (false, true), 300), (5_000, Some(sung()), (false, false), 1_100)] {
            let started = Instant::now();
            let mut round = Round::new(vec![after(100, Ok(Some(reads()))), after(then, Ok(answer))]);
            let found = round.first(&mut None, &mut false).await.unwrap();
            let by = by(started);
            assert_eq!(round.own_length(&found, &[Some(217_000), None], by).await, (Some(217_000), true));
            assert_eq!((round.disputes(&found, by).await, started.elapsed().as_millis()), (disputed, ms));
        }
    }
}
