//! The gate's Step 6 (docs/plans/2026-12-14-fase1-extensao.md, Task 1): do the curated captions of real clips come by
//! yt-dlp, in the lyrics' own language, without a PO token, and how fast?
//!
//! Usage: `LINEA_CACHE_DIR=<dir> captions_gate <clips.json> <out.jsonl> [pause_s]`
//!
//! `clips.json` is what scripts/extension/measure-youtube.ts wrote: `{id, page: {title, artist}, durationMs}` per clip.
//! For each: the lyrics the app would find, their language, `--list-subs` (the reference), then the exact command of Task
//! 6's `subs_args`, with the pinned yt-dlp provisioned as the app does it. The calls are `pause_s` apart (4 by default) and
//! the first answer that takes this network for a robot ends it, with exit code 3.

use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::time::{Duration, Instant};

use linea_core::lyrics::{LrclibProvider, LyricsCache, LyricsTrackRequest, NetEaseProvider, Resolver};
use linea_sync::align::LyricLine;
use linea_sync::fetch::ensure_ytdlp;
use linea_sync::session::language_of;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clip {
    id: String,
    page: Option<Names>,
    duration_ms: Option<f64>,
}

#[derive(Deserialize)]
struct Names {
    title: String,
    artist: String,
}

/// The languages under `Available subtitles`, which are the ones somebody wrote: the automatic ones have their own table.
fn curated(listed: &str) -> Vec<String> {
    listed
        .lines()
        .skip_while(|line| !line.contains("Available subtitles for"))
        .skip_while(|line| !line.starts_with("Language"))
        .skip(1)
        .take_while(|line| !line.starts_with('[') && !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next().map(String::from))
        .collect()
}

struct Said {
    out: String,
    err: String,
    ms: u64,
}

fn run(bin: &Path, args: &[&str]) -> Result<Said, Box<dyn Error>> {
    let started = Instant::now();
    let output = Command::new(bin).args(args).output()?;
    Ok(Said {
        out: String::from_utf8_lossy(&output.stdout).into_owned(),
        err: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ms: started.elapsed().as_millis() as u64,
    })
}

fn robot(said: &Said) -> bool {
    said.err.contains("confirm you") && said.err.contains("not a bot")
}

#[tokio::main]
async fn main() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [clips, out, rest @ ..] = args.as_slice() else {
        return Err("usage: captions_gate <clips.json> <out.jsonl> [pause_s]".into());
    };
    let pause = Duration::from_secs(rest.first().map_or(Ok(4), |s| s.parse())?);
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);
    let clips: Vec<Clip> = serde_json::from_str(&std::fs::read_to_string(clips)?)?;
    let mut records = std::fs::File::create(out)?;
    let bin = ensure_ytdlp(&cache).await?;
    let resolver = Resolver::new(Arc::new(LrclibProvider::default()), Arc::new(NetEaseProvider::default()), LyricsCache::open(cache.join("lyrics")));
    for clip in clips {
        let Some(names) = clip.page else { continue };
        let track = LyricsTrackRequest {
            title: names.title,
            artist: names.artist,
            featured_artists: vec![],
            album: None,
            duration_ms: clip.duration_ms.map(|ms| ms as u64),
            video_id: None,
            source_url: None,
        };
        let found = resolver.resolve(&track).await.document;
        let lines: Vec<LyricLine> = found.iter().flat_map(|doc| &doc.lines).map(|line| LyricLine { id: line.id.clone(), text: line.text.clone(), timestamp_ms: line.timestamp_ms }).collect();
        let lang = language_of(&lines);
        let url = format!("https://www.youtube.com/watch?v={}", clip.id);
        tokio::time::sleep(pause).await;
        let listed = run(&bin, &["--list-subs", "--no-js-runtimes", "--no-warnings", &url])?;
        let all = curated(&listed.out);
        let ours = |code: &str| lang.is_some_and(|lang| code == lang || code.starts_with(&format!("{lang}-")));
        let mut record = json!({ "id": clip.id, "lyrics": !lines.is_empty(), "lang": lang, "curated": all, "listMs": listed.ms, "listError": listed.err });
        let mut refused = robot(&listed);
        if let (Some(lang), false) = (lang, refused) {
            let dir = tempfile::tempdir()?;
            let file = dir.path().join(&clip.id).display().to_string();
            tokio::time::sleep(pause).await;
            let langs = format!("{lang},{lang}-.*");
            let got = run(&bin, &["--skip-download", "--write-subs", "--no-write-auto-subs", "--sub-format", "json3", "--sub-langs", &langs, "--no-js-runtimes", "--no-warnings", "-o", &file, &url])?;
            let mut files: Vec<_> = std::fs::read_dir(dir.path())?
                .filter_map(Result::ok)
                .map(|entry| json!({ "name": entry.file_name().to_string_lossy(), "bytes": entry.metadata().map(|m| m.len()).unwrap_or(0) }))
                .collect();
            files.sort_by_key(|file| file["name"].to_string());
            refused = robot(&got);
            record["wanted"] = json!(all.iter().filter(|code| ours(code)).collect::<Vec<_>>());
            record["files"] = json!(files);
            record["ms"] = json!(got.ms);
            record["error"] = json!(got.err);
        }
        println!("{record}");
        writeln!(records, "{record}")?;
        if refused {
            eprintln!("captions_gate: YouTube takes this network for a robot; stopping");
            return Ok(ExitCode::from(3));
        }
    }
    Ok(ExitCode::SUCCESS)
}
