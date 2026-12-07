//! A long-running adapter process that never outlives its owner, and the loop that reads it.
//! Unix-only (the Mac reader uses it; Linux runs its tests with a fake adapter).
use std::io::{self, BufRead, BufReader};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::restart_delay;

/// Runs `"$0" "$@"` and ends with it, either way round:
/// - the owner's end of stdin closes (it dropped the guard, or died: crash, `exit`) → kill it;
/// - it exits on its own → stop waiting on stdin, so stdout closes and the reader sees the end.
///
/// A background job reads /dev/null unless told otherwise, hence stdin travels on fd 3.
const WATCHDOG: &str = r#"exec 3<&0
"$0" "$@" </dev/null 3<&- & c=$!
{ read _ <&3; kill $c 2>/dev/null; } >/dev/null &
w=$!
exec 3<&-
wait $c
kill $w 2>/dev/null"#;
/// A stream that lived this long was healthy: the next restart starts from the shortest wait.
const HEALTHY_RUN: Duration = Duration::from_secs(30);
const STOP_CHECK: Duration = Duration::from_millis(100);

/// The watchdog process; dropping it stops the adapter and waits for it.
pub(crate) struct Guarded {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Drop for Guarded {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

/// Start `program args` behind the watchdog; its stdout comes back for reading.
pub(crate) fn spawn_guarded(program: &str, args: &[String]) -> io::Result<(Guarded, ChildStdout)> {
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg(WATCHDOG)
        .arg(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdin = child.stdin.take();
    let Some(stdout) = child.stdout.take() else {
        return Err(io::Error::other("adapter has no stdout"));
    };
    Ok((Guarded { child, stdin }, stdout))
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
