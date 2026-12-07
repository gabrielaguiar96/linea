//! Child processes that never outlive Linea, even when Linea crashes (the resident speech server,
//! yt-dlp, the Mac media adapter).
//! - Unix: a `sh` watchdog runs the child and kills it when Linea's end of the watchdog's stdin closes.
//! - Windows: a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, whose only handle Linea holds.

use std::io;
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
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

/// A running child tied to this process. Dropping it kills the child and waits for it.
pub struct Guarded {
    child: Child,
    /// What keeps the child alive: the watchdog's stdin (Unix) or the job handle (Windows).
    tie: Option<platform::Tie>,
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

    /// `Some` once the child has exited (on Unix, once its watchdog has).
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for Guarded {
    fn drop(&mut self) {
        drop(self.tie.take());
        let _ = self.child.wait();
    }
}

/// Start `cmd` (its program, arguments, environment and directory) so that it dies with this
/// process. stdin belongs to the guard; `stdout` and `stderr` go where the caller says.
pub fn spawn_guarded(cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<Guarded> {
    let (child, tie) = platform::spawn(cmd, stdout, stderr)?;
    Ok(Guarded { child, tie: Some(tie) })
}

/// Wait before restart `attempt` (0-based) of a dead child: 1, 2, 4, 8 s, then every 30 s.
pub fn restart_delay(attempt: u32) -> Duration {
    Duration::from_secs(if attempt < 4 { 1 << attempt } else { 30 })
}
