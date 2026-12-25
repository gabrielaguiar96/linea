//! The Opus-MT models, inside this process: CTranslate2 (`ct2rs`) on the CPU, in int8, one line at a time.

use std::path::Path;
use std::sync::Arc;

use ct2rs::tokenizers::sentencepiece::Tokenizer;
use ct2rs::{ComputeType, Config, TranslationOptions, Translator};
use linea_runtime::Accelerator;

use crate::prompt::one_line;
use crate::TranslateError;

/// What CTranslate2 loads on Windows as it is first used: Visual C++'s OpenMP. The app itself opens without it, since its
/// program only loads it then (src-tauri/build.rs).
pub(crate) const WINDOWS_RUNTIME_DLLS: [&str; 1] = ["VCOMP140.dll"];
/// Threads, as many as the servers'; never more than the machine has.
const MAX_THREADS: usize = 6;
/// Ways of saying it that are followed at a time: what the samples were judged with.
const BEAMS: usize = 4;
/// Tokens of a line's translation, at most.
const MOST_TOKENS: usize = 128;

pub(crate) struct Opus {
    model: Arc<Translator<Tokenizer>>,
    /// Asks for the target language.
    token: &'static str,
}

impl Opus {
    /// Loads the model of `folder` (some 240 MB), off the async threads.
    pub(crate) async fn load(folder: &Path, token: &'static str) -> Result<Self, TranslateError> {
        let folder = folder.to_path_buf();
        let load = move || {
            let threads = std::thread::available_parallelism().map_or(MAX_THREADS, |n| n.get().min(MAX_THREADS));
            let config = Config { compute_type: ComputeType::INT8, num_threads_per_replica: threads, ..Default::default() };
            Translator::with_tokenizer(&folder, Tokenizer::new(&folder)?, &config)
        };
        let model = tokio::task::spawn_blocking(load).await.map_err(|e| TranslateError::Start(e.to_string()))?;
        Ok(Self { model: Arc::new(model.map_err(|e| TranslateError::Start(format!("{e:#}")))?), token })
    }

    pub(crate) async fn translate(&self, lines: &[String]) -> Result<Vec<Option<String>>, TranslateError> {
        let turn = Accelerator::global().batch().await;
        let (model, token, lines) = (self.model.clone(), self.token, lines.to_vec());
        let work = move || {
            // Until the work ends, also when nobody waits for it any more.
            let _turn = turn;
            let options = TranslationOptions { beam_size: BEAMS, max_decoding_length: MOST_TOKENS, ..Default::default() };
            model.translate_batch_with_source_prefix(&lines, &vec![vec![token]; lines.len()], &options, None)
        };
        let said = tokio::task::spawn_blocking(work).await.map_err(|e| TranslateError::Batch(e.to_string()))?;
        Ok(said.map_err(|e| TranslateError::Batch(format!("{e:#}")))?.iter().map(|(text, _)| one_line(text)).collect())
    }
}
