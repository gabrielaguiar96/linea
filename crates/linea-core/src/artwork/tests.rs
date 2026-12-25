use super::data_url::*;
use super::*;

#[test]
fn data_url_sniffs_png_jpeg_and_webp() {
    assert!(encode(&[0x89, b'P', b'N', b'G', 13, 10]).unwrap().starts_with("data:image/png;base64,"));
    let mut webp = b"RIFF\0\0\0\0WEBP".to_vec();
    webp.push(0);
    assert!(encode(&webp).unwrap().starts_with("data:image/webp;base64,"));
    assert!(encode(&[0xFF, 0xD8, 0xFF]).unwrap().starts_with("data:image/jpeg;base64,"));
    assert!(encode(b"GIF89a").unwrap().starts_with("data:image/gif;base64,"));
}

/// `music.youtube.com` serves pages too: what is no picture is refused, and a cover's place on the disk is not given to it.
#[tokio::test]
async fn data_url_refuses_what_is_not_an_image() {
    let dir = tempfile::tempdir().unwrap();
    let url = serve(b"<!doctype html><title>Before you continue</title>").await;
    for kind in [ImageKind::Thumbnail, ImageKind::Cover] {
        assert!(matches!(fetch_data_url(&url, dir.path(), kind).await, Err(ArtworkFetchError::NotAnImage)));
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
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
}

/// A song's square art, as YouTube Music's `music/get_queue` gives it (the fixture's own URL), is a
/// thumbnail: allowed, never kept on disk; lookalikes of its host are not.
#[test]
fn song_art_on_yt3_is_a_thumbnail_and_lookalikes_are_not() {
    let queue: serde_json::Value = serde_json::from_str(include_str!("../youtube/fixtures/ytm-queue-exhibitionism.json")).unwrap();
    let song = queue["queueDatas"][0]["content"]["playlistPanelVideoRenderer"]["thumbnail"]["thumbnails"][5]["url"].as_str().unwrap();
    assert!(song.starts_with("https://yt3.googleusercontent.com/") && song.ends_with("=w544-h544-l90-rj"), "{song}");
    assert_eq!(kind_of(song), Some(ImageKind::Thumbnail));
    assert_eq!(kind_of("http://yt3.googleusercontent.com/a=w544-h544-l90-rj"), None, "https only");
    assert_eq!(kind_of("https://yt3.googleusercontent.com:8443/a=w544-h544"), None, "no other port");
    assert_eq!(kind_of("https://user@yt3.googleusercontent.com/a=w544-h544"), None, "no userinfo");
    assert_eq!(kind_of("https://yt3.googleusercontent.com.evil.example/a"), None);
    assert_eq!(kind_of("https://evil.yt3.googleusercontent.com/a"), None, "that host only");
    assert_eq!(kind_of("https://googleusercontent.com/a"), None, "that host only");
}

/// The art of the Home's lists is on `lh3`: the same rule, and no other of Google's numbered hosts.
#[test]
fn a_lists_art_on_lh3_is_a_thumbnail_and_its_neighbours_are_not() {
    assert_eq!(kind_of("https://lh3.googleusercontent.com/a=w544-h544-l90-rj"), Some(ImageKind::Thumbnail));
    assert_eq!(kind_of("http://lh3.googleusercontent.com/a"), None, "https only");
    assert_eq!(kind_of("https://lh4.googleusercontent.com/a"), None, "that host only");
    assert_eq!(kind_of("https://lh3.googleusercontent.com.evil.example/a"), None);
}

/// The others a real Home gave its cards' pictures on.
#[test]
fn a_cards_picture_on_ggpht_on_gstatic_or_on_music_itself_is_a_thumbnail_and_lookalikes_are_not() {
    for host in ["yt3.ggpht.com", "music.youtube.com", "www.gstatic.com"] {
        assert_eq!(kind_of(&format!("https://{host}/a=s576")), Some(ImageKind::Thumbnail));
        assert_eq!(kind_of(&format!("http://{host}/a")), None, "https only");
        assert_eq!(kind_of(&format!("https://{host}:8443/a")), None, "no other port");
        assert_eq!(kind_of(&format!("https://user@{host}/a")), None, "no userinfo");
        assert_eq!(kind_of(&format!("https://evil.{host}/a")), None, "that host only");
        assert_eq!(kind_of(&format!("https://{host}.evil.example/a")), None);
    }
    assert_eq!(kind_of("https://yt4.ggpht.com/a"), None);
    assert_eq!(kind_of("https://www.youtube.com/a"), None);
}

#[tokio::test]
async fn ytimg_thumbnails_are_not_kept_on_disk() {
    // The host decides: a cover is kept, a video thumbnail is not (`ImageKind`: nothing of YouTube's on disk).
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

/// Another Linea may be reading it: what it opened stays whole, for half a cover would pass for one.
#[cfg(unix)]
#[tokio::test]
async fn a_cover_never_changes_under_who_reads_it() {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let url = serve(&[0xFF, 0xD8, 0xFF, 1]).await;
    fetch_data_url(&url, dir.path(), ImageKind::Cover).await.unwrap();
    let kept = std::fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap().path();
    std::fs::write(&kept, b"of before, and no picture").unwrap();
    let mut reader = std::fs::File::open(&kept).unwrap();
    fetch_data_url(&url, dir.path(), ImageKind::Cover).await.unwrap();
    let mut read = Vec::new();
    reader.read_to_end(&mut read).unwrap();
    assert_eq!(read, b"of before, and no picture");
    assert_eq!(std::fs::read(&kept).unwrap(), [0xFF, 0xD8, 0xFF, 1]);
}

#[tokio::test]
async fn the_covers_unread_for_longest_leave_when_there_are_too_many() {
    use crate::disk::{tests::{names, old_file}, MAX_COVERS_BYTES};
    let dir = tempfile::tempdir().unwrap();
    let days = |n: u64| std::time::Duration::from_secs(n * 86_400);
    let cover = format!("{}/cover.png", serve(&[0x89, b'P', b'N', b'G', 1]).await);
    fetch_data_url(&cover, dir.path(), ImageKind::Cover).await.unwrap();
    let kept = names(dir.path()).remove(0);
    old_file(&dir.path().join("oldest.bin"), MAX_COVERS_BYTES / 2, days(9));
    old_file(&dir.path().join("recent.bin"), MAX_COVERS_BYTES / 2, days(1));
    // This one is the oldest, until it is shown again.
    std::fs::File::options().write(true).open(dir.path().join(&kept)).unwrap().set_modified(std::time::SystemTime::now() - days(30)).unwrap();
    fetch_data_url(&cover, dir.path(), ImageKind::Cover).await.unwrap();
    let other = format!("{}/other.png", serve(&[0x89, b'P', b'N', b'G', 2]).await);
    fetch_data_url(&other, dir.path(), ImageKind::Cover).await.unwrap();
    let left = names(dir.path());
    assert_eq!(left.len(), 3, "{left:?}");
    assert!(left.contains(&kept) && left.contains(&"recent.bin".to_string()), "{left:?}");
}

#[tokio::test]
async fn an_error_never_says_the_pictures_address() {
    let dir = tempfile::tempdir().unwrap();
    // Nobody listens there any more; and an answer cut short.
    let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let cut = serve_raw("HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".into(), vec![1]).await;
    for url in [format!("http://{gone}/a.jpg?token=secret"), format!("{cut}/a.jpg?token=secret")] {
        let error = fetch_data_url(&url, dir.path(), ImageKind::Cover).await.unwrap_err();
        assert!(matches!(error, ArtworkFetchError::Http(_)), "{error}");
        assert!(!format!("{error} {error:?}").contains("secret"), "{error}");
    }
}

#[tokio::test]
async fn data_url_refuses_before_any_download() {
    let dir = tempfile::tempdir().unwrap();
    let refused = artwork_data_url("https://evil.example/somebody.jpg?token=1", dir.path()).await.unwrap_err();
    assert_eq!(refused, ArtworkFetchError::NotAllowed("evil.example".into()));
    assert_eq!(refused.to_string(), "no picture is taken from evil.example", "the host alone");
}

/// The error reaches the log (`artwork_data_url` of the app), and a picture's address says what plays.
#[tokio::test]
async fn a_failed_download_never_says_the_address() {
    let dir = tempfile::tempdir().unwrap();
    let Err(ArtworkFetchError::Http(error)) = fetch_data_url("http://127.0.0.1:1/vi/a-video/hq.jpg", dir.path(), ImageKind::Cover).await else { panic!("nothing answers there") };
    assert!(!error.contains("a-video") && !error.contains("127.0.0.1"), "{error}");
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

/// A list of covers comes from one host: the second picture goes on the first one's connection.
#[tokio::test]
async fn pictures_of_one_host_share_a_connection() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let connections = std::sync::Arc::new(AtomicUsize::new(0));
    let counted = connections.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                while socket.read(&mut buf).await.is_ok_and(|read| read > 0) {
                    let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n\xFF\xD8\xFF\x01").await;
                }
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    for n in 0..3 {
        fetch_data_url(&format!("{url}/{n}.jpg"), dir.path(), ImageKind::Thumbnail).await.unwrap();
    }
    assert_eq!(connections.load(Ordering::SeqCst), 1);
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

/// The owner's track (2026-12-15): Chrome playing a YouTube video reports the video's title and
/// its channel. Searched as reported, iTunes finds nothing ("HarryStylesVEVO Harry Styles - …"
/// gives 0 results), and the channel would discard the right result anyway.
#[test]
fn cover_identity_reads_the_song_out_of_a_youtube_title_and_channel() {
    assert_eq!(
        cover_identity("Harry Styles - Coming Up Roses (Official Video)", "HarryStylesVEVO"),
        ("Coming Up Roses".to_string(), "Harry Styles".to_string())
    );
    // A channel without the artist in the title: only the channel suffix goes.
    assert_eq!(cover_identity("Coming Up Roses (Official Video)", "HarryStylesVEVO"), ("Coming Up Roses (Official Video)".to_string(), "Harry Styles".to_string()));
    assert_eq!(cover_identity("drivers license", "Olivia Rodrigo - Topic"), ("drivers license".to_string(), "Olivia Rodrigo".to_string()));
}

/// What a music app reports is kept as it is: a dash in its title is part of the song unless the
/// part before it is the artist, and an artist that is not a channel name is never re-spaced.
#[test]
fn cover_identity_keeps_what_a_music_app_reports() {
    assert_eq!(cover_identity("Coming Up Roses", "Harry Styles"), ("Coming Up Roses".to_string(), "Harry Styles".to_string()));
    assert_eq!(cover_identity("Here Comes the Sun - Remastered 2009", "The Beatles"), ("Here Comes the Sun - Remastered 2009".to_string(), "The Beatles".to_string()));
    assert_eq!(cover_identity("Counting Stars", "OneRepublic"), ("Counting Stars".to_string(), "OneRepublic".to_string()));
    // The artist's name before the dash, the same artist reported: the song is what follows.
    assert_eq!(cover_identity("Olivia Rodrigo - drivers license", "Olivia Rodrigo"), ("drivers license".to_string(), "Olivia Rodrigo".to_string()));
    // A channel that is not the artist (a TV show): the title is left alone.
    assert_eq!(
        cover_identity("Olivia Rodrigo - drivers license (Live)", "Jimmy Kimmel Live"),
        ("Olivia Rodrigo - drivers license (Live)".to_string(), "Jimmy Kimmel Live".to_string())
    );
}

/// A local iTunes that keeps the `term` of every search and answers `body`.
async fn serve_recording(body: &'static [u8]) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let terms = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = terms.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = head.split_whitespace().nth(1).unwrap_or("").to_string();
            let term = reqwest::Url::parse(&format!("http://x{target}")).ok().and_then(|u| u.query_pairs().find(|(k, _)| k == "term").map(|(_, v)| v.into_owned()));
            seen.lock().unwrap().push(term.unwrap_or_default());
            let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = socket.write_all(reply.as_bytes()).await;
            let _ = socket.write_all(body).await;
        }
    });
    (url, terms)
}

