use super::*;
use std::io::{BufRead, BufReader};
use std::time::Instant;

/// Set in the helper process that `guarded_child_dies_with_its_parent` starts and kills.
const HELPER_ENV: &str = "LINEA_PROC_TEST_HELPER";

fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    condition()
}

/// A child that prints its own pid, then sleeps for a minute.
fn sleeper() -> Command {
    #[cfg(unix)]
    {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "echo $$; exec sleep 60"]);
        cmd
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::Out.WriteLine($PID); [Console]::Out.Flush(); Start-Sleep -Seconds 60",
        ]);
        cmd
    }
}

/// Start the sleeper behind the guard and read its pid.
fn guarded_sleeper() -> (Guarded, u32) {
    guarded_sleeper_at(Priority::Normal)
}

fn guarded_sleeper_at(priority: Priority) -> (Guarded, u32) {
    let mut guard = spawn_guarded_at(priority, &mut sleeper(), Stdio::piped(), Stdio::null()).unwrap();
    let mut line = String::new();
    BufReader::new(guard.take_stdout().unwrap()).read_line(&mut line).unwrap();
    (guard, line.trim().parse().unwrap())
}

/// How `ps` has it: `T` when it is stopped, `Z` when it has died and nobody reaped it, nothing when there is none.
#[cfg(unix)]
fn stat(pid: u32) -> String {
    let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    !stat(pid).is_empty() && !stat(pid).starts_with('Z')
}

/// No process with this pid at all, not even a zombie: it was reaped.
#[cfg(unix)]
fn gone(pid: u32) -> bool {
    std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().is_ok_and(|out| !out.status.success())
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    // SAFETY: plain Win32 calls on a handle this function opens and closes.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let running = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        running
    }
}

/// What the system says of a process's share of the processor.
#[cfg(unix)]
fn nice(pid: u32) -> i32 {
    let out = std::process::Command::new("ps").args(["-o", "nice=", "-p", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[cfg(windows)]
fn class(pid: u32) -> u32 {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetPriorityClass, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain Win32 calls on a handle this function opens and closes.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let class = GetPriorityClass(handle);
        CloseHandle(handle);
        class
    }
}

/// The same guard, with the processor that others leave.
#[test]
fn a_low_child_gives_way_and_dies_with_its_guard_too() {
    let (guard, pid) = guarded_sleeper_at(Priority::Low);
    let (normal, other) = guarded_sleeper();
    #[cfg(unix)]
    assert_eq!((nice(pid), nice(other)), (19, nice(std::process::id())));
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::BELOW_NORMAL_PRIORITY_CLASS;
        assert_eq!(class(pid), BELOW_NORMAL_PRIORITY_CLASS);
        assert_ne!(class(other), BELOW_NORMAL_PRIORITY_CLASS);
    }
    drop((guard, normal));
    assert!(wait_until(|| !alive(pid), Duration::from_secs(2)));
}

/// A child that says a line over and over, as fast as it can.
fn talker() -> Command {
    #[cfg(unix)]
    {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "while :; do echo x; done"]);
        cmd
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", "while ($true) { [Console]::Out.WriteLine('x') }"]);
        cmd
    }
}

#[test]
fn a_paused_child_does_nothing_until_it_goes_on() {
    let mut guard = spawn_guarded_at(Priority::Low, &mut talker(), Stdio::piped(), Stdio::null()).unwrap();
    let said = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (lines, counted) = (BufReader::new(guard.take_stdout().unwrap()).lines(), said.clone());
    std::thread::spawn(move || {
        lines.map_while(Result::ok).for_each(|_| {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        })
    });
    let said = || said.load(std::sync::atomic::Ordering::SeqCst);
    assert!(wait_until(|| said() > 1000, Duration::from_secs(30)), "it talks");
    let pause = guard.pause();
    pause.set(true).unwrap();
    std::thread::sleep(Duration::from_secs(1)); // what it had said already is read, and Windows counts by the interval
    let before = said();
    std::thread::sleep(Duration::from_secs(2));
    let meanwhile = said() - before;
    assert!(meanwhile < 100, "it said {meanwhile} lines while paused");
    pause.set(false).unwrap();
    let before = said();
    assert!(wait_until(|| said() > before + 1000, Duration::from_secs(30)), "it goes on");
    assert!(!pause.is_over());
    drop(guard);
    assert!(pause.is_over());
    pause.set(true).unwrap(); // there is nobody
}

