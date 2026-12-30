//! What the person chose or left (the settings, the queue), kept for the next run in a file of its own.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde::Serialize;

use super::{read_whole, write_lasting};

/// What the disk did not take is given to it again after each of these. Then it waits for the next change, or for the
/// app's end ([`KeptFile::settle`]).
const AGAIN: &[Duration] = &[Duration::from_secs(1), Duration::from_secs(5), Duration::from_secs(30)];

enum Work<T> {
    Keep(T),
    Settle(Sender<()>),
}

/// A file written by a thread of its own: who keeps something, the app's main thread most of all, never waits for the
/// disk. Of what comes while the disk is busy, only the last is written, and nothing is forgotten before it is:
/// one that failed is given again, by itself ([`AGAIN`]), with the next change and as the app ends.
/// The app has what it kept in memory, and reads the file once, as it opens.
pub struct KeptFile<T>(Sender<Work<T>>);

impl<T: Serialize + Send + 'static> KeptFile<T> {
    /// The file at `path`, called `what` in the log, and what is in it; `None` when there is none yet. One that is there and
    /// cannot be read is not written over: what it has is worth more than what a run that never saw it would put there.
    pub fn open(path: PathBuf, what: &'static str) -> (Self, Option<Vec<u8>>) {
        match read_whole(&path) {
            Ok(bytes) => (Self::at(path, what), Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Self::at(path, what), None),
            Err(error) => {
                tracing::warn!(what, %error, "cannot be read: it stays as it is, and nothing of this run is kept");
                (Self::over(what, AGAIN, |_| Ok(())), None)
            }
        }
    }

    fn at(path: PathBuf, what: &'static str) -> Self {
        Self::over(what, AGAIN, move |value| write_as_json(&path, value))
    }

    fn over(what: &'static str, again: &'static [Duration], write: impl Fn(&T) -> io::Result<()> + Send + 'static) -> Self {
        let (work, waiting) = channel();
        std::thread::spawn(move || keeps(&waiting, what, again, write));
        Self(work)
    }

    /// Takes `value` to be written, and returns at once.
    pub fn keep(&self, value: T) {
        if self.0.send(Work::Keep(value)).is_err() {
            tracing::warn!("not kept: its writer is gone");
        }
    }

    /// Returns once all that was kept before is on the disk, or was refused by it once more.
    pub fn settle(&self) {
        let (done, settled) = channel();
        if self.0.send(Work::Settle(done)).is_ok() {
            let _ = settled.recv();
        }
    }
}

fn write_as_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    write_lasting(path, &serde_json::to_vec_pretty(value).map_err(io::Error::other)?)
}

