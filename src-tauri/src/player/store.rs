//! What the player keeps on disk, in the config dir (the same rule as `settings.json`): the local
//! queue (`queue.json`) and the person's own YouTube Data API key (`youtube-api-key`).
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use linea_core::player::Queue;

use crate::settings::{config_dir, write_atomic};

/// `queue.json` in the config dir.
pub fn queue_path() -> PathBuf {
    config_dir().join("queue.json")
}

/// `youtube-api-key` in the config dir.
pub fn key_path() -> PathBuf {
    config_dir().join("youtube-api-key")
}

/// The saved queue, with the 30-day guard applied at `now_ms`: when it cleared something, the file
/// is written again at once, so what the guard cleared does not stay on disk. No file, or one that
/// cannot be read, is an empty queue. A file that is there but does not parse is replaced by the
/// empty queue at once, so nothing it held (a Data API title, say) outlives the 30 days on disk. A
/// current index past the end is no current item.
pub fn load_queue(path: &Path, now_ms: u64) -> Queue {
    let Ok(bytes) = std::fs::read(path) else { return Queue::default() };
    let Ok(mut queue) = serde_json::from_slice::<Queue>(&bytes) else {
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
    if queue.expire(now_ms) {
        if let Err(error) = save_queue(path, &queue) {
            tracing::warn!(%error, "expired queue items not written back");
        }
    }
    queue
}

/// Writes the queue through a temporary file, as `settings.json` is.
pub fn save_queue(path: &Path, queue: &Queue) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(queue).map_err(io::Error::other)?)
}

/// The saved key, trimmed; `None` without a file or with an empty one.
pub fn load_key(path: &Path) -> Option<String> {
    let key = std::fs::read_to_string(path).ok()?;
    let key = key.trim();
    (!key.is_empty()).then(|| key.to_string())
}

/// Saves the key, readable only by its owner on Unix (`0600`, from the moment the file exists).
/// `None`, or a key that is empty after `trim`, removes the file.
pub fn save_key(path: &Path, key: Option<&str>) -> io::Result<()> {
    let Some(key) = key.map(str::trim).filter(|key| !key.is_empty()) else {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    // A partial left by a crash may have another mode: `create_new` only ever makes a fresh one.
    let _ = std::fs::remove_file(&partial);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&partial)?;
    file.write_all(key.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::player::{ItemSource, QueueItem};

    const DAY_MS: u64 = 24 * 60 * 60 * 1_000;

    fn item(video_id: &str, from: ItemSource, fetched_at_ms: u64) -> QueueItem {
        QueueItem {
            video_id: video_id.into(),
            title: Some(format!("title of {video_id}")),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: Some(214_000),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg")),
            unplayable: None,
            from,
            fetched_at_ms,
        }
    }

    #[test]
    fn queue_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("queue.json");
        assert_eq!(load_queue(&path, 0), Queue::default(), "no file yet: an empty queue");
        let queue = Queue { items: vec![item("OA2YUsJyQI0", ItemSource::Innertube, 0), item("dQw4w9WgXcQ", ItemSource::DataApi, 5)], current: Some(1), position_ms: 61_250 };
        save_queue(&path, &queue).unwrap();
        assert_eq!(load_queue(&path, 10), queue, "the same items, the same current one, the same position");

        std::fs::write(&path, "{\"items\": [ not json").unwrap();
        assert_eq!(load_queue(&path, 10), Queue::default(), "a corrupt file is an empty queue");
        std::fs::write(&path, r#"{"items":[],"current":3,"positionMs":9000}"#).unwrap();
        assert_eq!(load_queue(&path, 10), Queue::default(), "a current item past the end is none");
    }

    #[test]
    fn a_corrupt_queue_is_replaced_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        // Cut mid-write by something other than Linea: a Data API title still readable in it.
        std::fs::write(&path, r#"{"items":[{"videoId":"dQw4w9WgXcQ","title":"a Data API title","from":"data-api","fetchedAtMs":1"#).unwrap();
        assert_eq!(load_queue(&path, 10), Queue::default());
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(!on_disk.contains("a Data API title") && !on_disk.contains("dQw4w9WgXcQ"), "{on_disk}");
        assert_eq!(serde_json::from_str::<Queue>(&on_disk).unwrap(), Queue::default(), "the empty queue, written whole");
        // Not JSON text at all (not even UTF-8) is corrupt too.
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(load_queue(&path, 10), Queue::default());
        assert_eq!(serde_json::from_str::<Queue>(&std::fs::read_to_string(&path).unwrap()).unwrap(), Queue::default());
        // No file stays no file.
        let missing = dir.path().join("none.json");
        assert_eq!(load_queue(&missing, 10), Queue::default());
        assert!(!missing.exists());
    }

    #[test]
    fn loading_rewrites_expired_items() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let now = 100 * DAY_MS;
        let old = item("dQw4w9WgXcQ", ItemSource::DataApi, now - 31 * DAY_MS);
        let fresh = item("OA2YUsJyQI0", ItemSource::DataApi, now - DAY_MS);
        save_queue(&path, &Queue { items: vec![old, fresh], current: Some(0), position_ms: 0 }).unwrap();

        let queue = load_queue(&path, now);
        assert_eq!(queue.items[0].title, None, "31 days: cleared in memory");
        assert_eq!(queue.items[1].title.as_deref(), Some("title of OA2YUsJyQI0"), "1 day: kept");
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(!on_disk.contains("title of dQw4w9WgXcQ"), "the cleared title left the disk: {on_disk}");
        assert!(on_disk.contains("dQw4w9WgXcQ") && on_disk.contains("title of OA2YUsJyQI0"), "the id stays, and so does the fresh item");
        assert_eq!(load_queue(&path, now), queue, "what was written back reads the same");
    }

    #[cfg(unix)]
    #[test]
    fn the_key_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join("youtube-api-key");
        save_key(&path, Some("  AIzaFirstKey \n")).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(load_key(&path).as_deref(), Some("AIzaFirstKey"), "kept trimmed");
        // A partial left behind by a crash, readable by all, never becomes the key file.
        let mut partial = path.as_os_str().to_owned();
        partial.push(".partial");
        std::fs::write(&partial, "stale").unwrap();
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o644)).unwrap();
        save_key(&path, Some("AIzaSecondKey")).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(load_key(&path).as_deref(), Some("AIzaSecondKey"));
    }

    #[test]
    fn clearing_the_key_removes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("youtube-api-key");
        assert_eq!(load_key(&path), None, "no file: no key");
        save_key(&path, Some("AIzaKey")).unwrap();
        save_key(&path, None).unwrap();
        assert!(!path.exists());
        assert_eq!(load_key(&path), None);
        save_key(&path, None).unwrap(); // clearing twice is fine
        save_key(&path, Some("AIzaKey")).unwrap();
        save_key(&path, Some("   ")).unwrap();
        assert!(!path.exists(), "an empty key clears it too");
        std::fs::write(&path, " \n").unwrap();
        assert_eq!(load_key(&path), None, "an empty file is no key");
    }
}
