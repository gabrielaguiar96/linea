//! What Linea writes on the disk: each file whole or not at all. What the person chose is kept by [`kept::KeptFile`]; the
//! files Linea can make again (covers, lyrics, words heard) are in folders that stay under a size, the ones unread for
//! longest going first. Blocking: callers run it on the blocking pool.
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

pub mod kept;

const MB: u64 = 1024 * 1024;
pub(crate) const MAX_COVERS_BYTES: u64 = 200 * MB;
pub(crate) const MAX_LYRICS_BYTES: u64 = 50 * MB;
pub const MAX_WORDS_BYTES: u64 = 50 * MB;

/// How long a file that another program holds is waited for, and how often it is looked at.
const LET_GO_WITHIN: Duration = Duration::from_millis(300);
const LOOKED_AT_EVERY: Duration = Duration::from_millis(10);

/// Does it, again while another program holds the file, [`LET_GO_WITHIN`] at most. Only Windows has such a thing: a file
/// opened there without leave to be read, or replaced, is so to nobody until it is closed (an antivirus, a backup, an editor).
fn once_let_go<T>(mut does: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let until = Instant::now() + LET_GO_WITHIN;
    loop {
        match does() {
            Err(error) if is_held(&error) && Instant::now() < until => sleep(LOOKED_AT_EVERY),
            done => return done,
        }
    }
}

/// `ERROR_ACCESS_DENIED`, which is what replacing a held file gets, `ERROR_SHARING_VIOLATION` or `ERROR_LOCK_VIOLATION`.
fn is_held(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Reads all of `path`, waiting for who holds it ([`once_let_go`]).
pub fn read_whole(path: &Path) -> io::Result<Vec<u8>> {
    once_let_go(|| fs::read(path))
}

/// Writes `bytes` to a file of its own beside `path`, then gives it that name: whoever reads `path` finds all of the old
/// one or all of the new one, and two that write at once never mix (the last name given wins). One that cannot take the
/// name, with `path` held for longer than [`LET_GO_WITHIN`], is an error, and the old one stays.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_whole_named(path, bytes, ".", ".part")
}

/// [`write_whole`], for what cannot be made again: the bytes are on the disk before the file has its name, so that not even
/// a computer that loses its power leaves a cut one.
fn write_lasting(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, (".", ".part"), File::sync_data)
}

/// [`write_whole`], with the name the file has until it is whole: `prefix`, something of its own, `suffix`.
pub fn write_whole_named(path: &Path, bytes: &[u8], prefix: &str, suffix: &str) -> io::Result<()> {
    write(path, bytes, (prefix, suffix), |_| Ok(()))
}

fn write(path: &Path, bytes: &[u8], (prefix, suffix): (&str, &str), written: impl FnOnce(&File) -> io::Result<()>) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no parent directory"))?;
    fs::create_dir_all(dir)?;
    let mut named = tempfile::Builder::new();
    named.prefix(prefix).suffix(suffix);
    // (Windows has a mark for temporary files, which `tempfile` gives its own and this one, which stays, must not have.)
    let mut part = if cfg!(windows) { named.make_in(dir, |path| File::create_new(path))? } else { named.tempfile_in(dir)? };
    part.write_all(bytes)?;
    written(part.as_file())?;
    let mut part = part.into_temp_path();
    // Never `tempfile`'s own `persist`: on Windows it asks in a way that any program reading `path` refuses, while this one
    // takes the name from under who reads, and is refused only by who shares the file with nobody that would.
    once_let_go(|| fs::rename(&part, path))?;
    part.disable_cleanup(true);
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

    /// `path`, open as another program may have it on Windows (an antivirus, a backup, an editor): shared with who reads and
    /// writes it, and not with who would put another in its place.
    #[cfg(windows)]
    pub(crate) fn held(path: &Path) -> File {
        shared_as(path, 3)
    }

    #[cfg(windows)]
    fn shared_as(path: &Path, share: u32) -> File {
        std::os::windows::fs::OpenOptionsExt::share_mode(File::options().read(true), share).open(path).unwrap()
    }

    /// The new one comes once it is let go of, and until then the old one is whole.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_for_a_moment_is_replaced_all_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write_whole(&path, b"old").unwrap();
        let other = held(&path);
        std::thread::scope(|threads| {
            threads.spawn(move || {
                sleep(Duration::from_millis(40));
                assert_eq!(io::read_to_string(other).unwrap(), "old");
            });
            write_whole(&path, b"new").unwrap();
        });
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(dir.path()), ["settings.json"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_never_lets_go_of_stays_whole_and_is_not_waited_for_without_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        write_whole(&path, b"old").unwrap();
        let other = held(&path);
        let from = Instant::now();
        assert!(is_held(&write_whole(&path, b"new").unwrap_err()));
        assert!((LET_GO_WITHIN..LET_GO_WITHIN * 10).contains(&from.elapsed()), "{:?}", from.elapsed());
        assert_eq!((fs::read(&path).unwrap().as_slice(), names(dir.path())), (b"old".as_slice(), vec!["settings.json".to_string()]));
        drop(other);
        write_whole(&path, b"new").unwrap();
        // Shared with nobody, it cannot even be read.
        let other = shared_as(&path, 0);
        assert!(is_held(&read_whole(&path).unwrap_err()));
        std::thread::scope(|threads| {
            threads.spawn(move || {
                sleep(Duration::from_millis(40));
                drop(other);
            });
            assert_eq!(read_whole(&path).unwrap(), b"new");
        });
    }

    /// An error that is no other program's comes at once.
    #[test]
    fn what_is_not_there_is_not_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = 0;
        let read = once_let_go(|| {
            asked += 1;
            fs::read(dir.path().join("none.json"))
        });
        assert_eq!((read.unwrap_err().kind(), asked), (io::ErrorKind::NotFound, 1));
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
            let writers: Vec<_> = whole.iter().map(|bytes| threads.spawn(|| (0..60).for_each(|_| write_whole(&path, bytes).unwrap()))).collect();
            while !writers.iter().all(|writer| writer.is_finished()) {
                let read = read_whole(&path).unwrap();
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
