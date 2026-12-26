//! What Qwen is asked, and how its answer is read. The lines go as a JSON array of N strings, and the answer is held to
//! another of N, in the writing of the person's language, by a grammar: a line can come back empty, never out of its place.

use serde_json::{json, Value};

use crate::writing::grammar_class;
use crate::{Done, Target};

/// Part of the cache's key: another prompt, another translation.
pub const PROMPT_VERSION: u32 = 3;
/// Tokens the server has for a request and its answer. The model's own context (256 K) would take GB.
pub(crate) const CONTEXT: usize = 4_096;
/// No line of lyrics needs as many; a model that never ends is cut here.
const TOKENS_PER_LINE: usize = 160;
/// Lines already translated that go along: at least the lesser of these (when there are as many), at most the greater. They
/// are dropped many at once, so that what the server has read of the conversation mostly stays good for the next batch.
const KEPT_BEFORE: (usize, usize) = (24, 48);
/// Bytes of text to a token, at the least: the scripts of the languages here take 2 to 4.
const BYTES_PER_TOKEN: usize = 2;
/// What the template puts around a message, in bytes at that rate.
const AROUND_MESSAGE: usize = 12;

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

/// The same instructions in Portuguese, for one line at a time into it. Asked in English, Qwen answered a Chinese song's first line
/// in English, and with it before them the 23 others; in Portuguese it had 47 % of the lines right, against 35 %. With 8
/// lines at a time neither happens (docs/spikes/sync-gate/results/translation.md).
fn instructions_in_portuguese(source: &str) -> String {
    let from = match source {
        "ar" => "árabe",
        "de" => "alemão",
        "el" => "grego",
        "en" => "inglês",
        "es" => "espanhol",
        "fr" => "francês",
        "it" => "italiano",
        "ja" => "japonês",
        "ko" => "coreano",
        "nl" => "holandês",
        "pl" => "polonês",
        "vi" => "vietnamita",
        "zh" => "chinês",
        _ => "outra língua",
    };
    format!(
        "Você traduz letras de música do {from} para o português do Brasil natural, para quem quer entender a música enquanto ela toca. \
         Cada mensagem é uma lista JSON com versos seguidos da mesma música. Responda com uma lista JSON do mesmo tamanho: a tradução \
         de cada verso, na mesma posição. Preserve o sentido e o tom, diga como um brasileiro diria, e nunca acrescente, explique, \
         junte nem pule versos. Palavras em outras línguas também são traduzidas."
    )
}

fn instructions(source: &str, target: Target, lines: usize) -> String {
    if target == Target::Pt && lines == 1 {
        return instructions_in_portuguese(source);
    }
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

/// Which of the batches translated before still go along, in `room` bytes at most: from here on.
fn kept_from(before: &[Done], room: usize) -> usize {
    let (least, most) = KEPT_BEFORE;
    // The first batches whose lines add up to `lines`.
    let first = |lines: usize| {
        let mut count = 0;
        before.iter().take_while(|done| { let taken = count < lines; count += done.lines.len(); taken }).count()
    };
    let bytes = |done: &Done| [asked(&done.lines), answered(done)].iter().map(|text| text.len() + AROUND_MESSAGE).sum::<usize>();
    let all: usize = before.iter().map(|done| done.lines.len()).sum();
    let mut dropped = if all > most { (all - least) / least * least } else { 0 };
    loop {
        let from = first(dropped);
        if before[from..].iter().map(bytes).sum::<usize>() <= room {
            return from;
        }
        dropped += least / 2;
    }
}

/// `["a", "b"]`, spaced as the model writes it.
fn array<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    format!("[{}]", lines.map(|line| json!(line).to_string()).collect::<Vec<_>>().join(", "))
}

fn asked(lines: &[String]) -> String {
    array(lines.iter().map(String::as_str))
}

fn answered(done: &Done) -> String {
    array(done.said.iter().map(|said| said.as_deref().unwrap_or("")))
}

/// The grammar of the answer: a JSON array of exactly `n` strings, in the writing of the person's language. Without the
/// writing, Qwen leaves a word as it was in one line of a thousand or so ("At坐 na parada"). JSON's `\u` escapes are left
/// out: they could write any character.
fn list_of(n: usize, target: Target) -> String {
    let lines = vec!["line"; n].join(" \", \" ");
    format!("root ::= \"[\" {lines} \"]\"\nline ::= \"\\\"\" char* \"\\\"\"\nchar ::= {} | \"\\\\\" [\"\\\\/n]\n", grammar_class(target, &['"', '\\']))
}

/// The body of `/v1/chat/completions` that translates `lines`. The batches before are the conversation so far: the model
/// keeps its words for what comes back (a chorus, who speaks to whom), and the server has read most of it already.
pub fn qwen_request(source: &str, target: Target, lines: &[String], before: &[Done]) -> Value {
    let (instructions, now, most_tokens) = (instructions(source, target, lines.len()), asked(lines), TOKENS_PER_LINE * lines.len());
    // The answer has its place in the context before what was said does, or it would be cut in the middle.
    let taken = instructions.len() + now.len() + 2 * AROUND_MESSAGE;
    let room = (CONTEXT.saturating_sub(most_tokens) * BYTES_PER_TOKEN).saturating_sub(taken);
    let mut messages = vec![json!({ "role": "system", "content": instructions })];
    for done in &before[kept_from(before, room)..] {
        messages.push(json!({ "role": "user", "content": asked(&done.lines) }));
        messages.push(json!({ "role": "assistant", "content": answered(done) }));
    }
    messages.push(json!({ "role": "user", "content": now }));
    json!({
        "messages": messages,
        "temperature": 0,
        "seed": 1,
        "max_tokens": most_tokens,
        "grammar": list_of(lines.len(), target),
    })
}

/// The answer's translations, the i-th for the i-th of `n` lines; `None` for one that came back empty. An answer cut short, of
/// another length or that is no JSON says nothing of any line: which one each string is for is not known. The error is why.
pub fn parse_answer(n: usize, body: &str) -> Result<Vec<Option<String>>, String> {
    let answer: Value = serde_json::from_str(body).map_err(|error| format!("no JSON: {error}"))?;
    let choice = &answer["choices"][0];
    if let Some(reason) = choice["finish_reason"].as_str().filter(|reason| *reason != "stop") {
        return Err(format!("it ended by {reason}"));
    }
    let content = choice["message"]["content"].as_str().ok_or("no answer in it")?;
    let said: Vec<String> = serde_json::from_str(content).map_err(|error| format!("no list of lines: {error}"))?;
    if said.len() != n {
        return Err(format!("{} lines for {n}", said.len()));
    }
    Ok(said.iter().map(|line| one_line(line)).collect())
}

/// Whether `said` is far too long to be what `line` says: a model that went on, saying the same again and again. A Chinese,
/// Japanese or Korean character is up to a word of the languages here.
pub(crate) fn runs_on(line: &str, said: &str) -> bool {
    let most: usize = line.chars().map(|c| if c >= '\u{1100}' { 6 } else { 3 }).sum();
    said.chars().count() > 60 + most
}

/// The text on one line, without the spaces around it. `None` when nothing is left.
pub(crate) fn one_line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}
