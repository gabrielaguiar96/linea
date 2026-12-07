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

impl From<reqwest::Error> for ProviderError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            ProviderError::Timeout
        } else if error.is_decode() {
            ProviderError::Parse(error.to_string())
        } else {
            ProviderError::Http(error.to_string())
        }
    }
}

impl From<super::lrclib::LrcLibError> for ProviderError {
    fn from(error: super::lrclib::LrcLibError) -> Self {
        let super::lrclib::LrcLibError::Request(error) = error;
        error.into()
    }
}

impl From<super::netease::NetEaseError> for ProviderError {
    fn from(error: super::netease::NetEaseError) -> Self {
        let super::netease::NetEaseError::Request(error) = error;
        error.into()
    }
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
            .map_err(ProviderError::from)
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
            .map_err(ProviderError::from)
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

    /// One HTTP response from a local socket, then the socket closes.
    async fn serve_once(response: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(response.as_bytes()).await;
        });
        url
    }

    #[tokio::test]
    async fn bad_json_is_a_parse_error() {
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 5\r\nConnection: close\r\n\r\n<html").await;
        let error = reqwest::get(&url).await.unwrap().json::<serde_json::Value>().await.unwrap_err();
        assert!(matches!(ProviderError::from(error), ProviderError::Parse(_)));
    }

    #[tokio::test]
    async fn refused_connection_is_an_http_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        drop(listener);
        let error = reqwest::get(&url).await.unwrap_err();
        assert!(matches!(ProviderError::from(error), ProviderError::Http(_)));
    }

    #[tokio::test]
    async fn slow_answer_is_a_timeout() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_millis(100)).build().unwrap();
        let error = client.get(&url).send().await.unwrap_err();
        drop(listener);
        assert_eq!(ProviderError::from(error), ProviderError::Timeout);
    }

    #[test]
    fn provider_errors_keep_their_kind() {
        assert_eq!(ProviderError::Timeout.to_string(), "timeout");
        assert!(ProviderError::Http("503".into()).to_string().contains("503"));
    }
}
