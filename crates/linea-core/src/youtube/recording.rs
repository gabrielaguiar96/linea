//! The other recording of a song YouTube Music said it has none of: among what its search finds, the one that is the same
//! recording for sure ([`other_of`]). A wrong clip is worse than none.
use std::collections::HashMap;

use super::music::Details;
use super::{Pair, ResultKind, SAME_LENGTH_MS};
use crate::artist::{credits_another, same_artist};
use crate::guests::plain_guests;
use crate::track_normalization::{is_clip_label, remove_segments, split_artist_title_parts, BRACKETS};

/// The one of `described` that is the other recording of `video_id`: of the other kind, a song's official video or an
/// official video's song, by the same artists, under the same name and as long. With two that could be it there is none, and
/// whichever of the two asks, the song has that official video alone: two videos of a song, under one name and 1 s apart,
/// started 1.4 s apart (measured), and nothing says which is the clip.
pub(super) fn other_of(video_id: &str, described: &HashMap<String, Details>) -> Option<Pair> {
    let own = described.get(video_id)?;
    let own_kind = own.official?;
    let others = described.iter().filter_map(|(id, other)| Some((id, other, other.official.filter(|kind| *kind != own_kind)?)));
    let mut same = others.filter(|(_, other, _)| same_recording(own, other));
    let (id, other, kind) = same.next().filter(|_| same.next().is_none())?;
    let song = if kind == ResultKind::Song { other } else { own };
    let videos = described.values().filter(|one| one.official == Some(ResultKind::Video) && same_recording(song, one)).count();
    if videos != 1 {
        return None;
    }
    Some(Pair { video_id: id.clone(), kind, duration_ms: Some(other.duration_ms), thumbnail_url: other.thumbnail_url.clone(), segments: Vec::new() })
}

fn same_recording(one: &Details, other: &Details) -> bool {
    let (names, other_names) = (named(one), named(other));
    let (artists, other_artists) = (names.artists.as_str(), other_names.artists.as_str());
    one.duration_ms.abs_diff(other.duration_ms) <= SAME_LENGTH_MS
        && crate::text::same_name(&names.song, &other_names.song)
        && same_artist(artists, other_artists)
        && !credits_another(artists, "", &[other_artists])
        && !credits_another(other_artists, "", &[artists])
}

struct Named {
    song: String,
    /// Whoever is credited, the guests of the title too.
    artists: String,
}

/// The names of a song or a video, without what says only that it is the clip. Any other word on the recording stays in the
/// song's name ("(Live)", "(lyrics)", "- Remix"), and so makes it another one: `track_normalization::same_title`, which asks
/// whether two titles are of the same *song*, takes them all out.
fn named(details: &Details) -> Named {
    let title = BRACKETS.iter().fold(details.title.clone(), |title, (open, close)| remove_segments(&title, *open, *close, is_clip_label));
    let (title, guests) = plain_guests(title.trim());
    let title = crate::types::strip_parenthetical_feature(&title);
    let artists = std::iter::once(details.channel.clone()).chain(guests).collect::<Vec<_>>().join(", ");
    if let Some((artist, song)) = split_artist_title_parts(&title).filter(|(artist, _)| same_artist(artist, &details.channel)) {
        return Named { song: song.to_string(), artists: format!("{artists}, {artist}") };
    }
    Named { song: title, artists }
}
