use serde::{Deserialize, Serialize};

use super::{ItemSource, QueueItem, QueueOp};

/// How long a `DataApi` item may keep its metadata (YouTube API Developer Policies).
const DATA_API_KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1_000;

/// The local queue (`queue.json`): its items, the current one, and where it was left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    #[serde(default)]
    pub items: Vec<QueueItem>,
    #[serde(default)]
    pub current: Option<usize>,
    #[serde(default)]
    pub position_ms: u64,
}

impl Queue {
    /// Appends `items`, or (`next`) inserts them right after the current item; the index of the
    /// first one. `current` stays on the same item.
    pub fn add(&mut self, items: impl IntoIterator<Item = QueueItem>, next: bool) -> usize {
        let at = if next { self.current.map_or(0, |current| current + 1) } else { self.items.len() };
        self.items.splice(at..at, items);
        at
    }

    /// Applies `op`. Remove and Move keep `current` on the same item; removing the current item
    /// makes the one after it current (none when it was the last). An index out of range changes
    /// nothing. A new current item starts at 0.
    pub fn apply(&mut self, op: &QueueOp) {
        match op {
            QueueOp::Add { items, next } => {
                self.add(items.iter().cloned(), *next);
            }
            QueueOp::Remove { index } => {
                let index = *index;
                if index >= self.items.len() {
                    return;
                }
                self.items.remove(index);
                self.current = match self.current {
                    Some(current) if index < current => Some(current - 1),
                    Some(current) if index == current => {
                        self.position_ms = 0;
                        (current < self.items.len()).then_some(current)
                    }
                    other => other,
                };
            }
            QueueOp::Move { from, to } => {
                let (from, len) = (*from, self.items.len());
                if from >= len {
                    return;
                }
                let to = (*to).min(len - 1);
                let moved = self.items.remove(from);
                self.items.insert(to, moved);
                self.current = self.current.map(|current| match current {
                    c if c == from => to,
                    c if from < c && c <= to => c - 1,
                    c if to <= c && c < from => c + 1,
                    c => c,
                });
            }
            QueueOp::Play { index } => {
                if *index < self.items.len() {
                    self.current = Some(*index);
                    self.position_ms = 0;
                }
            }
            QueueOp::Clear => *self = Queue::default(),
        }
    }

    /// The first item after the current one that is not marked unplayable; never wraps around.
    /// Without a current item, the first playable one.
    pub fn next_playable(&self) -> Option<usize> {
        let start = self.current.map_or(0, |current| current + 1);
        (start..self.items.len()).find(|&index| self.items[index].unplayable.is_none())
    }

    /// The last playable item before the current one; `None` on the first.
    pub fn previous(&self) -> Option<usize> {
        let current = self.current?;
        (0..current).rev().find(|&index| self.items[index].unplayable.is_none())
    }

    /// The 30-day guard: clears the title, channel, duration and thumbnail of every `DataApi` item
    /// fetched more than 30 days before `now_ms` (the id stays), and marks it `Player`, since what
    /// comes back to it comes from the player. `true` only when it cleared a field.
    pub fn expire(&mut self, now_ms: u64) -> bool {
        let mut cleared = false;
        for item in &mut self.items {
            if item.from != ItemSource::DataApi || now_ms.saturating_sub(item.fetched_at_ms) <= DATA_API_KEEP_MS {
                continue;
            }
            cleared |= item.title.take().is_some();
            cleared |= item.channel.take().is_some();
            cleared |= item.duration_ms.take().is_some();
            cleared |= item.thumbnail_url.take().is_some();
            item.from = ItemSource::Player;
        }
        cleared
    }
}