fn keeps<T>(waiting: &Receiver<Work<T>>, what: &str, again: &[Duration], write: impl Fn(&T) -> io::Result<()>) {
    // What is still to be written, and how many times it was given again by itself.
    let (mut last, mut times) = (None, 0);
    loop {
        let first = match again.get(times).filter(|_| last.is_some()) {
            Some(wait) => match waiting.recv_timeout(*wait) {
                Ok(work) => Some(work),
                Err(RecvTimeoutError::Timeout) => {
                    times += 1;
                    None
                }
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match waiting.recv() {
                Ok(work) => Some(work),
                Err(_) => return,
            },
        };
        let mut settles = Vec::new();
        for work in first.into_iter().chain(waiting.try_iter()) {
            match work {
                Work::Keep(value) => (last, times) = (Some(value), 0),
                Work::Settle(done) => settles.push(done),
            }
        }
        if let Some(value) = &last {
            match write(value) {
                Ok(()) => last = None,
                Err(error) => tracing::warn!(what, %error, "not saved yet"),
            }
        }
        for done in settles {
            let _ = done.send(()); // who no longer waits is no matter
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A disk that takes its time: who saves goes on at once, only the last of what waited is written, and `settle` waits
    /// for it.
    #[test]
    fn who_saves_never_waits_for_the_disk_and_the_last_one_is_the_one_kept() {
        let (began, writing) = channel();
        let (free, held) = channel::<()>();
        let written = Arc::new(Mutex::new(Vec::new()));
        let kept = written.clone();
        let file = KeptFile::over("a test", AGAIN, move |value: &u32| {
            began.send(()).unwrap();
            held.recv().unwrap();
            kept.lock().unwrap().push(*value);
            Ok(())
        });
        file.keep(1);
        writing.recv().unwrap();
        // The disk holds the first one: these all return.
        [2, 3, 4].into_iter().for_each(|value| file.keep(value));
        assert!(written.lock().unwrap().is_empty());
        free.send(()).unwrap();
        free.send(()).unwrap();
        file.settle();
        assert_eq!(*written.lock().unwrap(), [1, 4]);
        file.settle(); // with nothing to write it is no wait
    }

    /// A disk that says no until it is told otherwise, and what it was given each time.
    struct Disk {
        refuses: bool,
        given: Vec<u32>,
    }

    fn refusing(again: &'static [Duration]) -> (KeptFile<u32>, Arc<Mutex<Disk>>) {
        let disk = Arc::new(Mutex::new(Disk { refuses: true, given: Vec::new() }));
        let given = disk.clone();
        let file = KeptFile::over("a test", again, move |value| {
            let mut disk = given.lock().unwrap();
            disk.given.push(*value);
            if disk.refuses { Err(io::Error::other("held")) } else { Ok(()) }
        });
        (file, disk)
    }

    #[test]
    fn what_the_disk_refused_goes_with_the_next_change_or_the_apps_end() {
        const NEVER_BY_ITSELF: &[Duration] = &[];
        let (file, disk) = refusing(NEVER_BY_ITSELF);
        file.keep(1);
        file.settle();
        let refused = disk.lock().unwrap().given.len();
        assert!((1..=2).contains(&refused), "{refused}");
        disk.lock().unwrap().refuses = false;
        file.settle();
        file.settle();
        assert_eq!(disk.lock().unwrap().given.len(), refused + 1, "written once, and no more");
        // One that was refused gives way to a newer one.
        disk.lock().unwrap().refuses = true;
        file.keep(2);
        file.settle();
        disk.lock().unwrap().refuses = false;
        file.keep(3);
        file.settle();
        assert_eq!(disk.lock().unwrap().given.last(), Some(&3));
    }

    #[test]
    fn what_the_disk_refused_is_given_again_by_itself_a_few_times_alone() {
        const SOON: &[Duration] = &[Duration::from_millis(5); 3];
        let (file, disk) = refusing(SOON);
        file.keep(1);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(disk.lock().unwrap().given, [1; 4], "once, and three times more");
        // A newer one has its own.
        file.keep(2);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(disk.lock().unwrap().given[4..], [2; 4]);
    }

    #[test]
    fn what_was_kept_is_there_the_next_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/one.json");
        let (file, none) = KeptFile::open(path.clone(), "a test");
        assert_eq!(none, None);
        file.keep(7);
        file.settle();
        assert_eq!(KeptFile::<u32>::open(path, "a test").1.as_deref(), Some(b"7".as_slice()));
    }

    /// (A folder with its name is a file that is there and that no system reads.)
    #[test]
    fn what_cannot_be_read_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.json");
        std::fs::create_dir(&path).unwrap();
        let (file, none) = KeptFile::open(path.clone(), "a test");
        assert_eq!(none, None);
        std::fs::remove_dir(&path).unwrap();
        file.keep(7);
        file.settle();
        assert!(!path.exists());
    }

    /// Held for longer than one write waits: the choice is on the disk soon after it is let go of, with nobody asking.
    #[cfg(windows)]
    #[test]
    fn a_choice_made_while_another_program_holds_the_file_is_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "1").unwrap();
        let (file, _) = KeptFile::open(path.clone(), "a test");
        let other = super::super::tests::held(&path);
        file.keep(2);
        file.settle();
        assert_eq!(std::fs::read(&path).unwrap(), b"1");
        drop(other);
        let from = std::time::Instant::now();
        while std::fs::read(&path).unwrap() != b"2" {
            assert!(from.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
