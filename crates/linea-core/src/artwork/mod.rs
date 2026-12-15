//! The album cover by identity (title + artist), from the iTunes Search API. The UI gets it as a
//! `data:` URL: the CSP allows no remote image.
mod data_url;
mod itunes;
#[cfg(test)]
mod itunes_tests;
#[cfg(test)]
mod tests;

use async_trait::async_trait;

pub use data_url::{artwork_data_url, artwork_data_url_also, default_artwork_dir, ArtworkFetchError};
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
    use crate::track_normalization::{clean_youtube_title, normalize_for_match, split_artist_title_parts, strip_vevo_suffix};
    let lower = artist.trim().to_lowercase();
    let channel = lower.ends_with("vevo") || [" - topic", " – topic", " — topic"].iter().any(|suffix| lower.ends_with(suffix));
    let artist = if channel { strip_vevo_suffix(artist) } else { artist.trim().to_string() };
    let cleaned = clean_youtube_title(title);
    if let Some((named, song)) = split_artist_title_parts(&cleaned) {
        let song = song.trim();
        if !song.is_empty() && !artist.is_empty() && normalize_for_match(named) == normalize_for_match(&artist) {
            return (song.to_string(), artist);
        }
    }
    (title.trim().to_string(), artist)
}

/// Where covers come from: one owner (spec 7.3), the iTunes catalog.
#[async_trait]
pub trait ArtworkProvider: Send + Sync {
    /// The cover URL for this identity; `Ok(None)` when the catalog has none, `Err` when the
    /// lookup failed (so it is worth trying again).
    async fn cover(&self, title: &str, artist: &str) -> Result<Option<String>, ProviderError>;
}
