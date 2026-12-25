//! One track's translation: from the line being sung to the end, then from the top to it, in batches, each shown as it
//! comes.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::mpsc;

use crate::cache::{Lines, TranslationCache};
use crate::route::LANGUAGES;
use crate::{route, Done, Engine, Target, Translator};

/// Events that wait to be read; a session goes on only as they are.
const EVENTS: usize = 32;

/// The lyrics to translate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationRequest {
    /// ISO-639-1, by the one detector (`language_of`). `None`: none of its languages.
    pub language: Option<&'static str>,
    pub target: Target,
    /// The id and the text of each line with something to translate: no instrumental ones, no empty ones.
    pub lines: Vec<(String, String)>,
    /// The line being sung, by its place in `lines`. `None` (nothing is being sung, or the lyrics have no times): from the top.
    pub playhead_line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum TranslationStatus {
    /// The engine's model is downloading (first use), then loading.
    Preparing { percent: u8 },
    /// `done` of the `total` lines went through the engine.
    Translating { done: usize, total: usize },
    Done,
    /// There will be no translation. `reason`:
    /// - `language`: the lyrics are in none of the languages the engines know;
    /// - `same-language`: they are in the person's already;
    /// - `model`, `runtime`, `windows-runtime`, `unsupported`: [`TranslateError::reason`](crate::TranslateError::reason).
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslationEvent {
    Status(TranslationStatus),
    /// All the translations so far, by line id. A line whose translation says the same as it does has none.
    Lines(HashMap<String, String>),
}

/// Starts the session and returns at once. It ends when the receiver is dropped, a batch in hand included. A `Status` is
/// always the first event, and `Done` or `Unavailable` the last one, but for a translation made before: that is `Done` and
/// then its `Lines`.
pub fn run(request: TranslationRequest, translator: Arc<dyn Translator>, cache: TranslationCache) -> mpsc::Receiver<TranslationEvent> {
    let (events, received) = mpsc::channel(EVENTS);
    tokio::spawn(async move {
        tokio::select! {
            () = translate(request, translator, cache, &events) => {}
            () = events.closed() => {}
        }
    });
    received
}

type Events = mpsc::Sender<TranslationEvent>;

async fn status(events: &Events, status: TranslationStatus) {
    let _ = events.send(TranslationEvent::Status(status)).await;
}

async fn translate(request: TranslationRequest, translator: Arc<dyn Translator>, cache: TranslationCache, events: &Events) {
    let TranslationRequest { language, target, lines, playhead_line } = request;
    let unavailable = |reason: &str| status(events, TranslationStatus::Unavailable { reason: reason.into() });
    let Some(source) = language.filter(|language| LANGUAGES.contains(language)) else { return unavailable("language").await };
    let Some(engine) = route(source, target) else { return unavailable("same-language").await };
    let (ids, texts): (Vec<String>, Vec<String>) = lines.into_iter().unzip();
    let shown = |said: &Lines| {
        let with = ids.iter().zip(said).filter_map(|(id, said)| Some((id.clone(), said.clone()?)));
        TranslationEvent::Lines(with.collect())
    };
    let key = TranslationCache::key(engine, source, target, &texts);
    if let Some(said) = cache.get(&key).await.filter(|said| said.len() == texts.len()) {
        status(events, TranslationStatus::Done).await;
        let _ = events.send(shown(&said)).await;
        return;
    }

    status(events, TranslationStatus::Preparing { percent: 0 }).await;
    let size = match translator.prepare(engine, percents(events)).await {
        Ok(size) => size,
        Err(error) => {
            tracing::warn!(?engine, %error, "no translator");
            return unavailable(error.reason()).await;
        }
    };
    let total = texts.len();
    status(events, TranslationStatus::Translating { done: 0, total }).await;
    let mut said: Lines = vec![None; total];
    let (mut before, mut done, mut lost) = (Vec::new(), 0, false);
    for batch in batches(total, playhead_line, size) {
        done += batch.len();
        match batch_of(&*translator, engine, source, target, &texts[batch.clone()], &before).await {
            Some(answer) => {
                for (at, line) in batch.zip(&answer.said) {
                    said[at] = line.as_deref().map(|line| ending_as(&texts[at], line)).filter(|line| !says_the_same(line, &texts[at]));
                }
                before.push(answer);
                let _ = events.send(shown(&said)).await;
            }
            None => lost = true,
        }
        status(events, TranslationStatus::Translating { done, total }).await;
    }
    // One with lines lost to a server that failed is made again the next time.
    if !lost {
        cache.put(&key, &said).await;
    }
    status(events, TranslationStatus::Done).await;
}

async fn batch_of(translator: &dyn Translator, engine: Engine, source: &str, target: Target, lines: &[String], before: &[Done]) -> Option<Done> {
    match translator.translate(engine, source, target, lines, before).await {
        Ok(said) => Some(Done { lines: lines.to_vec(), said }),
        Err(error) => {
            tracing::warn!(?engine, lines = lines.len(), %error, "lines left without a translation");
            None
        }
    }
}

/// Tells each new percent of the download, but for the first 0, already said. One that finds the channel full is not
/// told: the next one is.
fn percents(events: &Events) -> crate::Progress {
    let (events, last) = (events.downgrade(), std::sync::atomic::AtomicU8::new(0));
    Box::new(move |percent| {
        if last.swap(percent, std::sync::atomic::Ordering::Relaxed) != percent {
            if let Some(events) = events.upgrade() {
                let _ = events.try_send(TranslationEvent::Status(TranslationStatus::Preparing { percent }));
            }
        }
    })
}

/// The batches of at most `size` lines, in the order they are translated: from the line being sung to the end, then from
/// the top to it.
fn batches(total: usize, playhead_line: Option<usize>, size: usize) -> Vec<Range<usize>> {
    let from = playhead_line.filter(|line| *line < total).unwrap_or(0);
    let cut = |lines: Range<usize>| lines.clone().step_by(size.max(1)).map(move |at| at..(at + size.max(1)).min(lines.end));
    cut(from..total).chain(cut(0..from)).collect()
}

/// `said` without the full stop that the engines, taught on prose, give to a line that has none.
pub(crate) fn ending_as(line: &str, said: &str) -> String {
    let added = said.ends_with('.') && !said.ends_with("..") && !line.trim_end().ends_with(['.', '。', '．']);
    said.strip_suffix('.').filter(|_| added).unwrap_or(said).to_string()
}

/// The same words, whatever the case, the punctuation and the spaces around them.
fn says_the_same(a: &str, b: &str) -> bool {
    let words = |text: &str| {
        let kept: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
        kept.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    words(a) == words(b)
}
