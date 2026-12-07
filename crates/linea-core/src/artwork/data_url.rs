// Origem: lyric-overlay-plus 346c2e17:src-tauri/src/artwork/data_url.rs, com a lista de hosts permitidos.
//! The cover as a `data:` URL: the bytes come over IPC once per track, the disk keeps them, and
//! the CSP never opens to a remote host.
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use directories::ProjectDirs;
use sha2::{Digest, Sha256};

/// A real cover is far below this; the cap keeps a hostile URL from filling memory.
const MAX_ARTWORK_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ArtworkFetchError {
    #[error("only https://*.mzstatic.com covers are fetched")]
    NotAllowed,
    #[error("download failed: {0}")]
    Http(String),
    #[error("bad size: {0} bytes")]
    Size(usize),
}

/// `$LINEA_CACHE_DIR/artwork`, else the user cache dir.
pub fn default_artwork_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LINEA_CACHE_DIR") {
        return PathBuf::from(dir).join("artwork");
    }
    ProjectDirs::from("app", "linea", "Linea")
        .map(|dirs| dirs.cache_dir().join("artwork"))
        .unwrap_or_else(|| std::env::temp_dir().join("linea").join("artwork"))
}

/// Covers come only from the iTunes CDN, over https on the default port, without userinfo. The URL
/// is read by the same parser the download uses (a hand split would let "a\\.mzstatic.com" through).
pub(crate) fn allowed(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else { return false };
    parsed.scheme() == "https"
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.port().is_none()
        && parsed.host_str().is_some_and(|host| host == "mzstatic.com" || host.ends_with(".mzstatic.com"))
}

fn cache_path(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("dataurl-{:x}.bin", Sha256::digest(url.as_bytes())))
}

/// The MIME type from the magic bytes, not the extension: a `data:` with the wrong type paints nothing.
fn sniff_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

pub(crate) fn encode(bytes: &[u8]) -> String {
    format!("data:{};base64,{}", sniff_mime(bytes), base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The cover at `url` as a `data:` URL, from `dir` when it was fetched before. Only iTunes covers.
pub async fn artwork_data_url(url: &str, dir: &Path) -> Result<String, ArtworkFetchError> {
    if !allowed(url) {
        return Err(ArtworkFetchError::NotAllowed);
    }
    fetch_data_url(url, dir).await
}

/// The download itself, without the host check (tests point it at a local server).
pub(crate) async fn fetch_data_url(url: &str, dir: &Path) -> Result<String, ArtworkFetchError> {
    let path = cache_path(dir, url);
    if let Ok(bytes) = std::fs::read(&path) {
        if !bytes.is_empty() {
            return Ok(encode(&bytes));
        }
    }
    let http = |e: reqwest::Error| ArtworkFetchError::Http(e.to_string());
    // No redirects: a hop would land on a host `allowed` never saw.
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Linea/0.1.0")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(http)?;
    let mut response = client.get(url).send().await.map_err(http)?;
    if !response.status().is_success() {
        return Err(ArtworkFetchError::Http(format!("status {}", response.status())));
    }
    if let Some(declared) = response.content_length().filter(|&n| n as usize > MAX_ARTWORK_BYTES) {
        return Err(ArtworkFetchError::Size(declared as usize));
    }
    // Read in chunks and stop at the cap: an undeclared body never lands whole in memory.
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(http)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_ARTWORK_BYTES {
            return Err(ArtworkFetchError::Size(bytes.len()));
        }
    }
    if bytes.is_empty() {
        return Err(ArtworkFetchError::Size(0));
    }
    // The cache is an optimization: failing to write it must not lose the cover.
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(&path, &bytes);
    }
    Ok(encode(&bytes))
}