#[tokio::test]
async fn itunes_provider_finds_the_cover_of_a_youtube_video() {
    let body = br#"{"resultCount":3,"results":[
        {"artworkUrl100":"https://is1-ssl.mzstatic.com/image/thumb/H/source/100x100bb.jpg","trackName":"Coming Up Roses","artistName":"Harry Styles"},
        {"artworkUrl100":"https://is1-ssl.mzstatic.com/image/thumb/P/source/100x100bb.jpg","trackName":"Coming Up Roses (Instrumental)","artistName":"Piano Dreamers"},
        {"artworkUrl100":"https://is1-ssl.mzstatic.com/image/thumb/K/source/100x100bb.jpg","trackName":"Coming Up Roses","artistName":"Keira Knightley"}]}"#;
    let (url, terms) = serve_recording(body).await;
    let provider = ItunesArtwork::with_base_url(url);
    let cover = provider.cover("Harry Styles - Coming Up Roses (Official Video)", "HarryStylesVEVO").await.unwrap();
    assert_eq!(cover.as_deref(), Some("https://is1-ssl.mzstatic.com/image/thumb/H/source/1200x1200bb.jpg"));
    assert_eq!(*terms.lock().unwrap(), vec!["Harry Styles Coming Up Roses".to_string()]);
}

