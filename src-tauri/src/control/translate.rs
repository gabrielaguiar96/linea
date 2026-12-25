//! The translator of the tests (`LINEA_TRANSLATE_FAKE`): no model and no download, under the app's own session, so what it
//! says comes in the order the real ones' does.
use std::collections::HashMap;

use linea_translate::{Done, Engine, Progress, Target, TranslateError, Translator};
use tokio::sync::watch;

/// Lines at a time.
const BATCH: usize = 4;

pub struct FakeTranslator {
    /// What it says for the lines it knows. Any other comes back as `[pt] line`.
    known: HashMap<String, String>,
    held: watch::Sender<bool>,
}

impl FakeTranslator {
    /// `LINEA_TRANSLATE_FAKE`: `1`, or a JSON file, an object with what to say for each line. Unset or empty: none.
    pub fn of_env(value: Option<&str>) -> Option<Self> {
        let known = match value? {
            "" => return None,
            "1" => HashMap::new(),
            file => {
                let text = std::fs::read_to_string(file).unwrap_or_else(|error| panic!("LINEA_TRANSLATE_FAKE: {file}: {error}"));
                serde_json::from_str(&text).unwrap_or_else(|error| panic!("LINEA_TRANSLATE_FAKE: {file}: {error}"))
            }
        };
        Some(Self { known, held: watch::Sender::new(false) })
    }

    /// While held, a model stops at half its download.
    pub fn hold(&self, on: bool) {
        self.held.send_replace(on);
    }
}

#[async_trait::async_trait]
impl Translator for FakeTranslator {
    async fn prepare(&self, _: Engine, progress: Progress) -> Result<usize, TranslateError> {
        progress(50);
        let _ = self.held.subscribe().wait_for(|held| !held).await;
        progress(100);
        Ok(BATCH)
    }

    async fn translate(&self, _: Engine, _: &str, target: Target, lines: &[String], _: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        let say = |line: &String| self.known.get(line).cloned().unwrap_or_else(|| format!("[{}] {line}", target.code()));
        Ok(lines.iter().map(say).map(Some).collect())
    }

    fn release(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[tokio::test(start_paused = true)]
    async fn held_it_stops_at_half_the_download() {
        let fake = FakeTranslator::of_env(Some("1")).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let progress = |told: &Arc<Mutex<Vec<u8>>>| -> Progress {
            let told = told.clone();
            Box::new(move |percent| told.lock().unwrap().push(percent))
        };
        fake.hold(true);
        let prepared = fake.prepare(Engine::Qwen, progress(&told));
        tokio::pin!(prepared);
        assert!(tokio::time::timeout(Duration::from_secs(5), &mut prepared).await.is_err());
        assert_eq!(*told.lock().unwrap(), [50]);
        fake.hold(false);
        assert_eq!(prepared.await.unwrap(), BATCH);
        assert_eq!(*told.lock().unwrap(), [50, 100]);
    }

    #[tokio::test]
    async fn it_says_what_it_was_given_and_marks_the_rest() {
        assert!(FakeTranslator::of_env(None).is_none() && FakeTranslator::of_env(Some("")).is_none());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("said.json");
        std::fs::write(&file, r#"{"umi":"o mar"}"#).unwrap();
        let fake = FakeTranslator::of_env(file.to_str()).unwrap();
        let said = fake.translate(Engine::Qwen, "ja", Target::Pt, &["umi".into(), "kaze".into()], &[]).await.unwrap();
        assert_eq!(said, [Some("o mar".into()), Some("[pt] kaze".into())]);
    }
}
