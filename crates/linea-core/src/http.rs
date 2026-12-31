//! Every HTTP client of the app starts here ([`client_builder`]), and what a server sends is read without trusting how much of it
//! there is.
use std::net::ToSocketAddrs;
use std::sync::{Arc, OnceLock};

use serde::de::DeserializeOwned;

use crate::disk::off_thread;

/// Far above any answer of the lyric and cover catalogs (20 songs with their lyrics are under 1 MB).
const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// Without the address it was asked at: a query says what the person listens to.
    #[error("{0}")]
    Http(#[source] reqwest::Error),
    #[error("too big: {0} bytes")]
    TooBig(usize),
    #[error("not what was asked for: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<reqwest::Error> for ReadError {
    fn from(error: reqwest::Error) -> Self {
        ReadError::Http(error.without_url())
    }
}

/// The one way to a client (`clippy.toml` refuses reqwest's own): they all share one TLS configuration, since each of
/// reqwest's own reads the system's certificates again. The first client made waits for that read, so none is made while the
/// app opens, but by [`get_ready`].
#[allow(clippy::disallowed_methods)] // the owner
pub fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().use_preconfigured_tls(tls().clone())
}

/// What reqwest makes for itself, with the certificates read once: 80 to 115 ms each time on a Mac, one read at a time
/// (2026-12-30). With none that can be read, every `https` question fails as with no network.
#[allow(deprecated)] // ring, the one that reqwest 0.12 has
fn tls() -> &'static rustls::ClientConfig {
    static TLS: OnceLock<rustls::ClientConfig> = OnceLock::new();
    TLS.get_or_init(|| {
        let mut roots = rustls::RootCertStore::empty();
        let read = rustls_native_certs::load_native_certs();
        let (kept, _) = roots.add_parsable_certificates(read.certs);
        if !read.errors.is_empty() || kept == 0 {
            tracing::warn!(kept, errors = ?read.errors, "not all of the system's certificates were read");
        }
        let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("ring has the default versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        // The one version of HTTP that reqwest is built with here.
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        tls
    })
}

/// What the first question to `base_url` would wait for: its client made, the certificates read with the first one, and
/// its address, which the system then knows for some minutes (NetEase's took 1.7 s). Nothing is asked of the server.
pub(crate) async fn get_ready(base_url: &str, client: fn() -> &'static reqwest::Client) {
    let url = reqwest::Url::parse(base_url).ok();
    let address = move || Some((url.as_ref()?.host_str()?, url.as_ref()?.port_or_known_default()?).to_socket_addrs().ok()?.count());
    tokio::join!(off_thread(client), off_thread(address));
}

/// The body, read piece by piece and given up on once past `max`: one with no declared length never lands whole in memory.
pub(crate) async fn read_capped(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>, ReadError> {
    if let Some(declared) = response.content_length().filter(|declared| *declared > max as u64) {
        return Err(ReadError::TooBig(declared as usize));
    }
    let mut bytes = Vec::new();
    while let Some(piece) = response.chunk().await? {
        bytes.extend_from_slice(&piece);
        if bytes.len() > max {
            return Err(ReadError::TooBig(bytes.len()));
        }
    }
    Ok(bytes)
}

pub(crate) async fn read_json<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, ReadError> {
    Ok(serde_json::from_slice(&read_capped(response, MAX_JSON_BYTES).await?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server that answers one request with `head` and then `pieces` pieces of 1 MB.
    async fn answer(head: &'static str, pieces: usize) -> reqwest::Response {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/?q=secret", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0u8; 4096]).await;
            let _ = socket.write_all(head.as_bytes()).await;
            for _ in 0..pieces {
                if socket.write_all(&vec![b' '; 1024 * 1024]).await.is_err() {
                    return;
                }
            }
        });
        client_builder().no_proxy().build().unwrap().get(url).send().await.unwrap()
    }

    #[tokio::test]
    async fn an_answer_with_no_end_is_given_up_on() {
        let endless = answer("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n", 64).await;
        let Err(ReadError::TooBig(read)) = read_json::<serde_json::Value>(endless).await else { panic!("it was read") };
        assert!(read < MAX_JSON_BYTES + 1024 * 1024, "{read}");
        let declared = answer("HTTP/1.1 200 OK\r\nContent-Length: 90000000\r\n\r\n", 0).await;
        assert!(matches!(read_json::<serde_json::Value>(declared).await, Err(ReadError::TooBig(90_000_000))));
    }

    #[tokio::test]
    async fn an_error_never_says_the_address() {
        let cut = answer("HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n", 0).await;
        let error = read_json::<serde_json::Value>(cut).await.unwrap_err();
        assert!(matches!(error, ReadError::Http(_)), "{error:?}");
        assert!(!format!("{error} {error:?}").contains("secret"), "{error:?}");
    }

    /// reqwest takes a configuration of its own rustls alone, and only says so as the client is made.
    #[test]
    fn reqwest_takes_the_shared_configuration() {
        client_builder().build().unwrap();
    }
}
