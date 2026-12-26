//! Child processes that never outlive Linea, even when Linea crashes (the resident speech server,
//! yt-dlp, the Mac media adapter).
//! - Unix: a `sh` watchdog runs the child and kills it when Linea's end of the watchdog's stdin closes.
//! - Windows: a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, whose only handle Linea holds.

use std::io;
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

/// A running child tied to this process. Dropping it kills the child and waits for it: at most
/// ~2 s on Unix (SIGTERM, then SIGKILL), at once on Windows. Async code drops it off its threads.
pub struct Guarded {
    child: Child,
    pause: Pause,
}

/// Stops a [`Guarded`] child for a while, and lets it go on. The child ends with its guard all the same, stopped or not; after
/// that, this does nothing.
#[derive(Clone)]
pub struct Pause {
    /// What keeps the child alive: the watchdog's stdin (Unix) or the job handle (Windows). `None` once the guard is gone:
    /// only the guard's own drop lets go of it.
    tie: Arc<Mutex<Option<platform::Tie>>>,
}

impl Pause {
    /// Unix: `SIGSTOP` and `SIGCONT`. Windows: a job that is given next to nothing of the processor, and all of it again.
    pub fn set(&self, paused: bool) -> io::Result<()> {
        self.tie.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map_or(Ok(()), |tie| platform::pause(tie, paused))
    }

    /// Its child has ended with its guard.
    pub fn is_over(&self) -> bool {
        self.tie.lock().unwrap_or_else(PoisonError::into_inner).is_none()
    }
}

impl Guarded {
    /// The child's stdout, when it was spawned with `Stdio::piped()`.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// The child's stderr, when it was spawned with `Stdio::piped()`.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// What stops the child for a while.
    pub fn pause(&self) -> Pause {
        self.pause.clone()
    }

    /// `Some` once the child has exited (on Unix, once its watchdog has).
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for Guarded {
    fn drop(&mut self) {
        drop(self.pause.tie.lock().unwrap_or_else(PoisonError::into_inner).take());
        let _ = self.child.wait();
    }
}

/// Start `cmd` (its program, arguments, environment and directory) so that it dies with this
/// process. stdin belongs to the guard; `stdout` and `stderr` go where the caller says.
///
/// A program given as a path (with a directory part) that is missing or not executable is an
/// error here, as with `Command::spawn`. On Unix a bare name is looked up in `PATH` by the watchdog
/// shell, so a bare name that is not found starts fine and shows up as an exit (status 127).
///
/// Windows: the first spawn makes this whole process stop showing loader error dialogs (see
/// `windows.rs`); the children inherit that.
pub fn spawn_guarded(cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<Guarded> {
    spawn_guarded_at(Priority::Normal, cmd, stdout, stderr)
}

/// What the child gets of the processor while others want it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Normal,
    /// What the others leave: `nice` 19 on Unix, below normal on Windows. Alone on the machine, all of it.
    Low,
}

/// [`spawn_guarded`], for a child of that priority.
pub fn spawn_guarded_at(priority: Priority, cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<Guarded> {
    let (child, tie) = platform::spawn(priority, cmd, stdout, stderr)?;
    Ok(Guarded { child, pause: Pause { tie: Arc::new(Mutex::new(Some(tie))) } })
}

/// Windows: the system directory (`C:\Windows\System32`), to check that DLLs a child needs are
/// installed before starting it. `None` elsewhere.
pub fn system_dir() -> Option<PathBuf> {
    platform::system_dir()
}

/// Wait before restart `attempt` (0-based) of a dead child: 1, 2, 4, 8 s, then every 30 s.
pub fn restart_delay(attempt: u32) -> Duration {
    Duration::from_secs(if attempt < 4 { 1 << attempt } else { 30 })
}
