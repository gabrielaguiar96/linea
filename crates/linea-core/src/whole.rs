//! How Linea writes a file it reads again.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Write through a temporary file next to `path`, so a crash mid-write never leaves half a file. Its name is this
/// write's alone: with one name for all, another Linea over the same folder would put this one's half file in place.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}-{}.partial", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, path)).inspect_err(|_| drop(std::fs::remove_file(&partial)))
}

#[cfg(test)]
mod tests {
    use super::write_atomic;

    /// Two apps open at once (the packaged one and a build beside it) share the config dir: the last one to write wins,
    /// and what is there is always whole.
    #[test]
    fn two_writers_at_once_never_leave_half_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let whole = [vec![b'a'; 400_000], vec![b'b'; 1_000]];
        write_atomic(&path, &whole[0]).unwrap();
        std::thread::scope(|threads| {
            let writers: Vec<_> = whole.iter().map(|bytes| threads.spawn(|| (0..60).for_each(|_| drop(write_atomic(&path, bytes))))).collect();
            while !writers.iter().all(|writer| writer.is_finished()) {
                // (Windows may refuse a read, or a write, that meets another's rename: nothing is lost but that one.)
                let Ok(read) = std::fs::read(&path) else { continue };
                assert!(whole.contains(&read), "{} bytes, of neither", read.len());
            }
        });
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "nothing left beside it");
    }
}
