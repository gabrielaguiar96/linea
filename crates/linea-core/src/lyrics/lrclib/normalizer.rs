// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/lrclib/normalizer.rs
use super::super::LyricsTrackRequest;
use super::client::Search;
use crate::artist::one_writing;
use crate::text::{script_runs, words};
use crate::types::strip_parenthetical_feature;
use crate::track_normalization::{
    clean_youtube_title, is_channel_artist, join_compound_surname, normalize_for_match, read_title, song_of, split_artist_title_parts, strip_all_parenthetical,
    strip_feature_suffix, strip_terminal_punctuation, strip_vevo_suffix, unquoted, without_recording, without_tempo, Reading,
};

/// The artists to look a track up by, the likeliest first.
pub(super) fn artist_candidates(track: &LyricsTrackRequest) -> Vec<String> {
    let mut candidates = Vec::new();
    let title = clean_youtube_title(&track.title);
    // The title's own artist: the channel's may be another, or have more than the artist in it ("Label and Artist").
    let (named, song, likely) = match read_title(&title, &track.artist) {
        Reading::Either { artist, song, likely } => (Some(artist), song, likely),
        Reading::Song { song, artist } => (artist, song, true),
    };
    let named = named.map(strip_feature_suffix);
    // As it is written: "NewJeans" and "OneRepublic" are no channel's words run together.
    let push = |candidates: &mut Vec<String>, artist: &str| {
        let artist = as_written(artist);
        push_unique_candidate(candidates, &one_writing(&artist, song));
        push_unique_candidate(candidates, &artist);
        push_unique_candidate(candidates, &strip_vevo_suffix(&artist));
    };
    // Of two that are the same artist, the one with nothing else in it: "Queen" and not "Live Aid and Queen Official", "Vaundy" and
    // not "Vaundy LIVE".
    let less = |artist: &str| crate::artist::same_artist(artist, &track.artist) && words(&strip_vevo_suffix(&track.artist)).len() < words(artist).len();
    if let Some(artist) = named.as_deref().filter(|artist| likely && !less(artist)) {
        push(&mut candidates, artist);
    }

    let came = strip_vevo_suffix(&track.artist);
    push(&mut candidates, &track.artist);
    if let Some(joined) = join_compound_surname(&came) {
        push_unique_candidate(&mut candidates, &joined);
    }
    push_unique_candidate(&mut candidates, &track.artist);
    push_featured_artist_candidates(&mut candidates, track, &cleaned_featured_artists(track));
    if let Some(artist) = &named {
        push(&mut candidates, artist);
    }

    candidates
}

/// The artist and the title the track is searched for in a catalog, as its title and its artist say them.
pub(in crate::lyrics) fn likeliest_name(track: &LyricsTrackRequest) -> (String, String) {
    let first = |candidates: Vec<String>| candidates.into_iter().next().unwrap_or_default();
    (first(artist_candidates(track)), first(title_candidates(&track.title, &track.artist)))
}

pub(super) fn cleaned_featured_artists(track: &LyricsTrackRequest) -> Vec<String> {
    track
        .featured_artists
        .iter()
        .map(|artist| strip_vevo_suffix(artist))
        .filter(|artist| !artist.trim().is_empty())
        .collect()
}

/// The song's artists as the catalogs that keep them together write them ("A & B, C"), guests included; `None` when that is
/// `artist` already.
pub(super) fn artists_together(track: &LyricsTrackRequest, artist: &str) -> Option<String> {
    let named = normalize_for_match(artist);
    let mut together = crate::guests::plain_joiner(artist).unwrap_or_else(|| artist.to_string());
    for guest in cleaned_featured_artists(track) {
        if !named.contains(&normalize_for_match(&guest)) {
            together = format!("{together}, {guest}");
        }
    }
    (together != artist).then_some(together)
}

fn push_featured_artist_candidates(
    candidates: &mut Vec<String>,
    track: &LyricsTrackRequest,
    featured_artists: &[String],
) {
    if featured_artists.is_empty() {
        return;
    }

    let primary = strip_vevo_suffix(&track.artist);
    let featured = featured_artists.join(" ");
    push_unique_candidate(candidates, &format!("{primary} {featured}"));
    push_unique_candidate(
        candidates,
        &format!("{primary}, {}", featured_artists.join(", ")),
    );
}

/// The artist and the title as the player gave them, where the title was read as somebody else's "Artist - Song": a song may have
/// a dash in its name, and what the player says is asked for before any part of it.
pub(super) fn as_it_came(track: &LyricsTrackRequest) -> Option<(String, String)> {
    let title = clean_youtube_title(&track.title);
    let artist = as_written(&track.artist);
    let read_as_two = matches!(read_title(&title, &track.artist), Reading::Either { likely: true, .. });
    (read_as_two && !artist.is_empty()).then(|| (artist, strip_feature_suffix(&title)))
}

/// The other artists and titles the track may be kept under, asked for along with the likeliest: under the artist's whole name,
/// where one writing of it is the likeliest, or where the title names another ("Rebecca Black - Waschesalon" by "rebecca"); as an "Artist: Song" where the title was not read as one; and without the recording its
/// title says ("Song - Remastered 2011").
pub(super) fn other_names(track: &LyricsTrackRequest) -> Vec<(String, String)> {
    let title = clean_youtube_title(&track.title);
    let came = as_written(&track.artist);
    let (artist, song, other) = match read_title(&title, &track.artist) {
        Reading::Either { likely: true, .. } => (came, title.as_str(), None),
        Reading::Either { artist, song, .. } => (came, title.as_str(), Some((as_written(artist), song))),
        Reading::Song { song, .. } => (artist_candidates(track).into_iter().next().unwrap_or_default(), song, None),
    };
    let studio = without_recording(song).map(|studio| (artist, studio));
    let names = studio.into_iter().chain(other).map(|(artist, song)| (artist, strip_feature_suffix(song)));
    let whole = (as_written(&track.artist), likeliest_name(track).1);
    std::iter::once(whole).chain(names).filter(|(artist, _)| !artist.is_empty()).collect()
}