#[test]
fn a_paused_child_dies_with_its_guard_all_the_same() {
    let (guard, pid) = guarded_sleeper();
    guard.pause().set(true).unwrap();
    #[cfg(unix)]
    assert!(wait_until(|| stat(pid).starts_with('T'), Duration::from_secs(5)));
    let dropped = Instant::now();
    drop(guard);
    assert!(wait_until(|| !alive(pid), Duration::from_secs(1)), "child {pid} still alive");
    assert!(dropped.elapsed() < Duration::from_millis(1500), "by its SIGTERM, and not by the SIGKILL 2 s later");
}

#[test]
fn restart_backs_off_1_2_4_8_then_30_s() {
    let secs: Vec<u64> = (0..7).map(|attempt| restart_delay(attempt).as_secs()).collect();
    assert_eq!(secs, vec![1, 2, 4, 8, 30, 30, 30]);
}

#[test]
fn dropping_the_guard_kills_the_child() {
    let (guard, pid) = guarded_sleeper();
    assert!(alive(pid));
    drop(guard);
    assert!(wait_until(|| !alive(pid), Duration::from_secs(2)), "child {pid} still alive");
}

#[test]
fn a_child_that_exits_is_seen_as_exited() {
    #[cfg(unix)]
    let mut cmd = {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "exit 0"]);
        cmd
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "exit 0"]);
        cmd
    };
    let mut guard = spawn_guarded(&mut cmd, Stdio::null(), Stdio::null()).unwrap();
    assert!(wait_until(|| matches!(guard.try_wait(), Ok(Some(_))), Duration::from_secs(5)));
}

#[cfg(unix)]
#[test]
fn the_childs_exit_status_comes_back() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "exit 3"]);
    let mut guard = spawn_guarded(&mut cmd, Stdio::null(), Stdio::null()).unwrap();
    let mut status = None;
    assert!(wait_until(
        || {
            status = guard.try_wait().unwrap();
            status.is_some()
        },
        Duration::from_secs(5)
    ));
    assert_eq!(status.and_then(|s| s.code()), Some(3));
}

