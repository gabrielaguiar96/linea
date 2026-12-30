//! One interface over the lyric sources, so the resolver can be tested with fakes.
use async_trait::async_trait;

use crate::http::ReadError;
use crate::types::{LyricDocument, LyricsTrackRequest};

/// A document a provider found, and how sure it is of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProviderHit {
    pub document: LyricDocument,
    /// The catalog has it under the title and the artist asked for: it does not have to sing its title.
    pub exact: bool,
    /// The song's length in the catalog.
    pub duration_ms: Option<u64>,
    /// Something asked got no answer, and this is what the rest gave: a better one may exist.
    pub unanswered: bool,
    /// The catalog has the song, and it has no words: `document` is empty.
    pub instrumental: bool,
    /// The other texts the same catalog has under the song's names, each judged as this one is: which is written right is
    /// told by who knows the other sources (`super::wording`).
    pub others: Vec<ProviderHit>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ProviderError {
    #[error("http: {0}")]
    Http(String),
    #[error("timeout")]
    Timeout,
    #[error("parse: {0}")]
    Parse(String),
    /// It answered in a shape Linea does not know: the source changed.
    #[error("changed: {0}")]
    Changed(String),
}

/// Without the address: its query is what the person listens to, and these errors reach the log.
impl From<reqwest::Error> for ProviderError {
    fn from(error: reqwest::Error) -> Self {
        let error = error.without_url();
        if error.is_timeout() {
            ProviderError::Timeout
        } else if error.is_decode() {
            ProviderError::Parse(error.to_string())
        } else {
            ProviderError::Http(error.to_string())
        }
    }
}

impl From<ReadError> for ProviderError {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::Http(error) => error.into(),
            ReadError::Json(error) => ProviderError::Parse(error.to_string()),
            big @ ReadError::TooBig(_) => ProviderError::Parse(big.to_string()),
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
        match error {
            super::netease::NetEaseError::Request(error) => error.into(),
            api @ super::netease::NetEaseError::Api(_) => ProviderError::Http(api.to_string()),
        }
    }
}

#[async_trait]
pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError>;
    /// Whatever the first question would wait for that says nothing to the source.
    async fn get_ready(&self) {}
}

/// LRCLIB at `base_url` (production by default; tests point it at a local server).
pub struct LrclibProvider {
    base_url: String,
}

/// NetEase at `base_url` (production by default; tests point it at a local server).
pub struct NetEaseProvider {
    base_url: String,
}

impl LrclibProvider {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self { base_url: base_url.into() }
    }
}

impl Default for LrclibProvider {
    fn default() -> Self {
        Self::with_base_url(super::lrclib::LRCLIB_BASE_URL)
    }
}

impl NetEaseProvider {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self { base_url: base_url.into() }
    }
}

impl Default for NetEaseProvider {
    fn default() -> Self {
        Self::with_base_url(super::netease::NETEASE_BASE_URL)
    }
}

#[async_trait]
impl LyricsProvider for LrclibProvider {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        Ok(super::lrclib::fetch_lyrics(&self.base_url, track).await?)
    }
    async fn get_ready(&self) {
        crate::http::get_ready(&self.base_url, super::lrclib::lrclib_client).await;
    }
}

#[async_trait]
impl LyricsProvider for NetEaseProvider {
    fn name(&self) -> &'static str {
        "netease"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        Ok(super::netease::fetch_lyrics(&self.base_url, track).await?)
    }
    async fn get_ready(&self) {
        crate::http::get_ready(&self.base_url, super::netease::netease_client).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_have_stable_names() {
        assert_eq!(LrclibProvider::default().name(), "lrclib");
        assert_eq!(NetEaseProvider::default().name(), "netease");
    }

    /// A local HTTP server that answers every request with `answer(path)` and closes.
    async fn serve(answer: fn(&str) -> &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = answer(&path);
                let status = if body.is_empty() { "404 Not Found" } else if body == "500" { "500 Internal Server Error" } else { "200 OK" };
                let body = if body == "500" { "" } else { body };
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        url
    }

    fn track() -> LyricsTrackRequest {
        LyricsTrackRequest { title: "the cure".into(), artist: "Olivia Rodrigo".into(), featured_artists: vec![], album: None, duration_ms: Some(214_000), video_id: None, source_url: None }
    }

    #[tokio::test]
    async fn lrclib_server_error_is_a_failure_not_a_miss() {
        let provider = LrclibProvider::with_base_url(serve(|_| "500").await);
        let Err(ProviderError::Http(error)) = provider.fetch(&track()).await else { panic!("a 500 is a failure") };
        assert!(error.contains("500") && !error.contains("127.0.0.1") && !error.contains("cure"), "the log gets no address: {error}");
    }

    #[tokio::test]
    async fn lrclib_not_found_everywhere_is_a_clean_miss() {
        let provider = LrclibProvider::with_base_url(serve(|path| if path.starts_with("/api/search") { "[]" } else { "" }).await);
        assert_eq!(provider.fetch(&track()).await, Ok(None));
    }

    #[tokio::test]
    async fn netease_error_code_is_a_failure_not_a_miss() {
        let provider = NetEaseProvider::with_base_url(serve(|_| r#"{"code":-460}"#).await);
        assert!(matches!(provider.fetch(&track()).await, Err(ProviderError::Http(_))));
    }

    #[tokio::test]
    async fn netease_no_matching_song_is_a_clean_miss() {
        let provider = NetEaseProvider::with_base_url(serve(|_| r#"{"code":200,"result":{"songs":[]}}"#).await);
        provider.get_ready().await;
        assert_eq!(provider.fetch(&track()).await, Ok(None));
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
        let client = crate::http::client_builder().timeout(std::time::Duration::from_millis(100)).build().unwrap();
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
