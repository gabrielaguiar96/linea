//! The volume of Spotify and Apple Music, by the one way they give it to: their AppleScript property `sound volume`
//! (`pVol` in the dictionary of both), read and written with Apple Events. macOS lets an app send them to another only once
//! the person said yes to its own question. What asks it here is [`MacMixer::ask`] alone, which is for a person who used the
//! volume: everything else finds out where the matter stands without a question (`AEDeterminePermissionToAutomateTarget`
//! with none) and is sent with `kAEDoNotPromptForUserConsent`. The answer is the system's to keep (Settings, Privacy and
//! Security, Automation), and nothing of it is written down here: changed there, the next read knows.
//!
//! The app is its process, the one that plays: none is ever opened by this.
use std::ffi::{c_char, c_void, CStr};

use super::bundle_of;
use crate::volume::{Mixer, Reading};

type OSErr = i16;
type OSStatus = i32;
type Code = u32;

const fn code(of: &[u8; 4]) -> Code {
    u32::from_be_bytes(*of)
}

const CORE: Code = code(b"core");
const GET: Code = code(b"getd");
const SET: Code = code(b"setd");
const DIRECT: Code = code(b"----");
const ERROR: Code = code(b"errn");
const INT32: Code = code(b"long");
const PROCESS: Code = code(b"kpid");
const ANY: Code = code(b"****");

const NOT_PERMITTED: OSStatus = -1743;
const WOULD_ASK: OSStatus = -1744;

/// `kAEWaitReply | kAENeverInteract | kAEDoNotPromptForUserConsent`.
const SEND: i32 = 0x3 | 0x10 | 0x2_0000;
/// In ticks of 1/60 s. An app that hangs is waited for this long, on a thread of nobody's.
const TIMEOUT: isize = 120;

/// `the sound volume of the application`, and the number it is set to.
const VOLUME: &CStr = c"'----':obj {want:type(prop),form:prop,seld:type(pVol),from:null()}";
const VOLUME_TO: &CStr = c"'----':obj {want:type(prop),form:prop,seld:type(pVol),from:null()},data:long(@)";

/// `AEDesc`: two-byte packing, as its header has it.
#[repr(C, packed(2))]
struct Desc {
    kind: Code,
    data: *mut c_void,
}

impl Desc {
    const fn none() -> Self {
        Self { kind: code(b"null"), data: std::ptr::null_mut() }
    }
}

impl Drop for Desc {
    fn drop(&mut self) {
        // SAFETY: a descriptor the manager made, or the null one, which it takes too.
        unsafe { AEDisposeDesc(self) };
    }
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn AECreateDesc(kind: Code, data: *const c_void, size: isize, result: *mut Desc) -> OSErr;
    fn AEDisposeDesc(desc: *mut Desc) -> OSErr;
    fn AEDeterminePermissionToAutomateTarget(target: *const Desc, class: Code, id: Code, ask: u8) -> OSStatus;
    fn AEBuildAppleEvent(class: Code, id: Code, address: Code, data: *const c_void, size: isize, return_id: i16, transaction: i32, result: *mut Desc, error: *mut c_void, format: *const c_char, ...) -> OSStatus;
    fn AESendMessage(event: *const Desc, reply: *mut Desc, mode: i32, timeout: isize) -> OSStatus;
    fn AEGetParamPtr(event: *const Desc, keyword: Code, kind: Code, actual: *mut Code, data: *mut c_void, most: isize, size: *mut isize) -> OSErr;
}

/// An address an event goes to: its type and its bytes.
struct Address<'a>(Code, &'a [u8]);

/// Where Linea stands with the app at `pid`. With `ask`, the person is asked if they never were, for as long as they take.
fn permission(pid: i32, ask: bool) -> OSStatus {
    let (mut target, at) = (Desc::none(), pid.to_ne_bytes());
    // SAFETY: the bytes and the descriptors live through both calls, which keep neither.
    unsafe {
        match AECreateDesc(PROCESS, at.as_ptr().cast(), at.len() as isize, &mut target) {
            0 => AEDeterminePermissionToAutomateTarget(&target, ANY, ANY, u8::from(ask)),
            error => error.into(),
        }
    }
}

