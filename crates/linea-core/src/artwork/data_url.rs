// Origem: lyric-overlay-plus 346c2e17:src-tauri/src/artwork/data_url.rs, com a lista de hosts permitidos
// e as miniaturas do YouTube fora do cache de disco.
//! The cover (or a video thumbnail) as a `data:` URL: the bytes come over IPC once per track, the
//! disk keeps covers, and the CSP never opens to a remote host.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine as _;
use sha2::{Digest, Sha256};

use crate::disk;
use crate::http::{read_capped, ReadError};

/// A real cover is far below this; the cap keeps a hostile URL from filling memory.
const MAX_ARTWORK_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ArtworkFetchError {
    /// The host alone, never the address: the next one YouTube Music gives a picture on is learnt from the log.
    #[error("no picture is taken from {0}")]
    NotAllowed(String),
    #[error("download failed: {0}")]
    Http(String),
    #[error("bad size: {0} bytes")]
    Size(usize),
    #[error("not an image")]
    NotAnImage,
}

/// `artwork/` in [`crate::cache_root`].
pub fn default_artwork_dir() -> PathBuf {
    crate::cache_root().join("artwork")
}

/// What an allowed image is, by its host. A cover is kept on disk; a video thumbnail is not: it lives
/// only in the page's memory. The rule came with the removed Data API search (its Developer Policies
/// capped what an app keeps of a video at 30 days) and stays: nothing of YouTube's is cached on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageKind {
    Cover,
    Thumbnail,
}

// The test seam: the local test server's host counts as the kind set here.
#[cfg(test)]
thread_local! {
    pub(crate) static LOCAL_HOST_AS: std::cell::Cell<Option<ImageKind>> = const { std::cell::Cell::new(None) };
}

/// Covers come only from the iTunes CDN and thumbnails only from YouTube's image hosts, over https
/// on the default port, without userinfo; `None` for any other URL. YouTube Music describes a video by
/// `i.ytimg.com` and a song (an art track) by its square art on `yt3.googleusercontent.com`: the only
/// two hosts in `music/get_queue`'s answers (measured 2026-12-15 over 4 searches). The Home's albums, playlists and mixes have
/// theirs on `lh3.googleusercontent.com` too, and in a real person's Home (2026-12-24) a card's was on `yt3.ggpht.com` and
/// another's on `music.youtube.com` itself, and the recaps' on `www.gstatic.com`, which is why what comes must be an image ([`sniff_mime`]). All are a video's picture or a list's, so all are an
/// [`ImageKind::Thumbnail`], never written to disk. The URL is read by the same parser the download uses (a hand split would let "a\\.mzstatic.com" through).
pub(crate) fn kind_of(url: &str) -> Option<ImageKind> {
    let parsed = reqwest::Url::parse(url).ok()?;
    #[cfg(test)]
    if parsed.host_str() == Some("127.0.0.1") {
        if let Some(kind) = LOCAL_HOST_AS.get() {
            return Some(kind);
        }
    }
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        return None;
    }
    match parsed.host_str()? {
        "i.ytimg.com" | "yt3.googleusercontent.com" | "lh3.googleusercontent.com" | "yt3.ggpht.com" | "music.youtube.com" | "www.gstatic.com" => Some(ImageKind::Thumbnail),
        host if host == "mzstatic.com" || host.ends_with(".mzstatic.com") => Some(ImageKind::Cover),
        _ => None,
    }
}

/// Whether a picture is taken from `url`.
pub(crate) fn is_allowed(url: &str) -> bool {
    kind_of(url).is_some()
}

/// The host of `url`, for who reads the log.
pub(crate) fn host_of(url: &str) -> String {
    reqwest::Url::parse(url).ok().and_then(|url| url.host_str().map(str::to_string)).unwrap_or_else(|| "no host".into())
}

fn cache_path(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("dataurl-{:x}.bin", Sha256::digest(url.as_bytes())))
}

/// The MIME type from the magic bytes, not the extension nor what the server says: a `data:` with the wrong type paints
/// nothing. `None` for what is no picture.
fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        None
    }
}

