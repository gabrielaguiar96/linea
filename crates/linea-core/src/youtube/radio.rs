//! The songs a radio, an album, a playlist or a mix has, read from YouTube Music's `next` answer: the one
//! shape it gives all four in, asked by a playlist id ([`super::home::Opens::Collection`]) or, for the
//! radio, by the seed's.
use serde_json::Value;

use super::music::{described, kind_of, panel_in, video_type};
use super::{SearchError, SearchResult};

/// The entries of a queue that are no song, which the parser knows it may skip: the radio YouTube Music
/// offers after the last track of a list.
const SKIPPED_ENTRIES: [&str; 1] = ["automixPreviewVideoRenderer"];

/// The most that is read of one answer: a radio has 50, a long list a few hundred.
const MAX_SONGS: usize = 1_000;

/// The songs and videos of a `next` answer, in its order. With `seed` (a radio), without that video, which
/// the radio starts from; with `None`, every track of an album, a playlist or a mix. Live streams (no
/// length) and podcast episodes are left out.
/// - No `musicQueueRenderer`, or one whose content is no `playlistPanelRenderer`: `Changed`. One with no
///   content is what YouTube Music answers for a list it does not have: no songs.
/// - No song, and an entry the parser does not know: `Changed`, as in a search.
pub fn songs(answer: &Value, seed: Option<&str>) -> Result<Vec<SearchResult>, SearchError> {
    let queue = answer
        .pointer("/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer")
        .ok_or(SearchError::Changed)?;
    let Some(content) = queue.get("content") else { return Ok(Vec::new()) };
    let entries = content["playlistPanelRenderer"]["contents"].as_array().ok_or(SearchError::Changed)?;
    let mut songs = songs_of(entries)?;
    songs.retain(|song| Some(song.video_id.as_str()) != seed);
    Ok(songs)
}

/// The songs and videos of a `music/get_queue` answer, each with its other recording when it has one: with an account,
/// YouTube Music gives them together. No `queueDatas`: `Changed`.
pub fn described_songs(answer: &Value) -> Result<Vec<SearchResult>, SearchError> {
    let queue = answer["queueDatas"].as_array().ok_or(SearchError::Changed)?;
    songs_of(queue.iter().map(|data| &data["content"]))
}

/// No song, and an entry the parser does not know: `Changed`.
fn songs_of<'a>(entries: impl IntoIterator<Item = &'a Value>) -> Result<Vec<SearchResult>, SearchError> {
    let mut songs = Vec::new();
    let mut unknown = false;
    for entry in entries.into_iter().take(MAX_SONGS) {
        let Some(renderer) = panel_in(entry) else {
            unknown |= !SKIPPED_ENTRIES.iter().any(|known| entry.get(*known).is_some());
            continue;
        };
        let Some(video_type) = video_type(&renderer["navigationEndpoint"]["watchEndpoint"]) else {
            unknown = true;
            continue;
        };
        if let (Some(kind), Some((id, details))) = (kind_of(video_type), described(entry)) {
            songs.push(details.result(id, kind));
        }
    }
    if songs.is_empty() && unknown {
        return Err(SearchError::Changed);
    }
    Ok(songs)
}
