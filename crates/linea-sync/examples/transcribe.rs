//! Transcribes a WAV file with the real CrispASR server, provisioned as the app does it: the model
//! and the binary in `$LINEA_CACHE_DIR` (downloaded and verified on first use), the backend from
//! `models/backend.json` or the capability rule. Mac: `$LINEA_CRISPASR_BIN` (Metal).
//! Prints `<start_ms>-<end_ms> <word>` lines, then `words: <count>`.
//!
//! Usage: `cargo run -p linea-sync --example transcribe -- <wav> [language]` (language defaults to `en`).

use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

use linea_sync::asr::{ensure_model, start_for_machine, Transcriber};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // The server's warnings (a crash comes with the end of its log) go to stderr.
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let mut args = std::env::args().skip(1);
    let wav = args.next().ok_or("usage: transcribe <wav> [language]")?;
    let language = args.next().unwrap_or_else(|| "en".into());
    let cache = PathBuf::from(std::env::var_os("LINEA_CACHE_DIR").ok_or("set LINEA_CACHE_DIR")?);

    let model = ensure_model(&cache, |percent| {
        if percent % 10 == 0 {
            eprintln!("model download: {percent}%");
        }
    })
    .await?;
    let mac_binary = std::env::var_os("LINEA_CRISPASR_BIN").map(PathBuf::from);
    let started = Instant::now();
    let server = start_for_machine(&cache, model, mac_binary.as_deref()).await?;
    let choice = std::fs::read_to_string(cache.join("models/backend.json")).unwrap_or_else(|_| "none (Mac build)".into());
    eprintln!("server ready in {:.1} s, backend.json {choice}", started.elapsed().as_secs_f32());
    // The server's own startup lines say which device it runs on.
    eprintln!("--- server log ---\n{}\n---", server.log_tail().await);

    let audio = std::fs::read(&wav)?;
    let started = Instant::now();
    let words = server.transcribe(audio, &language).await?;
    eprintln!("transcribed in {:.2} s, crashes {}", started.elapsed().as_secs_f32(), server.crashes());
    for word in &words {
        println!("{}-{} {}", word.start_ms, word.end_ms, word.text);
    }
    println!("words: {}", words.len());
    Ok(())
}
