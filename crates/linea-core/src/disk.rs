//! The files Linea can make again (covers, lyrics, words heard): each is written whole or not at all, and a folder of them
//! stays under a size, the ones unread for longest going first. Blocking: callers run it on the blocking pool.
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

const MB: u64 = 1024 * 1024;
pub(crate) const MAX_COVERS_BYTES: u64 = 200 * MB;
pub(crate) const MAX_LYRICS_BYTES: u64 = 50 * MB;
pub const MAX_WORDS_BYTES: u64 = 50 * MB;

/// Writes `bytes` to a file of its own beside `path`, then gives it that name: whoever reads `path` finds all of the old
/// one or all of the new one, and two that write at once never mix (the last name given wins).
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_whole_named(path, bytes, ".", ".part")
}

/// [`write_whole`], with the name the file has until it is whole: `prefix`, something of its own, `suffix`.
pub fn write_whole_named(path: &Path, bytes: &[u8], prefix: &str, suffix: &str) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no parent directory"))?;
    fs::create_dir_all(dir)?;
    let mut part = tempfile::Builder::new().prefix(prefix).suffix(suffix).tempfile_in(dir)?;
    part.write_all(bytes)?;
    part.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Reads a kept file, which counts as used now.
pub fn read_kept(path: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    // Its age is only for `keep_under`: a file that cannot be marked is still read.
    let _ = File::options().write(true).open(path).and_then(|file| file.set_modified(SystemTime::now()));
    Ok(bytes)
}

/// Deletes the files of `dir` (not of the folders in it) used longest ago, until the rest is at most `max_bytes`.
pub fn keep_under(dir: &Path, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.metadata().ok().filter(|file| file.is_file())?;
            Some((file.modified().ok()?, file.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    if total <= max_bytes {
        return;
    }
    files.sort();
    for (_, size, path) in files {
        if total <= max_bytes {
            return;
        }
        match fs::remove_file(&path) {
            Ok(()) => total -= size,
            Err(error) => tracing::warn!(%error, "cannot delete an old kept file"),
        }
    }
}

/// Blocking work off the async threads; `None` only when the runtime is going away.
pub(crate) async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::time::Duration;

    pub(crate) fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// A file of `size` bytes last used `age` ago (its bytes take no room on the disk).
    pub(crate) fn old_file(path: &Path, size: u64, age: Duration) {
        let file = File::create(path).unwrap();
        file.set_len(size).unwrap();
        file.set_modified(SystemTime::now() - age).unwrap();
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("made/for it/a.bin");
        write_whole(&path, b"old and longer").unwrap();
        // Who had it open keeps the old one: it is another file that takes the name, never a cut one.
        let mut open = File::open(&path).unwrap();
        write_whole(&path, b"new").unwrap();
        assert_eq!(io::read_to_string(&mut open).unwrap(), "old and longer");
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(path.parent().unwrap()), ["a.bin"]);
    }

    /// A program that has the file open and lets nobody replace it, as an antivirus, a backup or an editor may on Windows:
    /// the new one comes once it is let go of, and until then the old one is whole.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_for_a_moment_is_replaced_all_the_same() {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARED_TO_READ_AND_WRITE: u32 = 3; // and not to delete, which is what a new file in its place asks for
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write_whole(&path, b"old").unwrap();
        let held = File::options().read(true).share_mode(SHARED_TO_READ_AND_WRITE).open(&path).unwrap();
        std::thread::scope(|threads| {
            threads.spawn(move || {
                std::thread::sleep(Duration::from_millis(40));
                assert_eq!(io::read_to_string(held).unwrap(), "old");
            });
            write_whole(&path, b"new").unwrap();
        });
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(dir.path()), ["settings.json"]);
    }

    /// Two apps open at once (the packaged one and a build beside it) share the config dir: the last one to write wins,
    /// and what is there is always whole.
    #[test]
    fn two_writers_at_once_never_leave_half_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let whole = [vec![b'a'; 400_000], vec![b'b'; 1_000]];
        write_whole(&path, &whole[0]).unwrap();
        std::thread::scope(|threads| {
            let writers: Vec<_> = whole.iter().map(|bytes| threads.spawn(|| (0..60).for_each(|_| drop(write_whole(&path, bytes))))).collect();
            while !writers.iter().all(|writer| writer.is_finished()) {
                // (Windows may refuse a read, or a write, that meets another's rename: nothing is lost but that one.)
                let Ok(read) = fs::read(&path) else { continue };
                assert!(whole.contains(&read), "{} bytes, of neither", read.len());
            }
        });
        assert_eq!(names(dir.path()), ["queue.json"]);
    }

    #[test]
    fn the_files_unread_for_longest_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let hours = |n: u64| Duration::from_secs(n * 3600);
        for (name, age) in [("a", 5), ("b", 4), ("c", 3), ("d", 2)] {
            old_file(&dir.path().join(name), 10, hours(age));
        }
        fs::create_dir(dir.path().join("folder")).unwrap();
        // The oldest, read now.
        read_kept(&dir.path().join("a")).unwrap();
        keep_under(dir.path(), 40);
        assert_eq!(names(dir.path()), ["a", "b", "c", "d", "folder"], "under the limit: nothing goes");
        keep_under(dir.path(), 25);
        assert_eq!(names(dir.path()), ["a", "d", "folder"]);
        keep_under(&dir.path().join("not there"), 0);
    }
}
