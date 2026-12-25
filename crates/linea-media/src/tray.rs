//! Whether the desktop shows tray icons. GNOME shows none by itself: an app whose window only hides has no way out there.
use std::time::Duration;

use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;

use crate::mpris::connect;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// The one that keeps the icons (KDE, GNOME's AppIndicator extension) says whether somebody draws them.
pub fn tray_shown() -> bool {
    shown_on(None)
}

fn shown_on(address: Option<&str>) -> bool {
    let Ok(conn) = connect(address) else { return false };
    let watcher = conn.with_proxy(WATCHER, "/StatusNotifierWatcher", Duration::from_millis(500));
    watcher.get(WATCHER, "IsStatusNotifierHostRegistered").unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};

    use dbus::arg::Variant;
    use dbus::channel::{MatchingReceiver, Sender};
    use dbus::message::MatchRule;

    use super::*;

    /// A bus of its own, gone with the test.
    #[test]
    fn a_tray_is_there_when_somebody_draws_its_icons() {
        let mut bus = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
        let mut address = String::new();
        std::io::BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_string();
        assert!(!shown_on(Some(&address)), "nobody keeps icons");

        let (drawn, over) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (up, ready) = mpsc::channel();
        let watcher = std::thread::spawn({
            let (address, drawn, over) = (address.clone(), drawn.clone(), over.clone());
            move || {
                let conn = connect(Some(&address)).unwrap();
                conn.request_name(WATCHER, false, true, false).unwrap();
                conn.start_receive(MatchRule::new_method_call(), Box::new(move |asked, conn| {
                    let _ = conn.send(asked.method_return().append1(Variant(drawn.load(Ordering::SeqCst))));
                    true
                }));
                up.send(()).unwrap();
                while !over.load(Ordering::SeqCst) {
                    conn.process(Duration::from_millis(20)).unwrap();
                }
            }
        });
        ready.recv().unwrap();
        assert!(!shown_on(Some(&address)), "kept, and drawn by nobody");
        drawn.store(true, Ordering::SeqCst);
        assert!(shown_on(Some(&address)));

        over.store(true, Ordering::SeqCst);
        watcher.join().unwrap();
        bus.kill().unwrap();
        bus.wait().unwrap();
        assert!(!shown_on(Some(&address)), "no bus");
    }
}
