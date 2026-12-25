//! Translates lyrics as the app does (the route, the session, the models of `$LINEA_CACHE_DIR`, downloaded on first use), and
//! tells how long it took, what it held in memory and what it said. It is how the translation is measured on a machine
//! (docs/spikes/sync-gate/results/translation.md).
//!
//! Usage: `translate_gate [--target pt|en] [--batch N[,N]] [--no-context] [--quiet] [--for SECONDS] FILE...`
//!
//! Each FILE is named after its language (`ko.txt`) and has a line of the lyrics on each line. `--batch` is for trying other
//! sizes than this machine's, each over all the files; `--no-context` sends each batch without the ones before; `--quiet` leaves the lines out;
//! `--for` goes over the files again and again, until it is that long since the first translation (scripts/translate/contention.sh).

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use linea_translate::cache::TranslationCache;
use linea_translate::provision::Pins;
use linea_translate::route::LANGUAGES;
use linea_translate::session::{run, TranslationEvent, TranslationRequest, TranslationStatus};
use linea_translate::{route, Done, Engine, Local, Progress, Target, TranslateError, Translator};

struct Tuned {
    local: Arc<Local>,
    /// `None`: this machine's.
    batch: Option<usize>,
    context: bool,
}

#[async_trait::async_trait]
impl Translator for Tuned {
    async fn prepare(&self, engine: Engine, progress: Progress) -> Result<usize, TranslateError> {
        let own = self.local.prepare(engine, progress).await?;
        Ok(self.batch.unwrap_or(own))
    }

    async fn translate(&self, engine: Engine, source: &str, target: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        let started = Instant::now();
        let said = self.local.translate(engine, source, target, lines, if self.context { before } else { &[] }).await;
        let empty = said.as_ref().map_or(lines.len(), |said| said.iter().filter(|line| line.is_none()).count());
        eprintln!("  batch of {} in {} ms, {empty} empty", lines.len(), started.elapsed().as_millis());
        said
    }

    fn release(&self) {
        self.local.release();
    }
}

/// The most memory that this process and the server have held, as the system tells it.
fn memory() -> String {
    let this = std::process::id();
    let script = if cfg!(windows) {
        format!(
            "Get-Process | Where-Object {{ $_.Id -eq {this} -or $_.Name -match 'llama-server|crispasr' }} | \
             ForEach-Object {{ '{{0}}: peak {{1}} MiB' -f $_.Name, [int]($_.PeakWorkingSet64 / 1MB) }}"
        )
    } else if cfg!(target_os = "macos") {
        format!(
            "for p in {this} $(pgrep 'llama-server|crispasr'); do echo \"$(ps -o comm= -p $p | xargs basename): \
             rss $(($(ps -o rss= -p $p) / 1024)) MiB, $(/usr/bin/footprint $p 2>/dev/null | grep -iE 'phys_footprint' | tr -s ' \\t\\n' ' ')\"; done"
        )
    } else {
        format!("for p in {this} $(pgrep 'llama-server|crispasr'); do echo \"$(cat /proc/$p/comm): $(grep -E 'VmHWM|RssAnon' /proc/$p/status | tr -s ' \\t\\n' ' ')\"; done")
    };
    let (shell, flag) = if cfg!(windows) { ("powershell", "-Command") } else { ("sh", "-c") };
    let told = Command::new(shell).args([flag, &script]).output().map(|told| String::from_utf8_lossy(&told.stdout).into_owned());
    told.unwrap_or_else(|error| error.to_string())
}

fn language_of(file: &Path) -> Option<&'static str> {
    let name = file.file_stem()?.to_str()?;
    LANGUAGES.into_iter().find(|language| *language == name)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let (mut target, mut batches, mut context, mut quiet, mut lasting) = (Target::Pt, vec![None], true, false, Duration::ZERO);
    let mut files: Vec<PathBuf> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--target" => target = if value()? == "en" { Target::En } else { Target::Pt },
            "--batch" => batches = value()?.split(',').map(|n| n.parse().map(Some)).collect::<Result<_, _>>()?,
            "--no-context" => context = false,
            "--quiet" => quiet = true,
            "--for" => lasting = Duration::from_secs(value()?.parse()?),
            _ => files.push(arg.into()),
        }
    }
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);
    let local = Arc::new(Local::new(&cache, Pins::default()));
    // Nothing is taken from a run before.
    let kept = tempfile::tempdir()?;
    let mut prepared: Vec<Engine> = Vec::new();
    let mut lost = 0;
    let mut began: Option<Instant> = None;
    let mut round = 0;
    loop {
        for batch in &batches {
            let translator = Arc::new(Tuned { local: local.clone(), batch: *batch, context });
            for file in &files {
                let language = language_of(file).ok_or(format!("{}: named after no language", file.display()))?;
                let Some(engine) = route(language, target) else {
                    println!("## {language} to {}: nothing to translate", target.code());
                    continue;
                };
                if !prepared.contains(&engine) {
                    let started = Instant::now();
                    let size = local.prepare(engine, Box::new(|percent| if percent % 25 == 0 { eprintln!("download: {percent}%") })).await?;
                    println!("# {engine:?} ready in {} ms, {size} lines at a time", started.elapsed().as_millis());
                    if engine == Engine::Qwen {
                        eprintln!("--- server log ---\n{}\n---", local.server_log().await.unwrap_or_default());
                    }
                    prepared.push(engine);
                }
                let began = *began.get_or_insert_with(Instant::now);
                let text = std::fs::read_to_string(file)?;
                let lines: Vec<(String, String)> =
                    text.lines().filter(|line| !line.trim().is_empty()).enumerate().map(|(i, line)| (i.to_string(), line.to_string())).collect();
                let request = TranslationRequest { language: Some(language), target, lines: lines.clone() };
                round += 1;
                let mut events = run(request, tokio::sync::watch::channel(None).1, translator.clone(), TranslationCache::new(kept.path().join(round.to_string())));
                let (started, mut first, mut said) = (Instant::now(), None, Default::default());
                while let Some(event) = events.recv().await {
                    match event {
                        TranslationEvent::Lines(lines) | TranslationEvent::Kept(lines) => {
                            first.get_or_insert_with(|| started.elapsed().as_millis());
                            said = lines;
                        }
                        TranslationEvent::Status(TranslationStatus::Unavailable { reason }) => return Err(reason.into()),
                        TranslationEvent::Status(_) => {}
                    }
                }
                let size = batch.map_or("own".to_string(), |n| n.to_string());
                lost += lines.len() - said.len();
                println!(
                    "## {language} to {}, {engine:?}, batch {size}, context {context}: first {} ms, all {} lines {} ms, {} without a translation",
                    target.code(),
                    first.unwrap_or_default(),
                    lines.len(),
                    started.elapsed().as_millis(),
                    lines.len() - said.len(),
                );
                if !quiet {
                    for (id, line) in &lines {
                        println!("  {line} => {}", said.get(id).map_or("(none)", String::as_str));
                    }
                }
                if !lasting.is_zero() && began.elapsed() >= lasting {
                    println!("{}", memory());
                    return Ok(());
                }
            }
        }
        if lasting.is_zero() {
            break;
        }
    }
    println!("{lost} lines without a translation in all\n{}", memory());
    Ok(())
}
