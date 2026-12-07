//! A long-running adapter process that never outlives its owner, and the loop that reads it.
//! Unix-only (the Mac reader uses it; Linux runs its tests with a fake adapter).
use std::io::{self, BufRead, BufReader};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) use linea_proc::Guarded;
use linea_proc::spawn_guarded;

use super::restart_delay;

/// A stream that lived this long was healthy: the next restart starts from the shortest wait.
const HEALTHY_RUN: Duration = Duration::from_secs(30);
const STOP_CHECK: Duration = Duration::from_millis(100);

/// Start `program args` behind the guard (`linea-proc`); its stdout comes back for reading.
pub(crate) fn spawn_adapter(program: &str, args: &[String]) -> io::Result<(Guarded, ChildStdout)> {
    let mut command = Command::new(program);
    command.args(args);
    let mut guard = spawn_guarded(&mut command, Stdio::piped(), Stdio::null())?;
    let Some(stdout) = guard.take_stdout() else {
        return Err(io::Error::other("adapter has no stdout"));
    };
    Ok((guard, stdout))
}

/// Stops the reading loop and the adapter it runs.
#[derive(Default)]
pub(crate) struct StreamControl {
    stopped: AtomicBool,
    child: Mutex<Option<Guarded>>,
}

impl StreamControl {
    pub(crate) fn stop(&self) {
        // Set before taking the slot: the loop checks the flag under the same lock it stores with.
        self.stopped.store(true, Ordering::SeqCst);
        let child = self.child.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(child);
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Sleep up to `duration`, waking early on stop. `false` when stopped.
    pub(crate) fn sleep(&self, duration: Duration) -> bool {
        let end = Instant::now() + duration;
        while !self.is_stopped() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(STOP_CHECK));
        }
        false
    }
}

/// Read the adapter line by line until stopped; when it exits, report it and restart with backoff.
pub(crate) fn run_stream(
    control: std::sync::Arc<StreamControl>,
    mut spawn: impl FnMut() -> io::Result<(Guarded, ChildStdout)>,
    mut on_line: impl FnMut(&str),
    mut on_exit: impl FnMut(),
) {
    let mut attempt = 0;
    while !control.is_stopped() {
        let started = Instant::now();
        match spawn() {
            Ok((guard, stdout)) => {
                {
                    let mut slot = control.child.lock().unwrap_or_else(|e| e.into_inner());
                    if control.is_stopped() {
                        drop(slot);
                        drop(guard); // stopped while it started: no orphan
                        return;
                    }
                    *slot = Some(guard);
                }
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    on_line(&line);
                }
                let finished = control.child.lock().unwrap_or_else(|e| e.into_inner()).take();
                drop(finished);
            }
            Err(error) => tracing::warn!(%error, "cannot start the media adapter"),
        }
        if control.is_stopped() {
            return;
        }
        on_exit();
        if started.elapsed() >= HEALTHY_RUN {
            attempt = 0;
        }
        if !control.sleep(restart_delay(attempt)) {
            return;
        }
        attempt = attempt.saturating_add(1);
    }
}