#[test]
fn a_missing_program_is_a_spawn_error() {
    let missing = std::env::temp_dir().join("linea-proc-no-such-program").join("crispasr");
    let error = spawn_guarded(&mut Command::new(missing), Stdio::null(), Stdio::null()).err().expect("no child");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[cfg(unix)]
#[test]
fn a_program_that_is_not_executable_is_a_spawn_error() {
    let dir = std::env::temp_dir().join(format!("linea-proc-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("crispasr");
    std::fs::write(&program, "#!/bin/sh\n").unwrap(); // mode 644
    let error = spawn_guarded(&mut Command::new(&program), Stdio::null(), Stdio::null()).err().expect("no child");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_child_that_ignores_sigterm_is_killed_and_the_drop_returns() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "trap '' TERM; echo $$; exec sleep 60"]);
    let mut guard = spawn_guarded(&mut cmd, Stdio::piped(), Stdio::null()).unwrap();
    let mut line = String::new();
    BufReader::new(guard.take_stdout().unwrap()).read_line(&mut line).unwrap();
    let pid: u32 = line.trim().parse().unwrap();
    let dropped = Instant::now();
    drop(guard);
    assert!(dropped.elapsed() < Duration::from_secs(5), "drop took {:?}", dropped.elapsed());
    assert!(!alive(pid), "child {pid} survived SIGKILL");
}

#[test]
fn the_system_directory_is_known_on_windows_only() {
    let dir = system_dir();
    if cfg!(windows) {
        assert!(dir.is_some_and(|dir| dir.join("kernel32.dll").is_file()));
    } else {
        assert_eq!(dir, None);
    }
}

#[cfg(unix)]
#[test]
fn arguments_environment_directory_and_stderr_reach_the_child() {
    let dir = std::env::temp_dir();
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", r#"echo "$1 $LINEA_PROC_TEST_VALUE $(pwd -P)" >&2"#, "sh", "first arg"])
        .env("LINEA_PROC_TEST_VALUE", "value")
        .current_dir(&dir);
    let mut guard = spawn_guarded(&mut cmd, Stdio::null(), Stdio::piped()).unwrap();
    let mut line = String::new();
    BufReader::new(guard.take_stderr().unwrap()).read_line(&mut line).unwrap();
    let real_dir = dir.canonicalize().unwrap();
    assert_eq!(line.trim(), format!("first arg value {}", real_dir.display()));
}

/// Not a test on its own: the helper process of `guarded_child_dies_with_its_parent`. It starts a
/// guarded sleeper, reports the sleeper's pid, and waits to be killed.
#[test]
#[ignore = "helper process, started by guarded_child_dies_with_its_parent"]
fn guard_helper() {
    if std::env::var_os(HELPER_ENV).is_none() {
        return;
    }
    let (guard, pid) = guarded_sleeper();
    guard.pause().set(true).unwrap();
    println!("child-pid={pid}");
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn guarded_child_dies_with_its_parent() {
    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args(["tests::guard_helper", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env(HELPER_ENV, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // libtest may print the test name on the same line, so look for the marker anywhere.
    let pid: u32 = BufReader::new(helper.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            let digits: String = line.split("child-pid=").nth(1)?.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .expect("the helper reports its child's pid");
    assert!(alive(pid));
    // And one that is paused as its parent dies does too: `guard_helper` leaves it so.
    #[cfg(unix)]
    assert!(wait_until(|| stat(pid).starts_with('T'), Duration::from_secs(5)));
    // SIGKILL on Unix, TerminateProcess on Windows: the parent gets no chance to clean up.
    helper.kill().unwrap();
    helper.wait().unwrap();
    assert!(wait_until(|| !alive(pid), Duration::from_secs(2)), "child {pid} outlived its parent");
    // Its watchdog, orphaned with it, still reaps it.
    #[cfg(unix)]
    assert!(wait_until(|| gone(pid), Duration::from_secs(2)), "child {pid} left as a zombie");
}

/// Dropping the guard waits for the watchdog, and the watchdog waits for the child (`wait $c`):
/// neither is left as a zombie (a stopped or restarted speech server).
#[cfg(unix)]
#[test]
fn a_dropped_guard_leaves_no_zombie() {
    let (guard, pid) = guarded_sleeper();
    let watchdog = guard.child.id();
    drop(guard);
    assert!(gone(watchdog), "watchdog {watchdog} not reaped");
    assert!(wait_until(|| gone(pid), Duration::from_secs(2)), "child {pid} not reaped");
}

/// A child that exits on its own (a crashed speech server) is reaped by its watchdog, and the
/// watchdog by the guard as soon as its exit is seen.
#[cfg(unix)]
#[test]
fn a_child_that_exits_on_its_own_leaves_no_zombie() {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "echo $$; exit 0"]);
    let mut guard = spawn_guarded(&mut cmd, Stdio::piped(), Stdio::null()).unwrap();
    let mut line = String::new();
    BufReader::new(guard.take_stdout().unwrap()).read_line(&mut line).unwrap();
    let pid: u32 = line.trim().parse().unwrap();
    let watchdog = guard.child.id();
    assert!(wait_until(|| matches!(guard.try_wait(), Ok(Some(_))), Duration::from_secs(5)));
    assert!(gone(pid), "child {pid} not reaped");
    assert!(gone(watchdog), "watchdog {watchdog} not reaped");
}
