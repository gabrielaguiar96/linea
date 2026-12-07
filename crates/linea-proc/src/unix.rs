// Origem: linea ff4859c:crates/linea-media/src/mediaremote/stream.rs
//! Unix: the child runs behind a `sh` watchdog tied to its stdin.
use std::io;
use std::process::{Child, ChildStdin, Command, Stdio};

/// Runs `"$0" "$@"` and ends with it, either way round:
/// - the owner's end of stdin closes (it dropped the guard, or died: crash, `exit`) → kill it;
/// - it exits on its own → stop waiting on stdin, so its pipes close and readers see the end.
///
/// A background job reads /dev/null unless told otherwise, hence stdin travels on fd 3.
const WATCHDOG: &str = r#"exec 3<&0
"$0" "$@" </dev/null 3<&- & c=$!
{ read _ <&3; kill $c 2>/dev/null; } >/dev/null &
w=$!
exec 3<&-
wait $c
kill $w 2>/dev/null"#;

pub(crate) type Tie = ChildStdin;

/// The watchdog runs `cmd`'s program with its arguments, environment and directory.
pub(crate) fn spawn(cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<(Child, Tie)> {
    let mut watchdog = Command::new("/bin/sh");
    watchdog.arg("-c").arg(WATCHDOG).arg(cmd.get_program()).args(cmd.get_args());
    for (key, value) in cmd.get_envs() {
        match value {
            Some(value) => watchdog.env(key, value),
            None => watchdog.env_remove(key),
        };
    }
    if let Some(dir) = cmd.get_current_dir() {
        watchdog.current_dir(dir);
    }
    let mut child = watchdog.stdin(Stdio::piped()).stdout(stdout).stderr(stderr).spawn()?;
    let stdin = child.stdin.take().ok_or_else(|| io::Error::other("watchdog has no stdin"))?;
    Ok((child, stdin))
}
