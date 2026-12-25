//! The hub's `CaptionTimes`: the captions somebody wrote for the video, in the lyrics' own language, and what they say of
//! when each line is sung (`linea_sync::captions`).
use std::sync::Arc;

use linea_core::playback::CaptionTimes;
use linea_core::types::LyricLine;
use linea_sync::align::LyricLine as SyncLine;
use linea_sync::fetch::Subtitles;
use linea_sync::session::language_of;
use tokio::sync::Mutex;

pub struct VideoCaptions {
    from: Arc<dyn Subtitles>,
    /// The last video's: its lyrics may be others a moment later, and YouTube is not asked again.
    last: Mutex<Option<Read>>,
}

struct Read {
    video_id: String,
    lang: &'static str,
    files: Arc<Vec<String>>,
}

impl VideoCaptions {
    pub fn new(from: Arc<dyn Subtitles>) -> Self {
        Self { from, last: Mutex::default() }
    }

    async fn files(&self, video_id: &str, lang: &'static str) -> Option<Arc<Vec<String>>> {
        let mut last = self.last.lock().await;
        if let Some(read) = last.as_ref().filter(|read| read.video_id == video_id && read.lang == lang) {
            return Some(read.files.clone());
        }
        let files = self.from.subtitles(video_id, lang).await.inspect_err(|error| tracing::warn!(video_id, lang, %error, "no captions")).ok()?;
        let files = Arc::new(files);
        *last = Some(Read { video_id: video_id.into(), lang, files: files.clone() });
        Some(files)
    }
}

#[async_trait::async_trait]
impl CaptionTimes for VideoCaptions {
    async fn times(&self, video_id: &str, lines: Vec<LyricLine>) -> Option<Vec<Option<u64>>> {
        let lines: Vec<SyncLine> = lines.into_iter().map(|line| SyncLine { id: line.id, text: line.text, timestamp_ms: line.timestamp_ms }).collect();
        let files = self.files(video_id, language_of(&lines)?).await?;
        // It compares every word of the two.
        tokio::task::spawn_blocking(move || linea_sync::captions::times(&lines, &files)).await.ok()?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_sync::fetch::FetchError;

    const ENGLISH: [&str; 3] = ["the morning came over the water", "and nobody said a word to me", "until the evening took it away"];
    const KOREAN: [&str; 3] = ["아침이 물 위로 왔다", "아무도 말하지 않았다", "저녁이 가져갔다"];

    /// English captions for every video, or none, and what was asked.
    #[derive(Default)]
    struct Fake {
        fails: bool,
        asked: std::sync::Mutex<Vec<(String, String)>>,
    }

    #[async_trait::async_trait]
    impl Subtitles for Fake {
        async fn subtitles(&self, video_id: &str, lang: &str) -> Result<Vec<String>, FetchError> {
            self.asked.lock().unwrap().push((video_id.into(), lang.into()));
            if self.fails {
                return Err(FetchError::Robot);
            }
            let events: Vec<_> = ENGLISH.iter().enumerate().map(|(i, text)| serde_json::json!({ "tStartMs": 9_000 + i * 4_000, "dDurationMs": 3_000, "segs": [{ "utf8": text }] })).collect();
            Ok(if lang == "en" { vec![serde_json::json!({ "events": events }).to_string()] } else { vec![] })
        }
    }

    fn lines(texts: [&str; 3]) -> Vec<LyricLine> {
        texts.iter().enumerate().map(|(i, text)| LyricLine { id: format!("l{i}"), text: text.to_string(), timestamp_ms: None, is_instrumental: false, words: vec![] }).collect()
    }

    #[tokio::test]
    async fn captions_are_asked_for_in_the_lyrics_language_and_once() {
        let fake = Arc::new(Fake::default());
        let captions = VideoCaptions::new(fake.clone());
        for _ in 0..2 {
            assert_eq!(captions.times("lineaextcc1", lines(ENGLISH)).await, Some(vec![Some(9_000), Some(13_000), Some(17_000)]));
        }
        // A translation is of other words: it is not even asked for.
        assert_eq!(captions.times("lineaextcc1", lines(KOREAN)).await, None);
        assert_eq!(*fake.asked.lock().unwrap(), [("lineaextcc1".into(), "en".into()), ("lineaextcc1".into(), "ko".into())]);
    }

    #[tokio::test]
    async fn a_failure_is_not_taken_for_no_captions() {
        let fake = Arc::new(Fake { fails: true, ..Fake::default() });
        let captions = VideoCaptions::new(fake.clone());
        for _ in 0..2 {
            assert_eq!(captions.times("lineaextcc1", lines(ENGLISH)).await, None);
        }
        assert_eq!(fake.asked.lock().unwrap().len(), 2, "whoever asks again, asks YouTube");
    }
}
