//! What Qwen is asked, and how its answer is read. The lines go as a JSON array of N strings, and the answer is held to
//! another of N by the server's grammar: a line can come back empty, never out of its place.

use serde_json::{json, Value};

use crate::{Done, Target};

/// Part of the cache's key: another prompt, another translation.
pub const PROMPT_VERSION: u32 = 1;
/// No line of lyrics needs as many; a model that never ends is cut here.
const TOKENS_PER_LINE: usize = 160;
/// Lines already translated that go along: at least the lesser of these (when there are as many), at most the greater. They
/// are dropped many at once, so that what the server has read of the conversation mostly stays good for the next batch.
const KEPT_BEFORE: (usize, usize) = (24, 48);
/// What they may take, in bytes of text: some 2 400 tokens in any script, of the 4 096 the server has.
const MOST_BEFORE_BYTES: usize = 7_000;

fn name_of(language: &str) -> &'static str {
    match language {
        "ar" => "Arabic",
        "de" => "German",
        "el" => "Greek",
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "it" => "Italian",
        "ja" => "Japanese",
        "ko" => "Korean",
        "nl" => "Dutch",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        _ => "another language",
    }
}

fn instructions(source: &str, target: Target) -> String {
    let (from, to) = (name_of(source), match target {
        Target::Pt => "Brazilian Portuguese",
        Target::En => "English",
    });
    format!(
        "You translate song lyrics from {from} into natural {to}, for a person who wants to understand the song while it plays. \
         Each message is a JSON array with consecutive lines of the same song. Answer with a JSON array of the same length: \
         the translation of each line, at the same position. Keep the meaning and the tone, say it as a native speaker of {to} \
         would, and never add, explain, join or skip lines. Words in other languages are translated into {to} too."
    )
}

/// Which of the batches translated before still go along: from here on.
fn kept_from(before: &[Done]) -> usize {
    let (least, most) = KEPT_BEFORE;
    // The first batches whose lines add up to `lines`.
    let first = |lines: usize| {
        let mut count = 0;
        before.iter().take_while(|done| { let taken = count < lines; count += done.lines.len(); taken }).count()
    };
    let bytes = |done: &Done| done.lines.iter().chain(done.said.iter().flatten()).map(String::len).sum::<usize>();
    let all: usize = before.iter().map(|done| done.lines.len()).sum();
    let mut dropped = if all > most { (all - least) / least * least } else { 0 };
    loop {
        let from = first(dropped);
        if before[from..].iter().map(bytes).sum::<usize>() <= MOST_BEFORE_BYTES {
            return from;
        }
        dropped += least / 2;
    }
}

/// `["a", "b"]`, spaced as the model writes it.
fn array<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    format!("[{}]", lines.map(|line| json!(line).to_string()).collect::<Vec<_>>().join(", "))
}

/// The body of `/v1/chat/completions` that translates `lines`. The batches before are the conversation so far: the model
/// keeps its words for what comes back (a chorus, who speaks to whom), and the server has read most of it already.
pub fn qwen_request(source: &str, target: Target, lines: &[String], before: &[Done]) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": instructions(source, target) })];
    for done in &before[kept_from(before)..] {
        messages.push(json!({ "role": "user", "content": array(done.lines.iter().map(String::as_str)) }));
        messages.push(json!({ "role": "assistant", "content": array(done.said.iter().map(|said| said.as_deref().unwrap_or(""))) }));
    }
    messages.push(json!({ "role": "user", "content": array(lines.iter().map(String::as_str)) }));
    json!({
        "messages": messages,
        "temperature": 0,
        "seed": 1,
        "max_tokens": TOKENS_PER_LINE * lines.len(),
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "lines",
                "strict": true,
                "schema": { "type": "array", "items": { "type": "string" }, "minItems": lines.len(), "maxItems": lines.len() },
            },
        },
    })
}

/// The answer's translations, the i-th for the i-th of `n` lines. What is empty, missing or no JSON is `None`.
pub fn parse_answer(n: usize, body: &str) -> Vec<Option<String>> {
    let said = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|answer| serde_json::from_str::<Vec<String>>(answer["choices"][0]["message"]["content"].as_str()?).ok())
        .unwrap_or_default();
    if said.len() != n {
        // The grammar holds it to `n`: one cut short, or another server.
        tracing::warn!(asked = n, said = said.len(), "an answer of another length");
    }
    let mut lines: Vec<Option<String>> = said.iter().take(n).map(|line| one_line(line)).collect();
    lines.resize(n, None);
    lines
}

/// The text on one line, without the spaces around it. `None` when nothing is left.
pub(crate) fn one_line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}
