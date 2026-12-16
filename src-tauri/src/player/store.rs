//! What the player keeps on disk, in the config dir (the same rule as `settings.json`): the local
//! queue (`queue.json`). An older build also kept the person's own YouTube Data API key there
//! (`youtube-api-key`); the key option is gone, and the startup deletes that file.
use std::io;
use std::path::{Path, PathBuf};

use linea_core::player::Queue;

use crate::settings::{config_dir, write_atomic};

/// `queue.json` in the config dir.
pub fn queue_path() -> PathBuf {
    config_dir().join("queue.json")
}

/// Where an older build saved the Data API key.
pub fn legacy_key_path() -> PathBuf {
    config_dir().join("youtube-api-key")
}

/// The saved queue. No file, or one that cannot be read, is an empty queue. A file that is there
/// but does not parse is replaced by the empty queue at once. A file from an older build with Data
/// API items is read with those items' metadata dropped ([`Queue::from_json`]) and written back at
/// once, so that metadata leaves the disk. A current index past the end is no current item.
pub fn load_queue(path: &Path) -> Queue {
    let Ok(bytes) = std::fs::read(path) else { return Queue::default() };
    let Ok((mut queue, legacy)) = Queue::from_json(&bytes) else {
        let empty = Queue::default();
        if let Err(error) = save_queue(path, &empty) {
            tracing::warn!(%error, "corrupt queue not replaced");
        }
        return empty;
    };
    if queue.current.is_some_and(|current| current >= queue.items.len()) {
        queue.current = None;
        queue.position_ms = 0;
    }
    if legacy {
        if let Err(error) = save_queue(path, &queue) {
            tracing::warn!(%error, "an older queue's Data API items not written back");
        }
    }
    queue
}

/// Writes the queue through a temporary file, as `settings.json` is.
pub fn save_queue(path: &Path, queue: &Queue) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(queue).map_err(io::Error::other)?)
}

/// Deletes the Data API key an older build saved at `path`, without ever reading it: nothing of
/// it can reach a log. No file is nothing to do; a file that cannot be deleted is logged by the
/// error's kind alone.
pub fn drop_legacy_key(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => tracing::info!("an older build's YouTube Data API key was deleted"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(kind = ?error.kind(), "an older build's YouTube Data API key could not be deleted"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::player::{ItemSource, QueueItem};

    fn item(video_id: &str, from: ItemSource) -> QueueItem {
        QueueItem {
            video_id: video_id.into(),
            title: Some(format!("title of {video_id}")),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: Some(214_000),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")),
            unplayable: None,
            from,
            artists: Vec::new(),
        }
    }

    #[test]
    fn queue_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("queue.json");
        assert_eq!(load_queue(&path), Queue::default(), "no file yet: an empty queue");
        let queue = Queue { items: vec![item("OA2YUsJyQI0", ItemSource::Innertube), item("dQw4w9WgXcQ", ItemSource::Player)], current: Some(1), position_ms: 61_250 };
        save_queue(&path, &queue).unwrap();
        assert_eq!(load_queue(&path), queue, "the same items, the same current one, the same position");

        std::fs::write(&path, "{\"items\": [ not json").unwrap();
        assert_eq!(load_queue(&path), Queue::default(), "a corrupt file is an empty queue");
        std::fs::write(&path, r#"{"items":[],"current":3,"positionMs":9000}"#).unwrap();
        assert_eq!(load_queue(&path), Queue::default(), "a current item past the end is none");
    }

    #[test]
    fn a_corrupt_queue_is_replaced_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        // Cut mid-write by something other than Linea.
        std::fs::write(&path, r#"{"items":[{"videoId":"dQw4w9WgXcQ","title":"a title","from":"innertube""#).unwrap();
        assert_eq!(load_queue(&path), Queue::default());
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(!on_disk.contains("a title") && !on_disk.contains("dQw4w9WgXcQ"), "{on_disk}");
        assert_eq!(serde_json::from_str::<Queue>(&on_disk).unwrap(), Queue::default(), "the empty queue, written whole");
        // Not JSON text at all (not even UTF-8) is corrupt too.
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load_queue(&path), Queue::default());
        assert_eq!(serde_json::from_str::<Queue>(&std::fs::read_to_string(&path).unwrap()).unwrap(), Queue::default());
        // No file stays no file.
        let missing = dir.path().join("none.json");
        assert_eq!(load_queue(&missing), Queue::default());
        assert!(!missing.exists());
    }

    /// An older build's queue, with Data API items (and `fetchedAtMs`), loads without error: those
    /// items keep their id and lose their metadata, on disk too; the others keep everything.
    #[test]
    fn an_older_queue_loads_and_its_data_api_metadata_leaves_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        std::fs::write(
            &path,
            r#"{"items":[
                {"videoId":"dQw4w9WgXcQ","title":"a Data API title","channel":"a channel","durationMs":213000,"thumbnailUrl":"https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg","unplayable":null,"from":"data-api","fetchedAtMs":1700000000000},
                {"videoId":"OA2YUsJyQI0","title":"title of OA2YUsJyQI0","channel":"Olivia Rodrigo","durationMs":214000,"thumbnailUrl":"https://i.ytimg.com/vi/OA2YUsJyQI0/mqdefault.jpg","unplayable":null,"from":"innertube","fetchedAtMs":1700000000000}
            ],"current":0,"positionMs":42000}"#,
        )
        .unwrap();
        let queue = load_queue(&path);
        assert_eq!((queue.items.len(), queue.current, queue.position_ms), (2, Some(0), 42_000), "nothing lost but the metadata");
        let old = &queue.items[0];
        assert_eq!((old.video_id.as_str(), old.title.as_ref(), old.from), ("dQw4w9WgXcQ", None, ItemSource::Player));
        assert_eq!(queue.items[1], item("OA2YUsJyQI0", ItemSource::Innertube));
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(!on_disk.contains("a Data API title") && !on_disk.contains("data-api") && !on_disk.contains("fetchedAtMs"), "{on_disk}");
        assert_eq!(load_queue(&path), queue, "what was written back reads the same");
    }

    #[test]
    fn the_legacy_key_file_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("youtube-api-key");
        drop_legacy_key(&path); // no file: nothing to do
        std::fs::write(&path, "AIzaSyPrivateKeyOfThePerson0123456789").unwrap();
        drop_legacy_key(&path);
        assert!(!path.exists());
    }
}
