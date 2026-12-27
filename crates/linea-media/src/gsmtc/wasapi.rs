//! The talk with Windows' mixer: the audio sessions of an app's processes, on every device that plays.
use windows::core::{Interface, Result, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE};
use windows::Win32::Media::Audio::{
    eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};

use super::mixer::{loudness, sounds, told, App, Session};
use crate::volume::{Mixer, Reading};

/// COM on this thread, for as long as it lives. On one that already has it in another way, that one does.
struct Com(bool);

impl Com {
    fn here() -> Self {
        // SAFETY: undone once, on this same thread (`Com` never leaves it).
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: the pair of the call that made it.
            unsafe { CoUninitialize() };
        }
    }
}

struct Process(HANDLE);

impl Process {
    fn open(id: u32) -> Option<Self> {
        // SAFETY: closed once, as it drops.
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok().map(Self)
    }

    fn path(&self) -> String {
        let mut text = [0_u16; 1_024];
        let mut size = text.len() as u32;
        // SAFETY: it writes at most `size` of `text`, and says how much.
        match unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut size) } {
            Ok(()) => String::from_utf16_lossy(&text[..size as usize]),
            Err(_) => String::new(),
        }
    }

    fn family(&self) -> Option<String> {
        let mut text = [0_u16; 256];
        let mut size = text.len() as u32;
        // SAFETY: as above; `size` counts the zero it ends with.
        let error = unsafe { GetPackageFamilyName(self.0, &mut size, Some(PWSTR(text.as_mut_ptr()))) };
        (error == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..(size as usize).saturating_sub(1)]))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, and closed here alone.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The volume of each session of `app`, and whether it sounds. One that is over ([`sounds`]), and a device or a session that
/// goes away meanwhile, are left out.
fn sessions(app: &App) -> Result<Vec<(ISimpleAudioVolume, bool)>> {
    let mut of_app = Vec::new();
    // SAFETY: COM calls on interfaces this thread made, each checked.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for device in (0..devices.GetCount()?).filter_map(|i| devices.Item(i).ok()) {
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(list) = manager.GetSessionEnumerator() else { continue };
            for control in (0..list.GetCount().unwrap_or(0)).filter_map(|i| list.GetSession(i).ok()) {
                let Ok(id) = control.cast::<IAudioSessionControl2>().and_then(|control| control.GetProcessId()) else { continue };
                // 0: the system's own sounds.
                let Some(process) = (id != 0).then(|| Process::open(id)).flatten() else { continue };
                if app.has(&process.path(), process.family().as_deref()) {
                    let sounds = control.GetState().ok().and_then(|state| sounds(state.0));
                    if let (Some(sounds), Ok(volume)) = (sounds, control.cast()) {
                        of_app.push((volume, sounds));
                    }
                }
            }
        }
    }
    Ok(of_app)
}

fn read(app: &App) -> Result<Option<u8>> {
    let _com = Com::here();
    let of_app = sessions(app)?;
    // SAFETY: as above.
    let read = of_app.iter().filter_map(|(volume, active)| unsafe { Some(Session { active: *active, level: volume.GetMasterVolume().ok()?, muted: volume.GetMute().ok()?.as_bool() }) });
    Ok(loudness(&read.collect::<Vec<_>>()))
}

/// Every session of the app, so that it is as loud on whichever it goes on. Whether one took it: one that goes away
/// meanwhile leaves the others to it.
fn write(app: &App, percent: u8) -> Result<bool> {
    let _com = Com::here();
    let (level, muted) = told(percent);
    let mut took = false;
    for (volume, _) in sessions(app)? {
        // SAFETY: as above; no event context, since nobody here listens.
        let told = unsafe {
            level.map_or(Ok(()), |level| volume.SetMasterVolume(level, std::ptr::null())).and_then(|()| volume.SetMute(muted, std::ptr::null()))
        };
        match told {
            Ok(()) => took = true,
            Err(error) => tracing::debug!(%error, "a session did not take the volume"),
        }
    }
    Ok(took)
}

pub(super) struct WindowsMixer;

impl Mixer for WindowsMixer {
    type App = App;

    fn read(&self, app: &App) -> Reading {
        match read(app) {
            Ok(Some(percent)) => Reading::At(percent),
            Ok(None) => Reading::Closed,
            Err(error) => {
                tracing::debug!(%error, "the mixer did not answer");
                Reading::Silent
            }
        }
    }

    fn write(&self, app: &App, percent: u8) -> bool {
        write(app, percent).unwrap_or_else(|error| {
            tracing::warn!(%error, "the mixer did not take the volume");
            false
        })
    }
}

#[cfg(test)]
mod tests;
