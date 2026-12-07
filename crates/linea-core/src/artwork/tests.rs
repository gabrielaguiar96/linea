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
    assert!(allowed("https://is1-ssl.mzstatic.com/image/thumb/a/1200x1200bb.jpg"));
    assert!(!allowed("http://is1-ssl.mzstatic.com/a.jpg"), "https only");
    assert!(!allowed("https://evil.example/a.jpg"));
    assert!(!allowed("https://mzstatic.com.evil.example/a.jpg"));
    assert!(!allowed("file:///etc/passwd"));
    // The URL parser turns "\\" into "/": this host is evil.example, whatever the text says.
    assert!(!allowed("https://evil.example\\.mzstatic.com/a.jpg"));
    assert!(!allowed("https://user@a.mzstatic.com/a.jpg"), "no userinfo");
    assert!(!allowed("https://a.mzstatic.com:8443/a.jpg"), "no other port");
    assert!(allowed("https://mzstatic.com/a.jpg"));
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
    assert!(matches!(fetch_data_url(&url, dir.path()).await, Err(ArtworkFetchError::Http(_))));
}

#[tokio::test]
async fn data_url_refuses_a_declared_body_over_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let url = serve_raw("HTTP/1.1 200 OK\r\nContent-Length: 3000000\r\nConnection: close\r\n\r\n".into(), vec![0u8; 16]).await;
    assert!(matches!(fetch_data_url(&url, dir.path()).await, Err(ArtworkFetchError::Size(_))));
}

#[tokio::test]
async fn data_url_stops_an_undeclared_body_past_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let url = serve_raw("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".into(), vec![0u8; 3 * 1024 * 1024]).await;
    assert!(matches!(fetch_data_url(&url, dir.path()).await, Err(ArtworkFetchError::Size(_))));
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
    let first = fetch_data_url(&url, dir.path()).await.unwrap();
    assert!(first.starts_with("data:image/png;base64,"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "cached on disk");
    // The same URL again comes from the disk.
    let again = fetch_data_url(&url, dir.path()).await.unwrap();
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
