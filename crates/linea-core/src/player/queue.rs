use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{QueueItem, QueueOp};

/// The source name of the items an older build found with the Data API (removed).
const LEGACY_DATA_API: &str = "data-api";
/// What a Data API item loses when it is read: YouTube's terms let that metadata stay 30 days
/// only, and nothing keeps the date any more. The player fills them again.
const LEGACY_FIELDS: [&str; 4] = ["title", "channel", "durationMs", "thumbnailUrl"];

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

    /// A `queue.json` as written by this build or an older one, and whether it held items from the
    /// removed Data API search. Those are read as `Player` items that know only their id (and
    /// whether they play): the old `fetchedAtMs` is ignored like any unknown field.
    pub fn from_json(bytes: &[u8]) -> serde_json::Result<(Queue, bool)> {
        let mut value: Value = serde_json::from_slice(bytes)?;
        let mut legacy = false;
        for item in value.get_mut("items").and_then(Value::as_array_mut).into_iter().flatten() {
            if item.get("from").and_then(Value::as_str) != Some(LEGACY_DATA_API) {
                continue;
            }
            legacy = true;
            if let Some(item) = item.as_object_mut() {
                for field in LEGACY_FIELDS {
                    item.remove(field);
                }
                item.insert("from".into(), Value::from("player"));
            }
        }
        Ok((serde_json::from_value(value)?, legacy))
    }
}
