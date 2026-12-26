//! One track's translation, in batches, each shown as it comes: always the lines from the one being sung on, wherever the
//! person takes the song meanwhile, and then the ones left before it.

use std::ops::Range;
use std::sync::Arc;

pub use linea_core::playback::{TranslationEvent, TranslationRequest, TranslationStatus};
use tokio::sync::{mpsc, watch};

use crate::cache::{Lines, TranslationCache};
use crate::prompt::runs_on;
use crate::route::LANGUAGES;
use crate::writing::in_writing_of;
use crate::{route, Done, Engine, Target, Translator};

/// Lines that one batch may see sung: 3 of a quick song, on a machine that takes 9 s for each.
const MOST_WENT_BY: usize = 3;
/// Events that wait to be read; a session goes on only as they are.
const EVENTS: usize = 32;

/// Starts the session and returns at once. `playhead` is the line being sung, by its place in the request's; `None` (nothing is
/// being sung, or the lyrics have no times): from the top. It ends when the receiver is dropped, a batch in hand included. A `Status` is
/// always the first event, and `Done` or `Unavailable` the last one, but for a translation made before: that is one `Kept`.
pub fn run(request: TranslationRequest, playhead: Playhead, translator: Arc<dyn Translator>, cache: TranslationCache) -> mpsc::Receiver<TranslationEvent> {
    let (events, received) = mpsc::channel(EVENTS);
    tokio::spawn(async move {
        tokio::select! {
            () = translate(request, playhead, translator, cache, &events) => {}
            () = events.closed() => {}
        }
    });
    received
}

type Events = mpsc::Sender<TranslationEvent>;
type Playhead = watch::Receiver<Option<usize>>;

async fn status(events: &Events, status: TranslationStatus) {
    let _ = events.send(TranslationEvent::Status(status)).await;
}

async fn translate(request: TranslationRequest, playhead: Playhead, translator: Arc<dyn Translator>, cache: TranslationCache, events: &Events) {
    let TranslationRequest { language, target, lines } = request;
    let unavailable = |reason: &str| status(events, TranslationStatus::Unavailable { reason: reason.into() });
    let Some(source) = language.filter(|language| LANGUAGES.contains(language)) else { return unavailable("language").await };
    let Some(engine) = route(source, target) else { return unavailable("same-language").await };
    let (ids, texts): (Vec<String>, Vec<String>) = lines.into_iter().unzip();
    let shown = |said: &Lines| {
        let with = ids.iter().zip(said).filter_map(|(id, said)| Some((id.clone(), said.clone()?)));
        with.collect()
    };
    let key = TranslationCache::key(engine, source, target, &texts);
    if let Some(said) = cache.get(&key).await.filter(|said| said.len() == texts.len()) {
        let _ = events.send(TranslationEvent::Kept(shown(&said))).await;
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
    let (mut before, mut lost, mut asked) = (Vec::new(), false, vec![false; total]);
    // Lines sung during the last batch.
    let mut went_by = 0;
    loop {
        let now = *playhead.borrow();
        let Some(batch) = next_batch(&asked, now, size, went_by) else { break };
        asked[batch.clone()].fill(true);
        let done = asked.iter().filter(|asked| **asked).count();
        match batch_of(&*translator, engine, source, target, &texts[batch.clone()], &before).await {
            Some(answer) => {
                let mut example = true;
                for (at, line) in batch.zip(&answer.said) {
                    let Some(line) = line.as_deref() else { continue };
                    // It may stop the next time, with other lines before it. An engine that writes a word in another writing
                    // does so every time: the line has no translation, and that is kept.
                    let (ends, read) = (!runs_on(&texts[at], line), in_writing_of(target, line));
                    lost |= !ends;
                    example &= ends && read;
                    said[at] = Some(ending_as(&texts[at], line)).filter(|line| ends && read && !says_the_same(line, &texts[at]));
                }
                // The next ones would be translated as it was.
                if example {
                    before.push(answer);
                }
                let _ = events.send(TranslationEvent::Lines(shown(&said))).await;
            }
            None => lost = true,
        }
        // More than a few is a skip, and says nothing of how long a batch takes.
        went_by = playhead.borrow().unwrap_or(0).checked_sub(now.unwrap_or(0)).filter(|lines| *lines <= MOST_WENT_BY).unwrap_or(0);
        status(events, TranslationStatus::Translating { done, total }).await;
    }
    // One with lines lost, to a server that failed or an answer that was none, is made again the next time.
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

/// The lines that go next, `size` in a row at most: from the first one not `asked` yet of those from the line being sung to the
/// end, or, with none left there, of those from the top. One line at a time, on a machine that is slow, the first to go is the
/// one that will come next as its translation is there: past the one being sung by as many as `went_by` during the last
/// batch, and one more. With the one being sung first, each would come late for as long as the machine is behind. `None`: they
/// all went.
fn next_batch(asked: &[bool], playhead: Option<usize>, size: usize, went_by: usize) -> Option<Range<usize>> {
    let sung = playhead.filter(|line| *line < asked.len());
    let from = sung.unwrap_or(0);
    let next = sung.filter(|_| size == 1).map(|line| line + went_by + 1).filter(|line| *line < asked.len());
    let first = next.into_iter().chain(from..asked.len()).chain(0..from).find(|line| !asked[*line])?;
    let row = asked[first..].iter().take(size.max(1)).take_while(|asked| !**asked).count();
    Some(first..first + row)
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
