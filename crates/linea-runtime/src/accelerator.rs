//! Whose turn it is on the machine's GPU (or CPU): the sync corrects lyrics already on the screen, so a chunk of its
//! audio never waits for the translation, and no batch starts while one runs. A batch already under way goes on beside it,
//! with what it leaves of the processor (`linea_proc::Priority::Low`).

use std::sync::{Arc, OnceLock};

use tokio::sync::watch;

#[derive(Default)]
struct Turns {
    /// Chunks of the sync that run.
    chunks: usize,
    /// A batch of the translation runs.
    batch: bool,
}

/// The turns of one process ([`Accelerator::global`]).
#[derive(Clone, Default)]
pub struct Accelerator(Arc<watch::Sender<Turns>>);

/// A chunk's turn, until it is dropped.
pub struct AsrTurn(Accelerator);

/// A batch's turn, until it is dropped. It owns what it holds, so it can go to the thread that does the work.
pub struct BatchTurn(Accelerator);

impl Accelerator {
    /// The one the speech server and the translator share.
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<Accelerator> = OnceLock::new();
        GLOBAL.get_or_init(Self::default)
    }

    /// The sync's turn, at once: before any batch that has not started.
    pub fn asr(&self) -> AsrTurn {
        self.0.send_modify(|turns| turns.chunks += 1);
        AsrTurn(self.clone())
    }

    /// The translation's turn: when no chunk runs, and no other batch runs.
    pub async fn batch(&self) -> BatchTurn {
        let mut changes = self.0.subscribe();
        loop {
            changes.mark_unchanged();
            let taken = self.0.send_if_modified(|turns| {
                let free = turns.chunks == 0 && !turns.batch;
                turns.batch |= free;
                free
            });
            if taken {
                return BatchTurn(self.clone());
            }
            let _ = changes.changed().await;
        }
    }
}

impl Drop for AsrTurn {
    fn drop(&mut self) {
        self.0 .0.send_modify(|turns| turns.chunks -= 1);
    }
}

impl Drop for BatchTurn {
    fn drop(&mut self) {
        self.0 .0.send_modify(|turns| turns.batch = false);
    }
}
