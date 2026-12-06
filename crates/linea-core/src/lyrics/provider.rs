//! One interface over the lyric sources, so the resolver can be tested with fakes.
use async_trait::async_trait;

use crate::types::{LyricDocument, LyricsTrackRequest};

/// A document a provider found, and whether it came from an exact title+artist lookup
/// (only LRCLIB has one; the resolver lets an exact LRCLIB match skip the title-recall cut).
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderHit {
    pub document: LyricDocument,
    pub exact: bool,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProviderError {
    #[error("http: {0}")]
    Http(String),
    #[error("timeout")]
    Timeout,
    #[error("parse: {0}")]
    Parse(String),
}

#[async_trait]
pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError>;
}

pub struct LrclibProvider;
pub struct NetEaseProvider;

#[async_trait]
impl LyricsProvider for LrclibProvider {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        super::lrclib::fetch_lyrics_with_match(track)
            .await
            .map(|hit| {
                hit.map(|(document, kind)| ProviderHit { document, exact: kind == super::lrclib::LrclibMatchKind::Exact })
            })
            .map_err(|e| ProviderError::Http(e.to_string()))
    }
}

#[async_trait]
impl LyricsProvider for NetEaseProvider {
    fn name(&self) -> &'static str {
        "netease"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        super::netease::fetch_lyrics(track)
            .await
            .map(|doc| doc.map(|document| ProviderHit { document, exact: false }))
            .map_err(|e| ProviderError::Http(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_have_stable_names() {
        assert_eq!(LrclibProvider.name(), "lrclib");
        assert_eq!(NetEaseProvider.name(), "netease");
    }

    #[test]
    fn provider_errors_keep_their_kind() {
        assert_eq!(ProviderError::Timeout.to_string(), "timeout");
        assert!(ProviderError::Http("503".into()).to_string().contains("503"));
    }
}
