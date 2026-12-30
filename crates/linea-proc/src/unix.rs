// Origem: linea ff4859c:crates/linea-media/src/mediaremote/stream.rs
//! Unix: the child runs behind a `sh` watchdog tied to its stdin.
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Runs `"$0" "$@"` and ends with it, either way round:
/// - the owner's end of stdin closes (it dropped the guard, or died: crash, `exit`) → SIGTERM, and
///   SIGKILL 2 s later if it is still there (a process stuck in a driver must not hang the owner);
/// - it exits on its own → stop waiting on stdin, so its pipes close and readers see the end.
///
/// A background job reads /dev/null unless told otherwise, hence stdin travels on fd 3.
const WATCHDOG: &str = r#"exec 3<&0
"$0" "$@" </dev/null 3<&- & c=$!
{ read _ <&3; kill $c 2>/dev/null; sleep 2; kill -9 $c 2>/dev/null; } >/dev/null 2>&1 &
w=$!
exec 3<&-
wait $c
s=$?
kill $w 2>/dev/null
exit $s"#;

pub(crate) type Tie = ChildStdin;

/// A program given as a path must be an executable file. The watchdog shell would start anyway
/// and report the failure only as an exit, so the check happens here, as `Command::spawn` does it.
fn check_program(cmd: &Command) -> io::Result<()> {
    let program = Path::new(cmd.get_program());
    if program.components().count() < 2 {
        return Ok(()); // a bare name: the shell searches PATH
    }
    let path: PathBuf = match cmd.get_current_dir() {
        Some(dir) if program.is_relative() => dir.join(program),
        _ => program.to_path_buf(),
    };
    let metadata = std::fs::metadata(&path)?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} is not an executable file", path.display())));
    }
    Ok(())
}

/// The watchdog runs `cmd`'s program with its arguments, environment and directory.
pub(crate) fn spawn(cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<(Child, Tie)> {
    check_program(cmd)?;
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

/// Unix has no system DLL directory.
pub(crate) fn system_dir() -> Option<PathBuf> {
    None
}

/// What `statvfs` says is left to who is not root.
#[allow(clippy::unnecessary_cast)] // The two numbers have a type of their own on each system.
pub(crate) fn free_space(dir: &Path) -> io::Result<u64> {
    let dir = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: an all-zero `statvfs` is valid, and the call only fills it; `dir` ends in NUL and lives across the call.
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(dir.as_ptr(), &mut stats) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(stats.f_bavail as u64 * stats.f_frsize as u64)
}

/// Read from files there (`linea-sync`).
pub(crate) fn display_adapters() -> Vec<String> {
    Vec::new()
}