/// `artist` without what makes a channel of it.
fn as_written(artist: &str) -> String {
    if is_channel_artist(artist) { strip_vevo_suffix(artist) } else { artist.to_string() }
}

/// What LRCLIB is searched for, all at once, two to five: the artist and the title, as read from what came; the title alone,
/// which finds the song kept under the artist's name in another script; the other names it may have ([`other_names`]); and a title
/// with marks its script may leave out, without them.
pub(super) fn searches(track: &LyricsTrackRequest) -> Vec<Search> {
    let titles = title_candidates(&track.title, &track.artist);
    let Some(title) = titles.first() else { return Vec::new() };
    let artists = artist_candidates(track);
    let named = |artist: &str, title: &str| format!("{artist} {title}").trim().to_string();
    let mut searches = vec![Search::Words(named(artists.first().map_or("", String::as_str), title)), Search::Title(title.clone())];
    let primary = artists.first().map_or("", String::as_str);
    // Under another writing of the artist, the title alone finds it.
    let others = other_names(track).into_iter().filter(|(artist, other)| artist == primary || other != title);
    searches.extend(as_it_came(track).into_iter().chain(others).map(|(artist, title)| Search::Words(named(&artist, &strip_parenthetical_feature(&title)))));
    searches.extend(crate::text::without_marks(title).map(Search::Title));
    let mut asked = Vec::new();
    searches.retain(|search| !asked.contains(search) && { asked.push(search.clone()); true });
    searches
}

/// The names the song may go by, the likeliest first.
pub(super) fn title_candidates(title: &str, artist: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let cleaned = clean_youtube_title(title);
    match read_title(&cleaned, artist) {
        Reading::Song { song, .. } => push_names(&mut candidates, song),
        Reading::Either { song, likely: true, .. } => {
            push_names(&mut candidates, song);
            if let Some((_, song)) = split_artist_title_parts(song).filter(|_| artist.trim().is_empty()) {
                push_names(&mut candidates, song);
            }
        }
        Reading::Either { song, .. } => {
            push_names(&mut candidates, &cleaned);
            push_names(&mut candidates, song);
        }
    }
    push_names(&mut candidates, &cleaned);
    push_unique_candidate(&mut candidates, title);
    candidates
}

/// The names of the song for who is sure of the artist: a catalog's song by `artist` is compared with these.
pub(super) fn titles_by(track: &LyricsTrackRequest, artist: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let cleaned = clean_youtube_title(&track.title);
    push_names(&mut candidates, song_of(&cleaned, &[&track.artist, artist]));
    push_names(&mut candidates, &cleaned);
    candidates
}

/// `song` without how fast it is played: without its guests, without what ends its sentence, as it is, without what is in brackets,
/// without the recording it says it is, and in each of its scripts.
fn push_names(candidates: &mut Vec<String>, song: &str) {
    let as_sung = without_tempo(song);
    let song = as_sung.as_deref().unwrap_or(song);
    if let Some(name) = unquoted(song) {
        push_unique_candidate(candidates, name);
    }
    let without_features = strip_feature_suffix(song);
    push_unique_candidate(candidates, &strip_terminal_punctuation(&without_features));
    push_unique_candidate(candidates, &without_features);
    push_unique_candidate(candidates, &strip_terminal_punctuation(song));
    push_unique_candidate(candidates, song);
    push_unique_candidate(candidates, &strip_all_parenthetical(song));
    if let Some(studio) = without_recording(song) {
        push_unique_candidate(candidates, studio);
        push_unique_candidate(candidates, &strip_all_parenthetical(studio));
    }
    let runs = script_runs(&strip_all_parenthetical(song));
    runs.iter().filter(|_| runs.len() > 1).for_each(|run| push_unique_candidate(candidates, run));
}

/// Add `candidate` to `candidates` if non-empty and not already present.
/// Trims leading/trailing whitespace, common dash separators, and
/// the quotes around the whole of it (not the last one of `Song - From "Film"`); **does not** trim terminal sentence punctuation
/// (`.`, `!`, `?`) because titles like "SHE DID IT AGAIN!" or
/// "Where are we?" are valid YouTube title candidates that must
/// round-trip through the LRCLIB lookup.
fn push_unique_candidate(candidates: &mut Vec<String>, candidate: &str) {
    let candidate = candidate
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim();
    let quoted = |quote: char| candidate.strip_prefix(quote)?.strip_suffix(quote).filter(|name| !name.contains(quote));
    let candidate = quoted('"').or_else(|| quoted('\'')).unwrap_or(candidate).trim();

    if !candidate.is_empty() && !candidates.iter().any(|existing| existing == candidate) {
        candidates.push(candidate.to_string());
    }
}

#[cfg(test)]
pub(super) fn public_title_candidates_for_test(title: &str) -> Vec<String> {
    title_candidates(title, "")
}

#[cfg(test)]
pub(super) fn public_artist_candidates_for_test(track: &LyricsTrackRequest) -> Vec<String> {
    artist_candidates(track)
}

#[cfg(test)]
pub(super) fn searches_for_test(track: &LyricsTrackRequest) -> Vec<Search> {
    searches(track)
}

/// Every name asked for `track`, whatever it is asked with.
#[cfg(test)]
pub(in crate::lyrics) fn names_for_test(track: &LyricsTrackRequest) -> usize {
    searches(track).len() + other_names(track).len() + as_it_came(track).iter().len() + titles_by(track, &track.artist).len()
}
