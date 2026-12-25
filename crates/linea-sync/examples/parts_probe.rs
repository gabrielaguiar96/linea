//! Times a sync session whose audio comes from a page that plays it, from a download, or from both, with
//! the real CrispASR server and no network: the page is a fake that gives the song at the pace measured
//! on the YouTube Music page of a Mac, and the download is the same song in a file that is there after the
//! given time.
//!
//! Usage: `parts_probe <page|download|both> <wav> <lrc> <playhead_s> [download_s] [repeat]`, with
//! `LINEA_CACHE_DIR` set; the words go to a directory of its own. The song is the 16 kHz mono WAV,
//! `repeat` times over (to have a long one). It prints each update with the ms since the session started,
//! and, on Linux, the CPU time and the most memory this process took over what it had when the session
//! started (the speech server is another process). `PARTS_PROBE_FIRST=1` stops at the first correction.

#[allow(dead_code)]
mod common;
#[path = "common/fake_page.rs"]
mod fake_page;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::parse_lrc;
use fake_page::{FakePage, Webm};
use linea_sync::asr::{ensure_model, start_for_machine, Transcriber};
use linea_sync::fetch::{AudioFetcher, FetchError, SourceKind};
use linea_sync::page::{self, NoPage, PageAudio};
use linea_sync::session::{run, SyncRequest, SyncStatus, SyncUpdate};

const ID: &str = "parts-probe";
/// `(s, loaded)`: how far ahead the page had loaded, `s` seconds after the song's first sound; its first
/// piece took 0.67 s at worst.
const AHEAD: [(f64, f64); 9] = [(0.67, 20.0), (5.2, 30.0), (9.3, 40.0), (15.2, 50.0), (19.2, 60.0), (26.9, 80.0), (37.4, 100.0), (47.4, 120.0), (57.4, 140.0)];

/// The song's file, there `after` it is asked for; refused without one.
struct File {
    bytes: Vec<u8>,
    after: Option<f64>,
}

#[async_trait::async_trait]
impl AudioFetcher for File {
    async fn find(&self, _: SourceKind, _: &str, _: &str, _: u64) -> Result<Option<String>, FetchError> {
        Ok(None)
    }

    fn known(&self, id: &str) -> Result<Option<String>, FetchError> {
        Ok(Some(id.into()))
    }

    async fn paused(&self) -> bool {
        self.after.is_none()
    }

    async fn download(&self, id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        tokio::time::sleep(Duration::from_secs_f64(self.after.ok_or(FetchError::Robot)?)).await;
        let path = dir.join(format!("{id}.webm"));
        std::fs::write(&path, &self.bytes)?;
        Ok(path)
    }
}

/// A line of `/proc/self/status`, in MB.
fn memory(field: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| line.strip_prefix(field)?.trim_start_matches(':').trim().strip_suffix(" kB")?.parse::<u64>().ok()).map(|kb| kb / 1024)
}

/// The CPU time this process took so far, in s.
fn cpu() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let ticks = stat.rsplit_once(") ")?.1.split(' ').skip(11).take(2).map(|t| t.parse::<u64>().ok());
    Some(ticks.sum::<Option<u64>>()? as f64 / 100.0)
}

/// The song and how long it is, in s.
fn encoded(wav: &str, repeat: usize) -> Result<(Webm, f64), Box<dyn Error>> {
    let wav = std::fs::read(wav)?;
    let data = wav.windows(4).position(|w| w == b"data").ok_or("no WAV")? + 8;
    let song: Vec<f32> = wav[data..].as_chunks::<2>().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0).collect();
    Ok((Webm::encode(&song.repeat(repeat), 10_000), (song.len() * repeat) as f64 / 16_000.0))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, wav, lrc, playhead_s, more @ ..] = args.as_slice() else {
        return Err("usage: parts_probe <page|download|both> <wav> <lrc> <playhead_s> [download_s] [repeat]".into());
    };
    let playhead_s: f64 = playhead_s.parse()?;
    let download_s: f64 = more.first().map_or(Ok(2.7), |s| s.parse())?;
    let repeat: usize = more.get(1).map_or(Ok(1), |s| s.parse())?;
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);
    let lines = parse_lrc(&std::fs::read_to_string(lrc)?);
    let (webm, duration_s) = encoded(wav, repeat)?;

    // A cache of its own for the words; the model and the server are the ones there are.
    let own = tempfile::tempdir()?;
    #[cfg(unix)]
    for dir in ["models", "bin"] {
        std::os::unix::fs::symlink(cache.join(dir), own.path().join(dir))?;
    }
    let mac_binary = std::env::var_os("LINEA_CRISPASR_BIN").map(PathBuf::from);
    let server: Arc<dyn Transcriber> = Arc::new(start_for_machine(&cache, ensure_model(&cache, |_| {}).await?, mac_binary.as_deref()).await?);

    // From 10 s before the playhead, as the page loads after a seek.
    let from = ((playhead_s / 10.0).floor() * 10.0).max(0.0);
    let mut song = webm.clone();
    song.clusters.retain(|&(at, _)| at as f64 >= from * 1000.0);
    // A long song (memory): the page loads as fast as it is read, and with a download all but the last
    // minute, so that both have their most at once.
    let pace: Vec<(f64, f64)> = match repeat {
        1 => AHEAD.iter().map(|&(s, loaded)| (s, from + loaded)).chain((8..60).map(|n| (n as f64 * 10.0, from + n as f64 * 10.0 + 80.0))).collect(),
        _ => vec![(0.0, if mode == "both" { duration_s - 60.0 } else { duration_s })],
    };
    let page: Arc<dyn PageAudio> = if mode == "download" { Arc::new(NoPage) } else { Arc::new(FakePage::paced(ID, &song, &pace)) };
    let fetcher = Arc::new(File { bytes: webm.file(), after: (mode != "page").then_some(download_s) });
    drop((webm, song));

    // The peak from here on.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    let (before, cpu_before) = (memory("VmRSS"), cpu());
    let started = Instant::now();
    let playhead = Arc::new(move || Some((playhead_s * 1000.0) as u64 + started.elapsed().as_millis() as u64));
    let request = SyncRequest {
        source: "probe".into(),
        title: String::new(),
        artist: String::new(),
        duration_ms: (duration_s * 1000.0) as u64,
        lines,
        video_id: Some(ID.into()),
        detected_at: started,
    };
    let mut updates = run(request, playhead, fetcher, page, server, own.path().to_path_buf());
    let mut times = 0;
    while let Some(update) = updates.recv().await {
        let ms = started.elapsed().as_millis();
        match update {
            SyncUpdate::Times(_) => times += 1,
            SyncUpdate::Status(SyncStatus::Corrected) => {
                println!("{ms:>7} ms  FIRST CORRECTION, {mode}");
                if std::env::var_os("PARTS_PROBE_FIRST").is_some() {
                    return Ok(());
                }
            }
            SyncUpdate::Status(status) => println!("{ms:>7} ms  {status:?}"),
        }
    }
    println!("{:>7} ms  ended, {times} times", started.elapsed().as_millis());
    if let Some((before, now)) = cpu_before.zip(cpu()) {
        println!("cpu: {:.1} s", now - before);
    }
    if let (Some(before), Some(peak)) = (before, memory("VmHWM")) {
        println!("memory: {} MB over the {before} MB before the session, for {} min", peak.saturating_sub(before), duration_s / 60.0);
    }
    Ok(())
}
