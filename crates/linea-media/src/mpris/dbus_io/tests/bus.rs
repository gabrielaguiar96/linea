//! The reader against a real bus.
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use dbus::channel::Sender;

use super::*;

/// A real bus of the test's own, with one player on it, which counts how often it is asked.
/// `LINEA_MEDIA_E2E=1` selects it (`media.yml`): it needs `dbus-daemon`.
#[test]
fn a_paused_player_is_only_read_as_the_bus_tells_of_it() {
    if std::env::var("LINEA_MEDIA_E2E").as_deref() != Ok("1") {
        eprintln!("not run: LINEA_MEDIA_E2E=1 selects it");
        return;
    }
    let mut daemon = std::process::Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut address = String::new();
    std::io::BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    let source = MprisSource::on(Some(address.clone()), OwnIdentity::nobody());

    let (song, asked, leaves) = (Arc::new(Mutex::new(("one", 5_i64))), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let (says, tells) = std::sync::mpsc::channel::<Message>();
    let (has, counts, gone) = (song.clone(), asked.clone(), leaves.clone());
    let player = std::thread::spawn(move || {
        let conn = connect(Some(&address)).unwrap();
        conn.start_receive(
            MatchRule::new_method_call(),
            Box::new(move |message: Message, conn: &Connection| {
                counts.fetch_add(1, Ordering::SeqCst);
                let (title, seconds) = *has.lock().unwrap();
                let metadata = HashMap::from([("xesam:title".to_string(), variant(title.to_string()))]);
                let all = [("PlaybackStatus", variant("Paused".to_string())), ("Metadata", variant(metadata)), ("Position", variant(seconds * 1_000_000))];
                let _ = conn.send(message.method_return().append1(all.into_iter().map(|(key, value)| (key.to_string(), value)).collect::<Props>()));
                true
            }),
        );
        conn.request_name("org.mpris.MediaPlayer2.test", false, false, true).unwrap();
        while !gone.load(Ordering::SeqCst) {
            conn.process(Duration::from_millis(20)).unwrap();
            for signal in tells.try_iter() {
                conn.send(signal).unwrap();
            }
        }
    });
    let has = |what: Option<(&str, u64)>| {
        let limit = Instant::now() + Duration::from_secs(3);
        while Instant::now() < limit {
            if source.current().as_ref().map(|np| (np.title.as_str(), np.position_ms)) == what {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    };
    assert!(has(Some(("one", 5_000))), "it came to the bus");
    std::thread::sleep(Duration::from_millis(600));
    asked.store(0, Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(asked.load(Ordering::SeqCst), 0, "nothing was told, and nobody asked");

    *song.lock().unwrap() = ("two", 5);
    let changed = Message::new_signal(PLAYER_PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged").unwrap();
    says.send(changed.append3(PLAYER_IFACE, Props::new(), vec!["Metadata"])).unwrap();
    assert!(has(Some(("two", 5_000))));
    *song.lock().unwrap() = ("two", 90);
    says.send(Message::new_signal(PLAYER_PATH, PLAYER_IFACE, "Seeked").unwrap().append1(90_000_000_i64)).unwrap();
    assert!(has(Some(("two", 90_000))));
    leaves.store(true, Ordering::SeqCst);
    player.join().unwrap();
    assert!(has(None), "it left the bus");
    daemon.kill().unwrap();
    daemon.wait().unwrap();
}
