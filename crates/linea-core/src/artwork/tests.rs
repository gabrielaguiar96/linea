use super::data_url::*;
use super::*;

#[test]
fn data_url_sniffs_png_jpeg_and_webp() {
    assert!(encode(&[0x89, b'P', b'N', b'G', 13, 10]).starts_with("data:image/png;base64,"));
    let mut webp = b"RIFF\0\0\0\0WEBP".to_vec();
    webp.push(0);
    assert!(encode(&webp).starts_with("data:image/webp;base64,"));
    assert!(encode(&[0xFF, 0xD8, 0xFF]).starts_with("data:image/jpeg;base64,"));
}

#[test]
fn data_url_refuses_other_hosts() {
    assert_eq!(kind_of("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.jpg"), Some(ImageKind::Cover));
    assert_eq!(kind_of("http://is1-ssl.mzstatic.com/a.jpg"), None, "https only");
    assert_eq!(kind_of("https://evil.example/a.jpg"), None);
    assert_eq!(kind_of("https://mzstatic.com.evil.example/a.jpg"), None);
    assert_eq!(kind_of("file:///etc/passwd"), None);
    // The URL parser turns "\\" into "/": this host is evil.example, whatever the text says.
    assert_eq!(kind_of("https://evil.example\\.mzstatic.com/a.jpg"), None);
    assert_eq!(kind_of("https://user@a.mzstatic.com/a.jpg"), None, "no userinfo");
    assert_eq!(kind_of("https://a.mzstatic.com:8443/a.jpg"), None, "no other port");
    assert_eq!(kind_of("https://mzstatic.com/a.jpg"), Some(ImageKind::Cover));
}

#[test]
fn ytimg_thumbnails_are_allowed_and_lookalikes_are_not() {
    assert_eq!(kind_of("https://i.ytimg.com/vi/x/hqdefault.jpg"), Some(ImageKind::Thumbnail));
    assert_eq!(kind_of("https://i.ytimg.com/vi/x/hq720.jpg?sqp=-oaymwEX&rs=AOn4CL"), Some(ImageKind::Thumbnail));
    assert_eq!(kind_of("http://i.ytimg.com/vi/x/hqdefault.jpg"), None, "https only");
    assert_eq!(kind_of("https://i.ytimg.com.evil.example/vi/x/hqdefault.jpg"), None);
    assert_eq!(kind_of("https://i.ytimg.com:8443/vi/x/hqdefault.jpg"), None, "no other port");
    assert_eq!(kind_of("https://user@i.ytimg.com/vi/x/hqdefault.jpg"), None, "no userinfo");
    assert_eq!(kind_of("https://evil.i.ytimg.com/vi/x/hqdefault.jpg"), None, "that host only");
    assert_eq!(kind_of("https://ytimg.com/vi/x/hqdefault.jpg"), None, "that host only");
    assert!(ArtworkFetchError::NotAllowed.to_string().contains("mzstatic.com"));
    assert!(ArtworkFetchError::NotAllowed.to_string().contains("i.ytimg.com"));
}

#[tokio::test]
async fn ytimg_thumbnails_are_not_kept_on_disk() {
    // The host decides: a cover is kept, a video thumbnail is not (the Data API's 30-day rule).
    assert_eq!(kind_of("https://i.ytimg.com/vi/x/hqdefault.jpg"), Some(ImageKind::Thumbnail));
    assert_eq!(kind_of("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.jpg"), Some(ImageKind::Cover));
    let dir = tempfile::tempdir().unwrap();
    let thumbnail = format!("{}/vi/x/hqdefault.jpg", serve(&[0xFF, 0xD8, 0xFF, 1]).await);
    let cover = format!("{}/cover.png", serve(&[0x89, b'P', b'N', b'G', 1]).await);
    // The seam: the local server's host counts as i.ytimg.com, then as the iTunes CDN.
    LOCAL_HOST_AS.set(Some(ImageKind::Thumbnail));
    let fetched = artwork_data_url(&thumbnail, dir.path()).await.unwrap();
    assert!(fetched.starts_with("data:image/jpeg;base64,"));
    assert_eq!(std::fs::read_dir(dir.path()).map(|d| d.count()).unwrap_or(0), 0, "a thumbnail stays in memory");
    LOCAL_HOST_AS.set(Some(ImageKind::Cover));
    artwork_data_url(&cover, dir.path()).await.unwrap();
    LOCAL_HOST_AS.set(None);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "a cover is kept on disk");
}

