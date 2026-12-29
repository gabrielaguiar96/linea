//! Windows: the child runs inside a Job Object that kills it when its last handle closes. Linea
//! holds the only handle (not inheritable), so the job closes when Linea drops the guard or dies.
//!
//! The child is assigned to the job right after `CreateProcess` returns, not created suspended
//! (std cannot resume a suspended child). Between the two calls the child already runs: a child
//! that started a process of its own in that window would leave that one outside the job. The
//! programs Linea runs (CrispASR, yt-dlp) spend far longer than that in their own startup.
use std::ffi::{c_void, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_Locate_DevNodeW, CM_GETIDLIST_FILTER_CLASS,
    CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Properties::DEVPKEY_Device_DriverVersion;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub(crate) type Tie = OwnedHandle;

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

pub(crate) fn spawn(cmd: &mut Command, stdout: Stdio, stderr: Stdio) -> io::Result<(Child, Tie)> {
    silence_loader_errors();
    let job = kill_on_close_job()?;
    // No console window: Linea is a GUI app and its children are console programs.
    let mut child = cmd.stdin(Stdio::null()).stdout(stdout).stderr(stderr).creation_flags(CREATE_NO_WINDOW).spawn()?;
    // SAFETY: both handles are valid for the duration of the call.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let error = io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok((child, job))
}

/// The system directory (`C:\Windows\System32`), where system DLLs live.
pub(crate) fn system_dir() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer and its length match; the call writes at most that many units.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (len > 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}

/// What the disk has left for this person (their quota counts).
pub(crate) fn free_space(dir: &Path) -> io::Result<u64> {
    let dir: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: `dir` ends in NUL and lives across the call, which writes to `free` alone: the other two may be null.
    let read = unsafe { GetDiskFreeSpaceExW(dir.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

/// The class of the graphics cards (`GUID_DEVCLASS_DISPLAY`).
const DISPLAY_CLASS: &str = "{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The devices of [`DISPLAY_CLASS`] that are there now (not one that was taken out), each with its driver's version.
pub(crate) fn display_adapters() -> Vec<String> {
    const FILTER: u32 = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    let class: Vec<u16> = DISPLAY_CLASS.encode_utf16().chain([0]).collect();
    let mut len = 0;
    // SAFETY: `class` ends in NUL and lives across the call, which writes to `len` alone.
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, class.as_ptr(), FILTER) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut ids = vec![0u16; len as usize];
    // SAFETY: as above, and the call writes at most the `len` units `ids` has.
    if unsafe { CM_Get_Device_ID_ListW(class.as_ptr(), ids.as_mut_ptr(), len, FILTER) } != CR_SUCCESS {
        return Vec::new();
    }
    // One after the other, each ended by a NUL.
    ids.split(|unit| *unit == 0).filter(|id| !id.is_empty()).map(|id| format!("{} {}", String::from_utf16_lossy(id), driver_version(id))).collect()
}

/// The version of the driver of the device `id`; empty for one with none.
fn driver_version(id: &[u16]) -> String {
    let id: Vec<u16> = id.iter().copied().chain([0]).collect();
    let (mut device, mut kind) = (0, 0);
    let mut text = [0u16; 128];
    let mut bytes = std::mem::size_of_val(&text) as u32;
    // SAFETY: `id` ends in NUL; every pointer is to a local that lives across the calls, and `bytes` is the size of `text`.
    let read = unsafe {
        CM_Locate_DevNodeW(&mut device, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS
            && CM_Get_DevNode_PropertyW(device, &DEVPKEY_Device_DriverVersion, &mut kind, text.as_mut_ptr().cast(), &mut bytes, 0) == CR_SUCCESS
    };
    if !read {
        return String::new();
    }
    String::from_utf16_lossy(&text).trim_end_matches('\0').to_string()
}
