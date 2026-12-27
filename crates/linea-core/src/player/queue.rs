use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{QueueItem, QueueOp};

/// The source name of the items an older build found with the Data API (removed).
const LEGACY_DATA_API: &str = "data-api";
/// What a Data API item loses when it is read: YouTube's terms let that metadata stay 30 days
/// only, and nothing keeps the date any more. The player fills them again.
const LEGACY_FIELDS: [&str; 4] = ["title", "channel", "durationMs", "thumbnailUrl"];

/// How many items before the current one a `queue.json` brings back: with autoplay the queue never ends, so
/// the older ones go when the file is read ([`Queue::from_json`]), never while the app runs.
pub const HISTORY_MAX: usize = 200;

/// The local queue (`queue.json`): its items, the current one, and where it was left. Its last items may be
/// automatic (similar songs a radio brought); the ones before them are the person's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    #[serde(default)]
    pub items: Vec<QueueItem>,
    #[serde(default)]
    pub current: Option<usize>,
    #[serde(default)]
    pub position_ms: u64,
    /// How many of the last items are automatic. All of them wait after the current one: a song that plays,
    /// or has played, is never one.
    #[serde(default)]
    pub automatic: usize,
    /// The queue goes on with similar songs. A file that does not say has it on, as a first run.
    #[serde(default = "autoplay_default")]
    pub autoplay: bool,
    /// How loud Linea's player last played, 1 to 100: a mute is never kept, so that no Linea opens silent.
    #[serde(default = "full_volume", deserialize_with = "audible_volume")]
    pub volume: u8,
}

const fn full_volume() -> u8 {
    100
}

fn audible_volume<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u8, D::Error> {
    Ok(Value::deserialize(from)?.as_u64().filter(|volume| (1..=100).contains(volume)).map_or(full_volume(), |volume| volume as u8))
}

const fn autoplay_default() -> bool {
    true
}

impl Default for Queue {
    fn default() -> Self {
        Queue { items: Vec::new(), current: None, position_ms: 0, automatic: 0, autoplay: autoplay_default(), volume: full_volume() }
    }
}

impl Queue {
    /// Where the automatic items start: the end of the queue when there is none.
    fn automatic_from(&self) -> usize {
        self.items.len() - self.automatic
    }

    /// Keeps `automatic` to the items after the current one.
    fn bound_automatic(&mut self) {
        let waiting = self.items.len() - self.current.map_or(0, |current| current + 1);
        self.automatic = self.automatic.min(waiting);
    }

    /// Adds `items` as the person's: after their last one, before the automatic ones that wait, or (`next`)
    /// right after the current item; the index of the first one. `current` stays on the same item.
    pub fn add(&mut self, items: impl IntoIterator<Item = QueueItem>, next: bool) -> usize {
        let at = if next { self.current.map_or(0, |current| current + 1) } else { self.automatic_from() };
        self.items.splice(at..at, items);
        at
    }

    /// Adds `items` at the end, as automatic.
    pub fn add_automatic(&mut self, items: Vec<QueueItem>) {
        self.automatic += items.len();
        self.items.extend(items);
    }

    /// Takes the automatic items that wait out of the queue.
    pub fn drop_automatic(&mut self) {
        self.items.truncate(self.automatic_from());
        self.automatic = 0;
    }

    /// Takes out the automatic items that wait and are a song an item before them is already, in either of its recordings.
    pub fn drop_repeated_automatic(&mut self) {
        let waiting = self.items.split_off(self.automatic_from());
        self.automatic = 0;
        for item in waiting {
            if !self.items.iter().any(|before| item.ids().any(|id| before.is(id))) {
                self.items.push(item);
                self.automatic += 1;
            }
        }
    }

    /// Applies `op`. Remove and Move keep `current` on the same item; removing the current item
    /// makes the one after it current (none when it was the last). An index out of range changes
    /// nothing. A new current item starts at 0. An item moved to before the first automatic one is the
    /// person's, and one moved to after it is automatic. Clear keeps the autoplay choice and the volume.
    pub fn apply(&mut self, op: &QueueOp) {
        let automatic_from = self.automatic_from();
        match op {
            QueueOp::Remove { index } => {
                let index = *index;
                if index >= self.items.len() {
                    return;
                }
                self.items.remove(index);
                self.automatic -= usize::from(index >= automatic_from);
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
                self.automatic = self.automatic + usize::from(to >= automatic_from) - usize::from(from >= automatic_from);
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
            QueueOp::Clear => *self = Queue { autoplay: self.autoplay, volume: self.volume, ..Queue::default() },
        }
        self.bound_automatic();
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
    /// whether they play): the old `fetchedAtMs` is ignored like any unknown field. What is read is a queue
    /// this build could have written: a current index past the end is no current item, at most
    /// [`HISTORY_MAX`] items come before the current one, and only items after it are automatic.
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
        let mut queue: Queue = serde_json::from_value(value)?;
        if queue.current.is_some_and(|current| current >= queue.items.len()) {
            queue.current = None;
            queue.position_ms = 0;
        }
        if let Some(old) = queue.current.and_then(|current| current.checked_sub(HISTORY_MAX)) {
            queue.items.drain(..old);
            queue.current = Some(HISTORY_MAX);
        }
        queue.bound_automatic();
        Ok((queue, legacy))
    }
}