#[tokio::test]
async fn data_url_refuses_before_any_download() {
    let dir = tempfile::tempdir().unwrap();
    let refused = artwork_data_url("https://evil.example/a.jpg", dir.path()).await;
    assert!(matches!(refused, Err(ArtworkFetchError::NotAllowed)));
}

/// A local server answering every request with `head` + `body` as given (status line included).
async fn serve_raw(head: String, body: Vec<u8>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
        }
    });
    url
}

#[tokio::test]
async fn data_url_does_not_follow_redirects() {
    let dir = tempfile::tempdir().unwrap();
    // The redirect points at a real cover: followed, the download would succeed.
    let elsewhere = format!("{}/cover.png", serve(&[0x89, b'P', b'N', b'G', 1]).await);
    let url = serve_raw(format!("HTTP/1.1 302 Found\r\nLocation: {elsewhere}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), vec![]).await;
    assert!(matches!(fetch_data_url(&url, dir.path(), ImageKind::Cover).await, Err(ArtworkFetchError::Http(_))));
}

#[tokio::test]
async fn data_url_refuses_a_declared_body_over_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let url = serve_raw("HTTP/1.1 200 OK\r\nContent-Length: 3000000\r\nConnection: close\r\n\r\n".into(), vec![0u8; 16]).await;
    assert!(matches!(fetch_data_url(&url, dir.path(), ImageKind::Cover).await, Err(ArtworkFetchError::Size(_))));
}

#[tokio::test]
async fn data_url_stops_an_undeclared_body_past_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let url = serve_raw("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".into(), vec![0u8; 3 * 1024 * 1024]).await;
    assert!(matches!(fetch_data_url(&url, dir.path(), ImageKind::Cover).await, Err(ArtworkFetchError::Size(_))));
}

/// A local server answering every request with `body` (HTTP 200).
async fn serve(body: &'static [u8]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf).await;
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(body).await;
        }
    });
    url
}

#[tokio::test]
async fn data_url_downloads_once_then_reads_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("{}/cover.png", serve(&[0x89, b'P', b'N', b'G', 1, 2, 3]).await);
    let first = fetch_data_url(&url, dir.path(), ImageKind::Cover).await.unwrap();
    assert!(first.starts_with("data:image/png;base64,"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "cached on disk");
    // The same URL again comes from the disk.
    let again = fetch_data_url(&url, dir.path(), ImageKind::Cover).await.unwrap();
    assert_eq!(first, again);
}

#[tokio::test]
async fn itunes_provider_picks_the_cover_from_the_search() {
    let body = br#"{"resultCount":2,"results":[
        {"artworkUrl100":"https://is1-ssl.mzstatic.com/image/thumb/X/source/100x100bb.jpg","trackName":"the cure","artistName":"Karaoke Hits"},
        {"artworkUrl100":"https://is1-ssl.mzstatic.com/image/thumb/Y/source/100x100bb.jpg","trackName":"the cure","artistName":"Olivia Rodrigo"}]}"#;
    let provider = ItunesArtwork::with_base_url(serve(body).await);
    let cover = provider.cover("the cure", "Olivia Rodrigo").await.unwrap();
    assert_eq!(cover.as_deref(), Some("https://is1-ssl.mzstatic.com/image/thumb/Y/source/1200x1200bb.jpg"));
}

#[tokio::test]
async fn itunes_provider_failure_is_an_error_not_a_miss() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let provider = ItunesArtwork::with_base_url(url);
    assert!(provider.cover("the cure", "Olivia Rodrigo").await.is_err());
}
