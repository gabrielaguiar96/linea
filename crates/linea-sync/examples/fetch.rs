//! Finds the audio of a track as the app does it (`SearchedAudio`: YouTube's video search and the
//! equivalent rule), downloads it with the real yt-dlp, provisioned as the app does it (pinned binary
//! in `$LINEA_CACHE_DIR/bin`), and decodes it with `audio::decode`.
//!
//! Usage:
//!   `fetch app|browser <title> <artist> <duration_ms>`: find, download, decode; prints the id, the
//!     download time and the decoded sample count.
//!   `fetch clips <tracks.json>`: browser mode over the entries with a `youtubeId` that are not
//!     `spotify-equivalent`; the target is the video's own title, channel and duration (read with
//!     yt-dlp); prints `<id> ok|miss` per clip and the total.
//!   `fetch drop <video_id> <wait_ms>`: starts a download, drops it after `wait_ms`, and shows that no
//!     yt-dlp process is left 3 s later (Linux, uses `pgrep`).

use std::error::Error;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use linea_sync::audio::decode;
use std::sync::Arc;

use linea_core::youtube::{YouTubeVideos, YOUTUBE_BASE_URL};
use linea_sync::fetch::{AudioDownload, AudioFetcher, SearchedAudio, SourceKind, YtDlp};
use serde::Deserialize;

#[derive(Deserialize)]
struct Tracks {
    tracks: Vec<Track>,
}

#[derive(Deserialize)]
struct Track {
    id: String,
    kind: String,
    #[serde(rename = "youtubeId")]
    youtube_id: Option<String>,
}

#[derive(Deserialize)]
struct Meta {
    title: String,
    channel: Option<String>,
    uploader: Option<String>,
    duration: f64,
}

/// `pgrep -a` on the process name (a bracket keeps the pattern from matching the pgrep line).
fn yt_dlp_processes() -> String {
    let out = Command::new("pgrep").args(["-a", "-f", "[y]t-dlp"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    match out {
        Ok(text) if text.trim().is_empty() => "(none)".into(),
        Ok(text) => text,
        Err(error) => format!("(pgrep failed: {error})"),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or("usage: fetch app|browser <title> <artist> <duration_ms> | fetch clips <tracks.json>")?;
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);
    let started = Instant::now();
    let ytdlp = Arc::new(YtDlp::new(&cache).await?);
    eprintln!("yt-dlp ready in {:.1} s: {}", started.elapsed().as_secs_f32(), ytdlp.binary().display());
    let audio = SearchedAudio::new(Arc::new(YouTubeVideos::new(YOUTUBE_BASE_URL.to_string(), None)), ytdlp.clone());

    if mode == "clips" {
        let path = args.next().ok_or("fetch clips <tracks.json>")?;
        let tracks: Tracks = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let (mut ok, mut total) = (0, 0);
        for track in tracks.tracks.iter().filter(|t| t.kind != "spotify-equivalent") {
            let Some(expected) = &track.youtube_id else { continue };
            let output = Command::new(ytdlp.binary())
                .args(["--dump-json", "--skip-download", "--no-js-runtimes", "--no-warnings"])
                .arg(format!("https://www.youtube.com/watch?v={expected}"))
                .output()?;
            let meta: Meta = serde_json::from_slice(&output.stdout)?;
            let artist = meta.channel.or(meta.uploader).unwrap_or_default();
            let found = audio.find(SourceKind::Browser, &meta.title, &artist, (meta.duration * 1000.0).round() as u64).await?;
            total += 1;
            let hit = found.as_deref() == Some(expected.as_str());
            ok += usize::from(hit);
            println!("{} {} {}", track.id, expected, if hit { "ok".to_string() } else { format!("miss (picked {found:?})") });
        }
        println!("{ok}/{total}");
        return Ok(());
    }

    if mode == "drop" {
        // Linux check that dropping a download kills the whole yt-dlp process tree: start it, drop it
        // after <wait_ms>, wait 3 s, list what is left.
        let id = args.next().ok_or("fetch drop <video_id> <wait_ms>")?;
        let wait_ms: u64 = args.next().ok_or("fetch drop <video_id> <wait_ms>")?.parse()?;
        let dir = tempfile::tempdir()?;
        let task = tokio::spawn({
            let (ytdlp, dir) = (ytdlp.clone(), dir.path().to_path_buf());
            async move { ytdlp.download(&id, &dir).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        println!("before the drop:\n{}", yt_dlp_processes());
        task.abort();
        let _ = task.await;
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        println!("3 s after the drop:\n{}", yt_dlp_processes());
        println!("files left in the download directory: {}", std::fs::read_dir(dir.path())?.count());
        return Ok(());
    }

    let kind = match mode.as_str() {
        "app" => SourceKind::App,
        "browser" => SourceKind::Browser,
        other => return Err(format!("unknown mode {other}").into()),
    };
    let title = args.next().ok_or("missing title")?;
    let artist = args.next().ok_or("missing artist")?;
    let duration_ms: u64 = args.next().ok_or("missing duration_ms")?.parse()?;
    let started = Instant::now();
    let id = audio.find(kind, &title, &artist, duration_ms).await?.ok_or("no equivalent track")?;
    println!("picked {id} in {:.1} s", started.elapsed().as_secs_f32());
    let dir = tempfile::tempdir()?;
    let started = Instant::now();
    let file = ytdlp.download(&id, dir.path()).await?;
    println!("downloaded {} bytes in {:.1} s", std::fs::metadata(&file)?.len(), started.elapsed().as_secs_f32());
    let pcm = decode(&file)?;
    println!("decoded {} samples ({:.1} s at 16 kHz)", pcm.0.len(), pcm.0.len() as f32 / 16000.0);
    Ok(())
}
