//! The album cover by identity (title + artist), from the iTunes Search API. The UI gets it as a
//! `data:` URL: the CSP allows no remote image.
mod data_url;
mod itunes;
#[cfg(test)]
mod itunes_tests;
#[cfg(test)]
mod tests;

use async_trait::async_trait;

pub(crate) use data_url::{host_of, is_allowed};
pub use data_url::{artwork_data_url, artwork_data_url_also, default_artwork_dir, ArtworkFetchError, LocalImages};
pub use itunes::{ItunesArtwork, ITUNES_SEARCH_URL};

use crate::lyrics::ProviderError;

/// The song and the artist a cover is looked up by, from the title and artist a source reports. A
/// browser playing a YouTube video reports the video's title and its channel ("Harry Styles - Coming
/// Up Roses (Official Video)" by "HarryStylesVEVO"), which iTunes does not know; a music app
/// reports the song itself. One rule, with the core's own normalization:
/// - an artist in a channel's form (`…VEVO`, `… - Topic`) is the artist without it
///   (`strip_vevo_suffix`: "HarryStylesVEVO" is "Harry Styles"); any other artist is kept as it is
///   (a re-spaced "OneRepublic" would no longer match iTunes' "OneRepublic");
/// - a title that reads "Artist - Song" once its video labels are gone (`clean_youtube_title`,
///   `split_artist_title_parts`) gives the song, but only when that artist is the one reported
///   (case and spacing aside): "Here Comes the Sun - Remastered 2009" stays whole, and so does a TV
///   channel's upload of somebody else's song.
///
/// Otherwise the title goes as reported: the iTunes search drops its video label itself
/// (`itunes::itunes_search_term`).
pub(crate) fn cover_identity(title: &str, artist: &str) -> (String, String) {
    use crate::track_normalization::{clean_youtube_title, is_channel_artist, normalize_for_match, split_artist_title_parts, strip_vevo_suffix};
    let artist = if is_channel_artist(artist) { strip_vevo_suffix(artist) } else { artist.trim().to_string() };
    let cleaned = clean_youtube_title(title);
    if let Some((named, song)) = split_artist_title_parts(&cleaned) {
        let song = song.trim();
        if !song.is_empty() && !artist.is_empty() && normalize_for_match(named) == normalize_for_match(&artist) {
            return (song.to_string(), artist);
        }
    }
    (title.trim().to_string(), artist)
}

/// The side a song's own cover is asked at, as iTunes's are: YouTube Music's answers go up to 544, and the same address
/// gives this one (measured 2026-12-24: 160 to 610 KB).
const SONG_ART_PX: u32 = 1200;

/// A song's own cover from its picture, its album's square art (`…=w544-h544-l90-rj`), at [`SONG_ART_PX`]. `None` for any
/// other picture: a video's is a frame of it.
pub(crate) fn song_art(picture: &str) -> Option<String> {
    let (image, size) = picture.rsplit_once("=w")?;
    let (width, rest) = size.split_once("-h")?;
    let (height, shape) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
    let square = width == height && !width.is_empty() && width.bytes().all(|digit| digit.is_ascii_digit());
    square.then(|| format!("{image}=w{SONG_ART_PX}-h{SONG_ART_PX}{shape}"))
}

/// Has a picture at hand before the page asks for it.
#[async_trait]
pub trait PictureAhead: Send + Sync {
    /// Returns once the page would have the picture at `url` with no wait, or it did not come. Dropped, it stops.
    async fn get_ready(&self, url: &str);
}

/// Where covers come from: the iTunes catalog, for any track but a song of Linea's own player, which has its own
/// ([`song_art`]).
#[async_trait]
pub trait ArtworkProvider: Send + Sync {
    /// The cover URL for this identity; `Ok(None)` when the catalog has none, `Err` when the
    /// lookup failed (so it is worth trying again).
    async fn cover(&self, title: &str, artist: &str) -> Result<Option<String>, ProviderError>;
}
