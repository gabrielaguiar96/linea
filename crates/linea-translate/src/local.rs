//! The translator of this machine: each engine started by the first lyrics that need it, and in memory only while some do.

use std::path::{Path, PathBuf};
use std::time::Duration;

use linea_runtime::WhileUsed;

use crate::llama::{check_windows_runtime, LlamaServer};
use crate::opus::Opus;
use crate::provision::{ensure_model, Pins};
use crate::route::batch_size;
use crate::{Done, Engine, Progress, Target, TranslateError, Translator};

/// How long after its last lines an engine is let go. Qwen's server holds some 3 GB and takes 2 to 10 s to come back; a song is
/// translated in its first minute at most, and the next one that needs it comes at the end of this one. So this is longer than
/// what is left of almost any song: one after the other they start it once, and who stops, or goes on to lyrics that need no
/// translation, has the memory back in five minutes.
const IDLE: Duration = Duration::from_secs(300);

pub struct Local {
    cache: PathBuf,
    pins: Pins,
    en: WhileUsed<Opus, TranslateError>,
    itc: WhileUsed<Opus, TranslateError>,
    qwen: WhileUsed<LlamaServer, TranslateError>,
}

impl Local {
    /// Starts nothing and downloads nothing. `cache` is where the models and the server go (`<cache>/models`, `<cache>/bin`).
    pub fn new(cache: &Path, pins: Pins) -> Self {
        Self::idle_for(IDLE, cache, pins)
    }

    pub(crate) fn idle_for(idle: Duration, cache: &Path, pins: Pins) -> Self {
        let opus = |engine: Engine| {
            let (cache, pins) = (cache.to_path_buf(), pins.clone());
            WhileUsed::new(idle, move || {
                let (cache, pins) = (cache.clone(), pins.clone());
                Box::pin(async move {
                    let folder = ensure_model(&cache, &pins, engine, |_| {}).await?;
                    Opus::load(&folder, engine.target_token().unwrap_or_default()).await
                })
            })
        };
        let (at, from) = (cache.to_path_buf(), pins.clone());
        let qwen = WhileUsed::new(idle, move || {
            let (cache, pins) = (at.clone(), from.clone());
            Box::pin(async move {
                let model = ensure_model(&cache, &pins, Engine::Qwen, |_| {}).await?;
                LlamaServer::start_for_machine(&cache, &pins, model).await
            })
        });
        Self { cache: cache.to_path_buf(), en: opus(Engine::OpusEnPt), itc: opus(Engine::OpusItcPt), qwen, pins }
    }

    /// The last lines of the server's log, when it runs.
    pub async fn server_log(&self) -> Option<String> {
        Some(self.qwen.current()?.log_tail().await)
    }
}

#[async_trait::async_trait]
impl Translator for Local {
    async fn prepare(&self, engine: Engine, progress: Progress) -> Result<usize, TranslateError> {
        if engine == Engine::Qwen {
            // Before a download of GB that would be of no use.
            check_windows_runtime()?;
        }
        ensure_model(&self.cache, &self.pins, engine, progress).await?;
        let on_gpu = match engine {
            Engine::OpusEnPt => self.en.get().await.map(|_| false)?,
            Engine::OpusItcPt => self.itc.get().await.map(|_| false)?,
            Engine::Qwen => self.qwen.get().await?.on_gpu,
        };
        Ok(batch_size(engine, on_gpu))
    }

    async fn translate(&self, engine: Engine, source: &str, target: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        match engine {
            Engine::OpusEnPt => self.en.get().await?.translate(lines).await,
            Engine::OpusItcPt => self.itc.get().await?.translate(lines).await,
            Engine::Qwen => self.qwen.get().await?.translate(source, target, lines, before).await,
        }
    }

    fn release(&self) {
        self.en.release();
        self.itc.release();
        self.qwen.release();
    }
}
