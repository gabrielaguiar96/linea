//! The album cover by identity (title + artist), from the iTunes Search API. The UI gets it as a
//! `data:` URL: the CSP allows no remote image.
mod data_url;
mod itunes;
#[cfg(test)]
mod itunes_tests;
#[cfg(test)]
mod tests;

use async_trait::async_trait;

pub use data_url::{artwork_data_url, default_artwork_dir, ArtworkFetchError};
pub use itunes::ItunesArtwork;

use crate::lyrics::ProviderError;

/// Where covers come from: one owner (spec 7.3), the iTunes catalog.
#[async_trait]
pub trait ArtworkProvider: Send + Sync {
    /// The cover URL for this identity; `Ok(None)` when the catalog has none, `Err` when the
    /// lookup failed (so it is worth trying again).
    async fn cover(&self, title: &str, artist: &str) -> Result<Option<String>, ProviderError>;
}
