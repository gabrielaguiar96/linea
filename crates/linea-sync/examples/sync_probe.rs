//! Runs one sync session against the real YouTube, yt-dlp and CrispASR, as the app does it, and
//! prints each update with the time since the session started (search and download included).
//! The speech server is started first; its startup time is printed apart.
//!
//! Usage: `sync_probe <source> <title> <artist> <duration_ms> <lrc_path> <playhead_ms>`, with
//! `LINEA_CACHE_DIR` set. The playhead advances in real time from `playhead_ms` (held still with
//! `SYNC_PROBE_FROZEN=1`). On the first
//! `Times` it prints the offset: the median of `time − LRC time` over the lines that have one.
//! After the session it downloads the picked video's format 140 again and decodes it (sample
//! count and duration), to show a real file decodes.
//!
//! The words cache (`<cache>/sync/words/`) is used as the app uses it: move it aside to measure
//! the network path.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use linea_sync::align::LyricLine;
use linea_sync::asr::{ensure_model, start_for_machine};
use linea_sync::audio::decode_m4a;
use linea_sync::fetch::{AudioFetcher, FetchError, SourceKind, YtDlp};
use linea_sync::session::{language_of, run, SyncRequest, SyncUpdate};

// Origem: lyric-overlay-plus 10c20deb:scripts/asr-benchmark.mjs (parseLrcLines)
/// The spike's `parseLrcLines`: every `[mm:ss.xx]` tag of a line with text is a line; lines
/// without text are skipped; no sorting.
fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let tag = regex::Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").expect("valid regex");
    let mut lines = Vec::new();
    for raw in text.lines() {
        let stamps: Vec<u64> = tag
            .captures_iter(raw)
            .filter_map(|c| Some(((c[1].parse::<f64>().ok()? * 60.0 + c[2].parse::<f64>().ok()?) * 1000.0).round() as u64))
            .collect();
        let body = tag.replace_all(raw, "").trim().to_string();
        if stamps.is_empty() || body.is_empty() {
            continue;
        }
        for stamp in stamps {
            lines.push(LyricLine { id: format!("lrc-{}", lines.len() + 1), text: body.clone(), timestamp_ms: Some(stamp) });
        }
    }
    lines
}

/// The real yt-dlp, remembering the picked id and timing each call.
struct Recording {
    inner: YtDlp,
    picked: Mutex<Option<String>>,
    started: Instant,
}

#[async_trait::async_trait]
impl AudioFetcher for Recording {
    async fn find(&self, kind: SourceKind, title: &str, artist: &str, duration_ms: u64) -> Result<Option<String>, FetchError> {
        let at = Instant::now();
        let found = self.inner.find(kind, title, artist, duration_ms).await;
        eprintln!("  find {kind:?} -> {found:?} in {} ms", at.elapsed().as_millis());
        if let Ok(Some(id)) = &found {
            *self.picked.lock().unwrap() = Some(id.clone());
        }
        found
    }

    async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError> {
        let at = Instant::now();
        let file = self.inner.download(video_id, dir).await;
        let size = file.as_ref().ok().and_then(|f| std::fs::metadata(f).ok()).map_or(0, |m| m.len());
        eprintln!(
            "  download {video_id}: {size} bytes in {} ms (session +{} ms)",
            at.elapsed().as_millis(),
            self.started.elapsed().as_millis()
        );
        file
    }
}

fn median(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    let n = values.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(values[n / 2]),
        _ => Some((values[n / 2 - 1] + values[n / 2]) / 2),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, title, artist, duration_ms, lrc_path, playhead_ms] = args.as_slice() else {
        return Err("usage: sync_probe <source> <title> <artist> <duration_ms> <lrc_path> <playhead_ms>".into());
    };
    let (duration_ms, playhead_ms): (u64, u64) = (duration_ms.parse()?, playhead_ms.parse()?);
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);
    let lines = parse_lrc(&std::fs::read_to_string(lrc_path)?);
    eprintln!("{} lines, language {:?}", lines.len(), language_of(&lines));

    let model = ensure_model(&cache, |_| {}).await?;
    let at = Instant::now();
    let server = start_for_machine(&cache, model).await?;
    let choice = std::fs::read_to_string(cache.join("models/backend.json")).unwrap_or_else(|_| "none (Mac build)".into());
    let devices: Vec<String> = server.log_tail().await.lines().filter(|l| l.contains("ggml_vulkan: 0") || l.contains("backend")).map(String::from).collect();
    eprintln!("server ready in {} ms, backend.json {choice}, {devices:?}", at.elapsed().as_millis());
    let ytdlp = YtDlp::new(&cache).await?;

    let started = Instant::now();
    let fetcher = Arc::new(Recording { inner: ytdlp, picked: Mutex::new(None), started });
    // `SYNC_PROBE_FROZEN=1` holds the playhead still, to place the chunks where the spike placed them.
    let frozen = std::env::var_os("SYNC_PROBE_FROZEN").is_some();
    let playhead = Arc::new(move || Some(playhead_ms + if frozen { 0 } else { started.elapsed().as_millis() as u64 }));
    let request = SyncRequest { source: source.clone(), title: title.clone(), artist: artist.clone(), duration_ms, lines: lines.clone() };
    let mut rx = run(request, playhead, fetcher.clone(), Arc::new(server), cache.clone());
    let mut first = true;
    let mut updates = 0;
    while let Some(update) = rx.recv().await {
        let ms = started.elapsed().as_millis();
        match update {
            SyncUpdate::Status(status) => println!("{ms:>7} ms  status {}", serde_json::to_string(&status)?),
            SyncUpdate::Times(times) => {
                updates += 1;
                let offsets: Vec<i64> = times
                    .iter()
                    .zip(&lines)
                    .filter_map(|(t, l)| Some(t.as_ref().copied()? as i64 - l.timestamp_ms? as i64))
                    .collect();
                let timed = offsets.len();
                let offset = median(offsets);
                if first {
                    println!("{ms:>7} ms  FIRST CORRECTION offset {offset:?} ms ({timed}/{} lines timed)", lines.len());
                    first = false;
                } else {
                    println!("{ms:>7} ms  times #{updates} median offset {offset:?} ms");
                }
            }
        }
    }
    println!("{:>7} ms  session ended", started.elapsed().as_millis());

    let picked = fetcher.picked.lock().unwrap().clone();
    if let Some(id) = picked {
        let dir = tempfile::Builder::new().prefix("probe-").tempdir_in(&cache)?;
        let file = fetcher.inner.download(&id, dir.path()).await?;
        let at = Instant::now();
        let pcm = decode_m4a(&file)?;
        println!(
            "format 140 {id}: {} bytes, {} samples at 16 kHz = {:.2} s (track {:.2} s), decoded in {} ms",
            std::fs::metadata(&file)?.len(),
            pcm.0.len(),
            pcm.0.len() as f64 / 16_000.0,
            duration_ms as f64 / 1000.0,
            at.elapsed().as_millis()
        );
    }
    Ok(())
}
