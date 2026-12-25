//! Linea translate: the lines of the lyrics in the person's language, by models that run on their machine.

/// Spike: loads a Marian model and translates `lines`, each with the token of the language it goes to.
pub fn opus(model: &std::path::Path, token: &str, lines: &[String], threads: usize, beam: usize) -> Result<(u128, u128, Vec<String>), String> {
    use ct2rs::{tokenizers::sentencepiece::Tokenizer, ComputeType, Config, TranslationOptions, Translator};
    let started = std::time::Instant::now();
    let config = Config { compute_type: ComputeType::INT8, num_threads_per_replica: threads, ..Default::default() };
    let tokenizer = Tokenizer::new(model).map_err(|e| e.to_string())?;
    let translator = Translator::with_tokenizer(model, tokenizer, &config).map_err(|e| e.to_string())?;
    let loaded = started.elapsed().as_millis();
    let started = std::time::Instant::now();
    let options = TranslationOptions { beam_size: beam, max_decoding_length: 128, ..Default::default() };
    let prefixes = vec![vec![token]; lines.len()];
    let answer = translator.translate_batch_with_source_prefix(lines, &prefixes, &options, None).map_err(|e| e.to_string())?;
    Ok((loaded, started.elapsed().as_millis(), answer.into_iter().map(|(text, _)| text).collect()))
}
