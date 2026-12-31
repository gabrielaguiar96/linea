//! The talk with Windows' mixer: the audio sessions of an app's processes, on every device that plays.
use windows::core::{implement, Interface, Ref, Result, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    eRender, AudioSessionDisconnectReason, AudioSessionState, EDataFlow, ERole, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents,
    IAudioSessionEvents_Impl, IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};

use super::mixer::{loudness, sounds, told, App, Session};
use crate::volume::{Mixer, Notice, Reading};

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

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM is on, on the thread of every caller ([`Com`]).
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// The sessions of each device that plays. One that goes away meanwhile is left out.
fn managers(devices: &IMMDeviceEnumerator) -> Result<Vec<IAudioSessionManager2>> {
    // SAFETY: COM calls on interfaces this thread made, each checked.
    unsafe {
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        Ok((0..devices.GetCount()?).filter_map(|i| devices.Item(i).ok()?.Activate(CLSCTX_ALL, None).ok()).collect())
    }
}

/// The sessions of `app` on one device.
fn of_app(manager: &IAudioSessionManager2, app: &App) -> Vec<IAudioSessionControl> {
    let is_of_app = |control: &IAudioSessionControl| {
        // SAFETY: as above.
        let Ok(id) = control.cast::<IAudioSessionControl2>().and_then(|control| unsafe { control.GetProcessId() }) else { return false };
        // 0: the system's own sounds.
        (id != 0).then(|| Process::open(id)).flatten().is_some_and(|process| app.has(&process.path(), process.family().as_deref()))
    };
    // SAFETY: as above.
    unsafe {
        let Ok(list) = manager.GetSessionEnumerator() else { return Vec::new() };
        (0..list.GetCount().unwrap_or(0)).filter_map(|i| list.GetSession(i).ok()).filter(is_of_app).collect()
    }
}

/// The volume of each session of `app`, and whether it sounds. One that is over ([`sounds`]), or goes away meanwhile, is left
/// out.
fn sessions(app: &App) -> Result<Vec<(ISimpleAudioVolume, bool)>> {
    let all = managers(&enumerator()?)?.into_iter().flat_map(|manager| of_app(&manager, app));
    // SAFETY: as above.
    Ok(all.filter_map(|control| Some((control.cast().ok()?, sounds(unsafe { control.GetState() }.ok()?.0)?))).collect())
}

/// Calls the notice at what may change how loud an app is: a session's volume or state, another session, another device.
#[implement(IAudioSessionEvents, IAudioSessionNotification, IMMNotificationClient)]
struct Told(Notice);

impl IAudioSessionEvents_Impl for Told_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        (self.0)();
        Ok(())
    }
}

impl IAudioSessionNotification_Impl for Told_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        (self.0)();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Told_Impl {
    /// One that comes, goes or is unplugged.
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.0)();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// What the mixer tells of one app, heard for as long as this lives. A session's or a device's own word needs both sides
/// kept: whoever hears and who it is heard from.
#[derive(Default)]
pub(super) struct Ears {
    sessions: Vec<(IAudioSessionControl, IAudioSessionEvents)>,
    managers: Vec<(IAudioSessionManager2, IAudioSessionNotification)>,
    devices: Option<(IMMDeviceEnumerator, IMMNotificationClient)>,
    /// COM stays on this thread while they are: last to go.
    _com: Option<Com>,
}

impl Ears {
    /// And whether all of it is heard: a device or a session that refuses, as one going away does, leaves the others to be.
    fn of(app: &App, notice: &Notice) -> Result<(Self, bool)> {
        let com = Some(Com::here());
        let devices = enumerator()?;
        let client: IMMNotificationClient = Told(notice.clone()).into();
        // SAFETY: as above; each is taken back as this drops.
        unsafe { devices.RegisterEndpointNotificationCallback(&client) }?;
        let mut all = true;
        let mut ears = Self { sessions: Vec::new(), managers: Vec::new(), devices: Some((devices.clone(), client)), _com: com };
        for manager in managers(&devices)? {
            let created: IAudioSessionNotification = Told(notice.clone()).into();
            // Before the sessions are listed: Windows tells of another one only to who listed them since.
            if unsafe { manager.RegisterSessionNotification(&created) }.is_err() {
                all = false;
                continue;
            }
            for control in of_app(&manager, app) {
                let events: IAudioSessionEvents = Told(notice.clone()).into();
                if unsafe { control.RegisterAudioSessionNotification(&events) }.is_ok() {
                    ears.sessions.push((control, events));
                } else {
                    all = false;
                }
            }
            ears.managers.push((manager, created));
        }
        Ok((ears, all))
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        // SAFETY: the pairs of the calls that made them, on the thread that did.
        unsafe {
            for (control, events) in &self.sessions {
                let _ = control.UnregisterAudioSessionNotification(events);
            }
            for (manager, created) in &self.managers {
                let _ = manager.UnregisterSessionNotification(created);
            }
            if let Some((devices, client)) = &self.devices {
                let _ = devices.UnregisterEndpointNotificationCallback(client);
            }
        }
    }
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
        // SAFETY: as above; no event context: Linea hears of its own change as of any other, and reads what it already knows.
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
    type Ears = Ears;

    fn listen(&self, app: &App, notice: &Notice, ears: &mut Ears) -> bool {
        let heard = Ears::of(app, notice).map_err(|error| tracing::debug!(%error, "the mixer is not heard"));
        let (heard, all) = heard.unwrap_or_default();
        *ears = heard;
        all
    }

    /// The mixer tells of each.
    fn every_ms(_plays: bool) -> Option<u64> {
        None
    }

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
