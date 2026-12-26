//! What the lines of the lyrics say in the person's language, from Linea's own server (`server/translate`). What leaves this
//! machine is which lyrics they are, by the catalog they came from and their number in it, and the language wanted: never a
//! word of them. The server finds the lyrics itself, and its answer says what each line says by the line's key ([`verse`]).
mod cache;
mod languages;
mod verse;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use linea_core::http::read_capped;
use linea_core::playback::{Translated, TranslationProvider, TranslationRequest};
pub use linea_core::playback::Target;
use serde::{Deserialize, Serialize};

use cache::{Kept, TranslationCache};
pub use languages::is_translated;
use verse::{of_lines, Verses};

/// New lyrics take the server seconds: it answers once it has the whole translation.
const TIMEOUT: Duration = Duration::from_secs(90);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// No translation is near this long.
const MAX_ANSWER_BYTES: usize = 512 * 1024;
/// Of an answer that does not say when to ask again.
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// All that is sent. The server refuses a request with anything else in it.
#[derive(Serialize)]
struct Asked<'a> {
    source: &'a str,
    id: i64,
    target: &'static str,
}

#[derive(Deserialize)]
struct Answered {
    lines: Verses,
}

/// Linea's translations, at the address of its server.
pub struct Remote {
    url: String,
    client: reqwest::Client,
    cache: TranslationCache,
}

impl Remote {
    /// Asks nothing and touches nothing: `dir` is made by the first translation that comes.
    pub fn new(base_url: &str, dir: PathBuf) -> Self {
        let client = reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT).timeout(TIMEOUT).build().unwrap_or_default();
        Self { url: format!("{}/v1/translate", base_url.trim_end_matches('/')), client, cache: TranslationCache::new(dir) }
    }

    async fn ask(&self, request: &TranslationRequest) -> Answer {
        let asked = Asked { source: &request.source, id: request.id, target: request.target.code() };
        let sent = self.client.post(&self.url).header("User-Agent", "Linea/0.1.0").json(&asked).send().await;
        let answer = match sent {
            Ok(answer) => answer,
            // Of the kind of failure alone: a log never says which lyrics.
            Err(error) => {
                tracing::warn!(connect = error.is_connect(), timeout = error.is_timeout(), "the translation's server did not answer");
                return Answer::Later(Duration::ZERO);
            }
        };
        let status = answer.status();
        if status.as_u16() == 429 || status.is_server_error() {
            let after = answer.headers().get("retry-after").and_then(|value| value.to_str().ok()?.trim().parse().ok());
            tracing::info!(status = status.as_u16(), after, "no translation now");
            return Answer::Later(after.map_or(ASK_AGAIN_AFTER, Duration::from_secs));
        }
        if !status.is_success() {
            tracing::warn!(status = status.as_u16(), "the translation's server refused the request");
            return Answer::Refused;
        }
        let read = read_capped(answer, MAX_ANSWER_BYTES).await.ok().and_then(|body| serde_json::from_slice::<Answered>(&body).ok());
        read.map_or(Answer::Later(ASK_AGAIN_AFTER), |answered| Answer::Lines(answered.lines))
    }
}

enum Answer {
    /// Empty: there is no translation of these lyrics.
    Lines(Verses),
    Later(Duration),
    /// The server does not know this request: it is of another version than this app.
    Refused,
}

#[async_trait::async_trait]
impl TranslationProvider for Remote {
    fn speaks(&self, language: &str, target: Target) -> bool {
        is_translated(language, target)
    }

    async fn kept(&self, request: &TranslationRequest) -> Option<HashMap<String, String>> {
        Some(of_lines(&self.cache.get(request).await?.lines, request))
    }

    /// The one kept here, while it is recent; or else the server's. One kept for longer still does while the server has none to give.
    async fn translate(&self, request: &TranslationRequest) -> Translated {
        let old = match self.cache.get(request).await {
            Some(Kept { lines, recent: true }) => return Translated::Lines(of_lines(&lines, request)),
            old => old,
        };
        match (self.ask(request).await, old) {
            (Answer::Lines(lines), old) if lines.is_empty() => {
                // It was taken back there, and so it is here.
                if old.is_some() {
                    self.cache.remove(request).await;
                }
                Translated::Never
            }
            (Answer::Lines(lines), _) => {
                self.cache.put(request, &lines).await;
                Translated::Lines(of_lines(&lines, request))
            }
            (Answer::Later(_) | Answer::Refused, Some(old)) => Translated::Lines(of_lines(&old.lines, request)),
            (Answer::Later(after), None) => Translated::Later { after },
            (Answer::Refused, None) => Translated::Never,
        }
    }
}
