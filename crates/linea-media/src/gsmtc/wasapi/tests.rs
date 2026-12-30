//! With Windows' own mixer, on a machine with something to play on: this process is the app, with two silent sessions.
//! `LINEA_MEDIA_E2E=1` selects it (`media.yml`), and then a machine with no device fails it.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use windows::Win32::Media::Audio::{eMultimedia, IAudioClient, AUDCLNT_SHAREMODE_SHARED};
use windows::Win32::System::Com::CoTaskMemFree;

/// A stream of nothing, in a session of its own.
fn sounds(session: u128) -> Result<IAudioClient> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let ready = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, Some(&GUID::from_u128(session)));
        CoTaskMemFree(Some(format.cast()));
        ready?;
        client.Start()?;
        Ok(client)
    }
}

#[test]
fn the_mixer_turns_every_session_of_an_app_and_of_no_other() {
    if std::env::var("LINEA_MEDIA_E2E").as_deref() != Ok("1") {
        eprintln!("not run: LINEA_MEDIA_E2E=1 selects it");
        return;
    }
    let _com = Com::here();
    let own = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
    let own = App::File(own);
    assert_eq!(WindowsMixer.read(&own), Reading::Closed, "with no sound open there is nothing to turn");
    let one = sounds(0x6c696e65_6100_4000_8000_000000000001).expect("a device to play on");
    let two = sounds(0x6c696e65_6100_4000_8000_000000000002).unwrap();
    assert_eq!(sessions(&own).unwrap().iter().map(|(_, active)| *active).collect::<Vec<_>>(), [true, true]);

    assert!(WindowsMixer.write(&own, 37));
    assert_eq!(WindowsMixer.read(&own), Reading::At(37));
    let levels = || sessions(&own).unwrap().iter().map(|(volume, _)| unsafe { ((volume.GetMasterVolume().unwrap() * 100.0).round(), volume.GetMute().unwrap().as_bool()) }).collect::<Vec<_>>();
    assert_eq!(levels(), [(37.0, false), (37.0, false)]);
    // Muted, and the level is still there for who unmutes it in Windows' own mixer.
    assert!(WindowsMixer.write(&own, 0));
    assert_eq!((WindowsMixer.read(&own), levels()), (Reading::At(0), vec![(37.0, true), (37.0, true)]));
    assert!(WindowsMixer.write(&own, 80));
    assert_eq!(levels(), [(80.0, false), (80.0, false)]);
    // Turned there: one of the two down, and the app is as loud as the other; that one paused, as the first.
    unsafe { sessions(&own).unwrap()[0].0.SetMasterVolume(0.2, std::ptr::null()).unwrap() };
    assert_eq!(WindowsMixer.read(&own), Reading::At(80));
    let quieter = levels()[0].0 == 20.0;
    assert!(quieter, "the sessions keep their order");
    unsafe { two.Stop().unwrap() };
    std::thread::sleep(std::time::Duration::from_millis(300));
    let active: Vec<bool> = sessions(&own).unwrap().iter().map(|(_, active)| *active).collect();
    assert_eq!(active.iter().filter(|active| **active).count(), 1);
    // Nobody else's was touched, and nobody else's is read as ours.
    assert_eq!(WindowsMixer.read(&App::File("linea-nobody.exe".into())), Reading::Closed);
    assert!(!WindowsMixer.write(&App::File("linea-nobody.exe".into()), 5));
    // With both paused, the loudest of the two. (One whose sound was let go stays as a paused one while its process lives.)
    unsafe { one.Stop().unwrap() };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(sessions(&own).unwrap().iter().all(|(_, active)| !active));
    assert_eq!(WindowsMixer.read(&own), Reading::At(80));
    // The mixer tells of what changes, whoever changed it, and of another session.
    let told = Arc::new(AtomicUsize::new(0));
    let count = told.clone();
    let notice: Notice = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let tells = |what: &str| {
        let heard = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            told.load(Ordering::SeqCst) > 0
        });
        assert!(heard, "the mixer said nothing: {what}");
        std::thread::sleep(std::time::Duration::from_millis(300));
        told.store(0, Ordering::SeqCst);
    };
    let mut ears = Ears::default();
    assert!(WindowsMixer.listen(&own, &notice, &mut ears));
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(told.swap(0, Ordering::SeqCst), 0, "listening is no change");
    unsafe { sessions(&own).unwrap()[0].0.SetMasterVolume(0.5, std::ptr::null()).unwrap() };
    tells("a volume");
    let another = sounds(0x6c696e65_6100_4000_8000_000000000003).unwrap();
    tells("another session");
    assert!(WindowsMixer.listen(&own, &notice, &mut ears));
    unsafe { another.Stop().unwrap() };
    tells("one that stops");
    ears = Ears::default();
    unsafe { sessions(&own).unwrap()[0].0.SetMasterVolume(1.0, std::ptr::null()).unwrap() };
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(told.load(Ordering::SeqCst), 0, "nobody hears any more");
    drop(ears);
    // As it was found: Windows remembers an app's.
    assert!(WindowsMixer.write(&own, 100));
}
