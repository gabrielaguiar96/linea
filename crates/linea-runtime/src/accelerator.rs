//! Whose turn it is on the machine's GPU (or CPU): the sync corrects lyrics already on the screen, so a chunk of its
//! audio never waits for the translation, and no batch starts while one runs. What the translator is in the middle of, a
//! batch or the start of its server, which reads GB:
//! - while a person waits for the first times of a song ([`Accelerator::first_times`]), is stopped as a chunk runs;
//! - after that goes on beside the chunk, with what it leaves of the processor (`linea_proc::Priority::Low`): stopped there
//!   too, the translation would wait for the whole song to be heard.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use linea_proc::Pause;
use tokio::sync::watch;

#[derive(Default)]
struct Turns {
    /// Chunks of the sync that run.
    chunks: usize,
    /// A batch of the translation runs.
    batch: bool,
    /// Songs whose first times are waited for.
    waiting: usize,
}

/// The translator's servers.
#[derive(Default)]
struct Servers {
    all: Vec<Pause>,
    paused: bool,
}

/// The turns of one process ([`Accelerator::global`]).
#[derive(Clone, Default)]
pub struct Accelerator {
    turns: Arc<watch::Sender<Turns>>,
    servers: Arc<Mutex<Servers>>,
}

/// A chunk's turn, until it is dropped.
pub struct AsrTurn(Accelerator);

/// A batch's turn, until it is dropped. It owns what it holds, so it can go to the thread that does the work.
pub struct BatchTurn(Accelerator);

/// Until it is dropped, the first times of a song are waited for.
pub struct FirstTimes(Accelerator);

impl Accelerator {
    /// The one the speech server and the translator share.
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<Accelerator> = OnceLock::new();
        GLOBAL.get_or_init(Self::default)
    }

    /// The sync's turn, at once: before any batch that has not started.
    pub fn asr(&self) -> AsrTurn {
        self.change(|turns| turns.chunks += 1);
        AsrTurn(self.clone())
    }

    /// Until the answer is dropped, each chunk has the machine to itself.
    pub fn first_times(&self) -> FirstTimes {
        self.change(|turns| turns.waiting += 1);
        FirstTimes(self.clone())
    }

    /// Whether the first times of some song are waited for.
    pub fn waits_for_times(&self) -> bool {
        self.turns.borrow().waiting > 0
    }

    /// The translation's turn: when no chunk runs, and no other batch runs.
    pub async fn batch(&self) -> BatchTurn {
        let mut changes = self.turns.subscribe();
        loop {
            changes.mark_unchanged();
            let taken = self.turns.send_if_modified(|turns| {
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

    /// A server of the translator's, from its start to its end.
    pub(crate) fn serves_batches(&self, server: Pause) {
        let mut servers = self.servers.lock().unwrap_or_else(PoisonError::into_inner);
        servers.all.retain(|server| !server.is_over());
        if servers.paused {
            set(&server, true);
        }
        servers.all.push(server);
    }

    fn change(&self, change: impl FnOnce(&mut Turns)) {
        self.turns.send_modify(change);
        // The turns are read under the lock, so that of two changes at once the last one here sees both.
        let mut servers = self.servers.lock().unwrap_or_else(PoisonError::into_inner);
        let paused = {
            let turns = self.turns.borrow();
            turns.chunks > 0 && turns.waiting > 0
        };
        if servers.paused != paused {
            servers.paused = paused;
            servers.all.iter().for_each(|server| set(server, paused));
        }
    }
}

fn set(server: &Pause, paused: bool) {
    if let Err(error) = server.set(paused) {
        tracing::warn!(paused, %error, "the translator's server cannot be stopped for a while, or go on");
    }
}

impl Drop for AsrTurn {
    fn drop(&mut self) {
        self.0.change(|turns| turns.chunks -= 1);
    }
}

impl Drop for FirstTimes {
    fn drop(&mut self) {
        self.0.change(|turns| turns.waiting -= 1);
    }
}

impl Drop for BatchTurn {
    fn drop(&mut self) {
        self.0.turns.send_modify(|turns| turns.batch = false);
    }
}