pub(crate) fn encode(bytes: &[u8]) -> Result<String, ArtworkFetchError> {
    let mime = sniff_mime(bytes).ok_or(ArtworkFetchError::NotAnImage)?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// The image at `url` as a `data:` URL: an iTunes cover (from `dir` when it was fetched before)
/// or a YouTube thumbnail (always downloaded, never written to `dir`).
pub async fn artwork_data_url(url: &str, dir: &Path) -> Result<String, ArtworkFetchError> {
    artwork_data_url_also(url, dir, LocalImages::default()).await
}

/// The e2e's local servers whose images pass the host check (`scheme://host:port`, matched exactly),
/// control builds only: the local iTunes's covers (`LINEA_ITUNES_URL`) and the local YouTube
/// Music's thumbnails (`LINEA_INNERTUBE_URL`). Each keeps its kind: a cover is kept on disk, a
/// thumbnail is not. The default is none, which is [`artwork_data_url`].
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalImages<'a> {
    pub covers: Option<&'a str>,
    pub thumbnails: Option<&'a str>,
}

impl LocalImages<'_> {
    /// The kind of `url` when it is on one of these origins.
    fn kind_of(&self, url: &str) -> Option<ImageKind> {
        let on = |origin: Option<&str>| origin.is_some_and(|origin| same_origin(url, origin));
        if on(self.covers) {
            Some(ImageKind::Cover)
        } else if on(self.thumbnails) {
            Some(ImageKind::Thumbnail)
        } else {
            None
        }
    }
}

/// [`artwork_data_url`], where images may also come from the e2e's `local` servers.
pub async fn artwork_data_url_also(url: &str, dir: &Path, local: LocalImages<'_>) -> Result<String, ArtworkFetchError> {
    let Some(kind) = local.kind_of(url).or_else(|| kind_of(url)) else {
        return Err(ArtworkFetchError::NotAllowed(host_of(url)));
    };
    fetch_data_url(url, dir, kind).await
}

/// Whether `url` is on `origin` (`scheme://host[:port]`), read by the download's own parser.
pub(crate) fn same_origin(url: &str, origin: &str) -> bool {
    match (reqwest::Url::parse(url), reqwest::Url::parse(origin)) {
        (Ok(url), Ok(origin)) => url.username().is_empty() && url.password().is_none() && url.origin() == origin.origin(),
        _ => false,
    }
}

/// One client for every picture, so a screen of covers shares its connections: one of its own for each cost a TLS
/// handshake and the system's roots read again, 450 to 1100 ms a picture (24 of them, 2026-12-24).
fn pictures_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        crate::http::client_builder()
            .timeout(Duration::from_secs(8))
            .user_agent("Linea/0.1.0")
            // No redirects: a hop would land on a host `allowed` never saw.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("the picture client builds")
    })
}

/// The download itself, without the host check (tests point it at a local server). Only a
/// [`ImageKind::Cover`] reads and writes the disk cache.
pub(crate) async fn fetch_data_url(url: &str, dir: &Path, kind: ImageKind) -> Result<String, ArtworkFetchError> {
    let path = cache_path(dir, url);
    if kind == ImageKind::Cover {
        let path = path.clone();
        // One kept before that is no picture is asked for again.
        if let Some(kept) = disk::off_thread(move || encode(&disk::read_kept(&path).ok()?).ok()).await.flatten() {
            return Ok(kept);
        }
    }
    // Without the address, which would go to the log.
    let http = |e: reqwest::Error| ArtworkFetchError::Http(e.without_url().to_string());
    let response = pictures_client().get(url).send().await.map_err(http)?;
    if !response.status().is_success() {
        return Err(ArtworkFetchError::Http(format!("status {}", response.status())));
    }
    let bytes = read_capped(response, MAX_ARTWORK_BYTES).await.map_err(|error| match error {
        ReadError::TooBig(size) => ArtworkFetchError::Size(size),
        other => ArtworkFetchError::Http(other.to_string()),
    })?;
    if bytes.is_empty() {
        return Err(ArtworkFetchError::Size(0));
    }
    let encoded = encode(&bytes)?;
    // The cache is an optimization: failing to write it must not lose the cover.
    if kind == ImageKind::Cover {
        let dir = dir.to_path_buf();
        disk::off_thread(move || {
            if let Err(error) = disk::write_whole(&path, &bytes) {
                tracing::warn!(%error, "cannot keep a cover");
            }
            disk::keep_under(&dir, disk::MAX_COVERS_BYTES);
        })
        .await;
    }
    Ok(encoded)
}
