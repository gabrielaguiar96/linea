//! Whose turn it is on the machine's GPU (or CPU): the sync corrects lyrics already on the screen, so a chunk of its
//! audio goes before the next batch of the translation. It waits at most for the batch that is already running.

use std::sync::{Arc, OnceLock};

use tokio::sync::watch;

#[derive(Default)]
struct Turns {
    /// Chunks of the sync that run or wait to.
    chunks: usize,
    /// A batch of the translation runs.
    batch: bool,
}

/// The turns of one process ([`Accelerator::global`]).
#[derive(Clone, Default)]
pub struct Accelerator(Arc<watch::Sender<Turns>>);

/// A chunk's turn, asked for or running: given back when dropped, while it still waits too.
pub struct AsrTurn(Accelerator);

/// A batch's turn, until it is dropped. It owns what it holds, so it can go to the thread that does the work.
pub struct BatchTurn(Accelerator);

impl Accelerator {
    /// The one the speech server and the translator share.
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<Accelerator> = OnceLock::new();
        GLOBAL.get_or_init(Self::default)
    }

    /// The sync's turn: after the batch that runs, if one does, and before any other.
    pub async fn asr(&self) -> AsrTurn {
        self.0.send_modify(|turns| turns.chunks += 1);
        let turn = AsrTurn(self.clone());
        // Never closed: this turn holds the sender.
        let _ = self.0.subscribe().wait_for(|turns| !turns.batch).await;
        turn
    }

    /// The translation's turn: when no chunk runs or waits, and no other batch runs.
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