/// The volume's event to `to`: read, or set to that much.
fn event(to: &Address, set: Option<u8>) -> Result<Desc, OSStatus> {
    let mut event = Desc::none();
    let Address(kind, bytes) = to;
    // SAFETY: `VOLUME` takes no argument and `VOLUME_TO` one of 32 bits; the manager copies all it is given.
    let error = unsafe {
        match set {
            None => AEBuildAppleEvent(CORE, GET, *kind, bytes.as_ptr().cast(), bytes.len() as isize, -1, 0, &mut event, std::ptr::null_mut(), VOLUME.as_ptr()),
            Some(percent) => AEBuildAppleEvent(CORE, SET, *kind, bytes.as_ptr().cast(), bytes.len() as isize, -1, 0, &mut event, std::ptr::null_mut(), VOLUME_TO.as_ptr(), i32::from(percent)),
        }
    };
    if error == 0 { Ok(event) } else { Err(error) }
}

fn number(of: &Desc, keyword: Code) -> Option<i32> {
    let (mut value, mut kind, mut size) = (0_i32, 0, 0);
    // SAFETY: the manager writes at most the size given, that of `value`.
    let error = unsafe { AEGetParamPtr(of, keyword, INT32, &mut kind, (&raw mut value).cast(), size_of::<i32>() as isize, &mut size) };
    (error == 0).then_some(value)
}

/// Sends it and waits for the app's answer.
fn send(event: &Desc) -> Result<Desc, OSStatus> {
    let mut reply = Desc::none();
    // SAFETY: both descriptors live through the call.
    match unsafe { AESendMessage(event, &mut reply, SEND, TIMEOUT) } {
        0 => match number(&reply, ERROR) {
            None | Some(0) => Ok(reply),
            Some(error) => Err(error),
        },
        error => Err(error),
    }
}

fn read_from(to: &Address) -> Result<u8, OSStatus> {
    let reply = send(&event(to, None)?)?;
    number(&reply, DIRECT).map(|percent| percent.clamp(0, 100) as u8).ok_or(0)
}

fn reading(outcome: Result<u8, OSStatus>) -> Reading {
    match outcome {
        Ok(percent) => Reading::At(percent),
        Err(NOT_PERMITTED) => Reading::Closed,
        Err(WOULD_ASK) => Reading::Unasked,
        Err(error) => {
            tracing::debug!(error, "the app did not say its volume");
            Reading::Silent
        }
    }
}

/// The apps whose volume is theirs to give, by their bundle: a fixed table. A tab has none of its own.
const TAKE_A_VOLUME: [&str; 2] = ["com.spotify.client", "com.apple.Music"];

pub(super) fn takes_a_volume(source: &str) -> bool {
    bundle_of(source).is_some_and(|bundle| TAKE_A_VOLUME.contains(&bundle))
}

pub(super) struct MacMixer {
    /// The person may be asked. Never by a build that tests drive.
    pub may_ask: bool,
}

impl Mixer for MacMixer {
    /// Its process.
    type App = i32;
    type Ears = ();

    /// Spotify's and Apple Music's own level is a property that their scripting answers when asked: no notice of the system's,
    /// CoreAudio's included, tells of it. Few would turn elsewhere one that is paused.
    fn every_ms(plays: bool) -> Option<u64> {
        Some(if plays { 1_000 } else { 5_000 })
    }

    fn read(&self, pid: &i32) -> Reading {
        reading(match permission(*pid, false) {
            0 => read_from(&Address(PROCESS, &pid.to_ne_bytes())),
            error => Err(error),
        })
    }

    fn ask(&self, pid: &i32) -> Reading {
        if self.may_ask {
            let answer = permission(*pid, true);
            tracing::info!(answer, "the person was asked about the volume of the app that plays");
        }
        self.read(pid)
    }

