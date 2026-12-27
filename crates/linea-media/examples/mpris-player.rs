//! A player of music on the session bus, silent, for the end-to-end tests of what Linea does with one's volume (Linux):
//!   mpris-player NAME VOLUME
//! It is `org.mpris.MediaPlayer2.NAME` and always plays the same song. A number on its input is its own volume changed by
//! hand; every volume written to it over the bus is a line of its output, `written 0.4`. It ends with its input.

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::collections::HashMap;
    use std::io::BufRead;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use dbus::arg::{RefArg, Variant};
    use dbus::blocking::Connection;
    use dbus::channel::{MatchingReceiver, Sender};
    use dbus::message::MatchRule;
    use dbus::Message;

    fn variant<T: RefArg + 'static>(value: T) -> Variant<Box<dyn RefArg>> {
        Variant(Box::new(value))
    }

    fn props(volume: f64) -> HashMap<String, Variant<Box<dyn RefArg>>> {
        let metadata = HashMap::from([
            ("xesam:title".to_string(), variant("A song of the bus".to_string())),
            ("xesam:artist".to_string(), variant(vec!["Linea E2E".to_string()])),
            ("mpris:length".to_string(), variant(240_000_000_i64)),
        ]);
        HashMap::from([
            ("PlaybackStatus".to_string(), variant("Playing".to_string())),
            ("Metadata".to_string(), variant(metadata)),
            ("Position".to_string(), variant(1_000_000_i64)),
            ("CanControl".to_string(), variant(true)),
            ("Volume".to_string(), variant(volume)),
        ])
    }

    let mut args = std::env::args().skip(1);
    let (Some(name), Some(volume)) = (args.next(), args.next()) else { return Err("mpris-player NAME VOLUME".into()) };
    let volume = Arc::new(Mutex::new(volume.parse::<f64>()?));
    let conn = Connection::new_session()?;
    conn.request_name(format!("org.mpris.MediaPlayer2.{name}"), false, false, true)?;

    let own = volume.clone();
    conn.start_receive(
        MatchRule::new_method_call(),
        Box::new(move |message: Message, conn: &Connection| {
            let reply = match message.member().as_deref() {
                Some("GetAll") => message.method_return().append1(props(*own.lock().unwrap())),
                Some("Set") => match message.read3::<String, String, Variant<f64>>() {
                    Ok((_, property, value)) if property == "Volume" => {
                        *own.lock().unwrap() = value.0;
                        println!("written {}", value.0);
                        message.method_return()
                    }
                    _ => message.error(&"org.freedesktop.DBus.Error.InvalidArgs".into(), c"only the volume is written here"),
                },
                _ => message.error(&"org.freedesktop.DBus.Error.UnknownMethod".into(), c"this player only has properties"),
            };
            let _ = conn.send(reply);
            true
        }),
    );

    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(by_hand) = line.trim().parse() {
                *volume.lock().unwrap() = by_hand;
            }
        }
        std::process::exit(0);
    });
    println!("ready");
    loop {
        conn.process(Duration::from_millis(50))?;
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("mpris-player: MPRIS is Linux's");
}