/// The e2e's local servers (control builds: `LINEA_ITUNES_URL`, `LINEA_INNERTUBE_URL`): their images
/// are allowed from their own origin only, exactly (scheme, host and port), and every other host keeps
/// the usual rule.
#[test]
fn a_local_covers_origin_is_matched_exactly() {
    assert!(same_origin("http://127.0.0.1:17912/cover/a/1200x1200bb.png", "http://127.0.0.1:17912"));
    assert!(same_origin("http://127.0.0.1:17912/x", "http://127.0.0.1:17912/search"));
    assert!(!same_origin("http://127.0.0.1:17913/x", "http://127.0.0.1:17912"));
    assert!(!same_origin("https://127.0.0.1:17912/x", "http://127.0.0.1:17912"));
    assert!(!same_origin("http://user@127.0.0.1:17912/x", "http://127.0.0.1:17912"));
    assert!(!same_origin("http://127.0.0.1.evil.example:17912/x", "http://127.0.0.1:17912"));
}

#[tokio::test]
async fn a_local_covers_origin_serves_covers_and_nothing_else_changes() {
    let dir = tempfile::tempdir().unwrap();
    let base = serve(&[0x89, b'P', b'N', b'G', 9]).await;
    let url = format!("{base}/cover/1200x1200bb.png");
    let local = LocalImages { covers: Some(&base), thumbnails: None };
    assert!(matches!(artwork_data_url(&url, dir.path()).await, Err(ArtworkFetchError::NotAllowed(_))), "without the origin, refused");
    let data = artwork_data_url_also(&url, dir.path(), local).await.unwrap();
    assert!(data.starts_with("data:image/png;base64,"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "a cover is kept on disk");
    assert!(matches!(artwork_data_url_also("https://evil.example/a.jpg", dir.path(), local).await, Err(ArtworkFetchError::NotAllowed(_))));
}

#[test]
fn a_songs_own_art_is_asked_at_the_size_of_a_cover() {
    assert_eq!(song_art("https://yt3.googleusercontent.com/a-b_c=w544-h544-l90-rj").as_deref(), Some("https://yt3.googleusercontent.com/a-b_c=w1200-h1200-l90-rj"));
    assert_eq!(song_art("https://lh3.googleusercontent.com/a=w60-h60").as_deref(), Some("https://lh3.googleusercontent.com/a=w1200-h1200"));
    // A video's picture, and what is no square art.
    for picture in ["https://i.ytimg.com/vi/a/hq720.jpg?sqp=-oaymwEWCJADEOEBIAQqCggAEOADGC0guwJIWg==&rs=x", "https://yt3.googleusercontent.com/a=w544-h306-l90-rj", "https://yt3.googleusercontent.com/a=s88-c", "https://x/a=w-h-l90", "https://x/a=wide-hwide", ""] {
        assert_eq!(song_art(picture), None, "{picture}");
    }
}

/// The local YouTube Music's thumbnails (the song art of the e2e's 🔍) pass on its origin, as
/// thumbnails: fetched, never written to disk; another local port is still refused.
#[tokio::test]
async fn a_local_thumbnails_origin_serves_thumbnails_kept_off_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let base = serve(&[0x89, b'P', b'N', b'G', 7]).await;
    let other = serve(&[0x89, b'P', b'N', b'G', 8]).await;
    let url = format!("{base}/yt3/lineasong01=w544-h544-l90-rj");
    let local = LocalImages { covers: Some(&other), thumbnails: Some(&base) };
    assert!(matches!(artwork_data_url(&url, dir.path()).await, Err(ArtworkFetchError::NotAllowed(_))), "without the origin, refused");
    let data = artwork_data_url_also(&url, dir.path(), local).await.unwrap();
    assert!(data.starts_with("data:image/png;base64,"));
    assert_eq!(std::fs::read_dir(dir.path()).map(|d| d.count()).unwrap_or(0), 0, "a thumbnail stays in memory");
    let elsewhere = LocalImages { covers: None, thumbnails: Some(&other) };
    assert!(matches!(artwork_data_url_also(&url, dir.path(), elsewhere).await, Err(ArtworkFetchError::NotAllowed(_))));
}
