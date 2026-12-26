//! Windows: the child runs inside a Job Object that kills it when its last handle closes. Linea
//! holds the only handle (not inheritable), so the job closes when Linea drops the guard or dies.
//!
//! The child is assigned to the job right after `CreateProcess` returns, not created suspended
//! (std cannot resume a suspended child). Between the two calls the child already runs: a child
//! that started a process of its own in that window would leave that one outside the job. The
//! programs Linea runs (CrispASR, yt-dlp) spend far longer than that in their own startup.
use std::ffi::{c_void, OsString};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use windows_sys::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

use crate::Priority;

pub(crate) struct Tie {
    /// Never read: the child ends as it closes, suspended or not.
    _job: OwnedHandle,
    process: OwnedHandle,
    paused: bool,
}

fn kill_on_close_job() -> io::Result<OwnedHandle> {
    // SAFETY: a new unnamed job with default (non-inheritable) security; the handle is owned at once.
    let job = unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(raw)
    };
    // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is valid (no limits set).
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `info` lives across the call and the length matches its type.
    let set = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(job)
}

#[link(name = "ntdll")]
extern "system" {
    // In no header, and what debuggers and Sysinternals' `pssuspend` have called since Windows XP. The documented way, each
    // thread by itself, misses the ones that start meanwhile; a job's share of the processor (0.01% at the least) let a child go on.
    fn NtSuspendProcess(process: *mut c_void) -> i32;
    fn NtResumeProcess(process: *mut c_void) -> i32;
}

/// Once for each change: Windows counts how many times a process was suspended.
pub(crate) fn pause(tie: &mut Tie, paused: bool) -> io::Result<()> {
    if tie.paused == paused {
        return Ok(());
    }
    let process = tie.process.as_raw_handle();
    // SAFETY: the handle is this struct's own, from `CreateProcess`, with every right over the child.
    let status = unsafe { if paused { NtSuspendProcess(process) } else { NtResumeProcess(process) } };
    if status < 0 {
        return Err(io::Error::other(format!("NTSTATUS {status:#010x}")));
    }
    tie.paused = paused;
    Ok(())
}

/// No loader dialog ("vulkan-1.dll was not found") may ever appear for a child: a missing DLL must
/// end the child with an error code. A child gets its error mode only by inheriting it from this
/// process (Linea never passes `CREATE_DEFAULT_ERROR_MODE`), so the mode is set on the whole Linea
/// process: from the first guarded spawn on, Linea itself shows no critical-error or missing-file
/// dialogs either. That costs nothing, since Linea has no use for them. It is done once per process
/// and only widens the existing mode.
fn silence_loader_errors() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: reads and widens this process's error mode; no pointers involved.
    ONCE.call_once(|| unsafe {
        SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    });
}

pub(crate) fn spawn(priority: Priority, cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<(Child, Tie)> {
    silence_loader_errors();
    let job = kill_on_close_job()?;
    let class = match priority {
        Priority::Normal => 0,
        Priority::Low => BELOW_NORMAL_PRIORITY_CLASS,
    };
    // No console window: Linea is a GUI app and its children are console programs.
    let mut child = cmd.stdin(Stdio::null()).stdout(stdout).stderr(stderr).creation_flags(CREATE_NO_WINDOW | class).spawn()?;
    // SAFETY: both handles are valid for the duration of the call.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let error = io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let process = child.as_handle().try_clone_to_owned()?;
    Ok((child, Tie { _job: job, process, paused: false }))
}

/// The system directory (`C:\Windows\System32`), where system DLLs live.
pub(crate) fn system_dir() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer and its length match; the call writes at most that many units.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}