    fn write(&self, pid: &i32, percent: u8) -> bool {
        event(&Address(PROCESS, &pid.to_ne_bytes()), Some(percent))
            .and_then(|event| send(&event))
            .map_err(|error| tracing::warn!(error, "the app did not take the volume"))
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn only_the_two_apps_of_the_table_take_a_volume() {
        for source in ["mediaremote:com.spotify.client", "mediaremote:com.apple.Music"] {
            assert!(takes_a_volume(source), "{source}");
        }
        for source in ["mediaremote:com.google.Chrome", "mediaremote:com.apple.WebKit.GPU", "mediaremote:com.apple.Safari", "mediaremote:", "mpris:com.apple.Music"] {
            assert!(!takes_a_volume(source), "{source}");
        }
    }

    #[test]
    fn what_the_system_answers_is_read_as_it_means() {
        assert_eq!([Ok(40), Err(NOT_PERMITTED), Err(WOULD_ASK), Err(-600), Err(-1712)].map(reading), [Reading::At(40), Reading::Closed, Reading::Unasked, Reading::Silent, Reading::Silent]);
    }

    #[test]
    fn an_app_that_is_gone_is_silent_and_nothing_is_opened_for_it() {
        let mixer = MacMixer { may_ask: false };
        assert_eq!((mixer.read(&999_999), mixer.ask(&999_999), mixer.write(&999_999, 10)), (Reading::Silent, Reading::Silent, false));
    }

    type Handler = extern "C" fn(*const Desc, *mut Desc, *mut c_void) -> OSErr;
    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn AEInstallEventHandler(class: Code, id: Code, handler: Handler, context: *mut c_void, system: u8) -> OSErr;
        fn AEPutParamPtr(event: *mut Desc, keyword: Code, kind: Code, data: *const c_void, size: isize) -> OSErr;
        fn AEGetParamDesc(event: *const Desc, keyword: Code, kind: Code, result: *mut Desc) -> OSErr;
    }

    /// The property the event is about, of an app that has only its volume.
    fn property(event: *const Desc) -> Option<Code> {
        let (mut object, mut property, mut kind, mut size) = (Desc::none(), 0_u32, 0, 0);
        unsafe {
            (AEGetParamDesc(event, DIRECT, code(b"reco"), &mut object) == 0
                && AEGetParamPtr(&object, code(b"seld"), code(b"type"), &mut kind, (&raw mut property).cast(), 4, &mut size) == 0)
                .then_some(property)
        }
    }
    static AT: AtomicI32 = AtomicI32::new(62);
    extern "C" fn gives(event: *const Desc, reply: *mut Desc, _: *mut c_void) -> OSErr {
        if property(event) != Some(code(b"pVol")) {
            return -1728;
        }
        let at = AT.load(Ordering::SeqCst);
        unsafe { AEPutParamPtr(reply, DIRECT, INT32, (&raw const at).cast(), 4) }
    }
    extern "C" fn takes(event: *const Desc, _: *mut Desc, _: *mut c_void) -> OSErr {
        let to = number(unsafe { &*event }, code(b"data"));
        match (property(event), to) {
            (Some(property), Some(to)) if property == code(b"pVol") => {
                AT.store(to, Ordering::SeqCst);
                0
            }
            _ => -1728,
        }
    }

    /// The whole way of an event and its answer, with this very process as the app: the system asks nobody about that.
    #[test]
    fn the_events_say_what_an_app_with_that_property_understands() {
        // `kCurrentProcess`: handled on this thread, with no loop to wait for it in.
        let own = [0_u32.to_ne_bytes(), 2_u32.to_ne_bytes()].concat();
        let own = Address(code(b"psn "), &own);
        unsafe {
            assert_eq!(AEInstallEventHandler(CORE, GET, gives, std::ptr::null_mut(), 0), 0);
            assert_eq!(AEInstallEventHandler(CORE, SET, takes, std::ptr::null_mut(), 0), 0);
        }
        assert_eq!(read_from(&own), Ok(62));
        assert!(send(&event(&own, Some(35)).unwrap()).is_ok());
        assert_eq!((AT.load(Ordering::SeqCst), read_from(&own)), (35, Ok(35)));
        AT.store(250, Ordering::SeqCst);
        assert_eq!(read_from(&own), Ok(100));
    }
}
