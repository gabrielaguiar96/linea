// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/linux_mpris.rs (dbus_io) e linux_mpris_metadata.rs
//! The session bus talk. No session bus (a headless box) means no player, not an error.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use dbus::arg::{self, ArgType, RefArg, Variant};
use dbus::blocking::{Connection, Proxy};
use dbus::channel::MatchingReceiver;
use dbus::message::{MatchRule, MessageType};
use dbus::Message;
use linea_core::playback::{Loudness, NowPlaying, NowPlayingSource, PlaybackAction};

use super::{bus_name_for_source, now_playing_from_props, MprisPlayerProps, Volumes, BUS_PREFIX};
use crate::latest::{now_ms, Latest};
use crate::own::OwnIdentity;
use crate::presence::Presence;
use crate::wake::{spawn_reader, Found, Look, ReaderHandle, Wake, RETRY};

const DBUS_TIMEOUT: Duration = Duration::from_millis(200);
/// How often the position of a track that plays is read, while the window is on the screen: no player tells of it. A jump is a
/// `Seeked`, but a player says nothing of a speed that is not 1× (Chrome gives `Rate` as 1.0 whatever the video's is) nor of a
/// stall, and not every one says it jumped.
const POSITION: Duration = Duration::from_millis(250);
/// How often the session bus is looked for, where there is none.
const BUS: Duration = Duration::from_secs(1);
/// For how long the bus is listened to at a time.
const LISTEN: Duration = Duration::from_secs(60);
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";

type Props = HashMap<String, Variant<Box<dyn RefArg>>>;

/// Connect to the session bus at `address`, or the user's session bus when `None`.
pub(crate) fn connect(address: Option<&str>) -> Result<Connection, dbus::Error> {
    match address {
        None => Connection::new_session(),
        Some(address) => {
            let mut channel = dbus::channel::Channel::open_private(address)?;
            channel.register()?;
            Ok(Connection::from(channel))
        }
    }
}

/// What the bus says of its players: one comes or goes, and what one has or where it is changed.
const NOTICES: [&str; 3] = [
    "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'",
    "type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/mpris/MediaPlayer2'",
    "type='signal',interface='org.mpris.MediaPlayer2.Player',member='Seeked',path='/org/mpris/MediaPlayer2'",
];

/// Rings `wake` at each notice, for as long as `conn` lasts and somebody reads.
fn listen(conn: &Connection, wake: &Wake) -> Result<(), dbus::Error> {
    let bus = conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", DBUS_TIMEOUT);
    for notice in NOTICES {
        bus.method_call::<(), _, _, _>("org.freedesktop.DBus", "AddMatch", (notice,))?;
    }
    let rings = wake.clone();
    let heard = move |_: Message, _: &Connection| {
        rings.ring();
        true
    };
    conn.start_receive(MatchRule::new().with_type(MessageType::Signal), Box::new(heard));
    // What went by before it listened.
    wake.ring();
    while !wake.over() {
        conn.process(LISTEN)?;
    }
    Ok(())
}

/// The bus, for as long as the reader reads; one that goes, or is not there yet, is looked for again.
fn spawn_listener(address: Option<String>, wake: Wake) {
    let spawned = std::thread::Builder::new().name("linea-media-mpris-bus".into()).spawn(move || {
        while !wake.over() {
            if let Err(error) = connect(address.as_deref()).and_then(|conn| listen(&conn, &wake)) {
                tracing::debug!(%error, "the session bus is not heard");
                // Its players went with it.
                wake.ring();
            }
            std::thread::sleep(BUS);
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot listen to the session bus");
    }
}

fn pace(look: Look) -> Option<Duration> {
    match look {
        Look { unsure: true, .. } => Some(RETRY),
        Look { plays: true, seen: true, .. } => Some(POSITION),
        _ => None,
    }
}

fn list_players(conn: &Connection) -> Result<Vec<String>, dbus::Error> {
    let proxy = conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", DBUS_TIMEOUT);
    let (names,): (Vec<String>,) = proxy.method_call("org.freedesktop.DBus", "ListNames", ())?;
    Ok(names.into_iter().filter(|name| name.starts_with(BUS_PREFIX)).collect())
}

fn player<'a>(conn: &'a Connection, bus_name: &'a str) -> Proxy<'a, &'a Connection> {
    conn.with_proxy(bus_name, PLAYER_PATH, DBUS_TIMEOUT)
}

fn get_all(proxy: &Proxy<&Connection>) -> Result<MprisPlayerProps, dbus::Error> {
    let (all,): (Props,) = proxy.method_call("org.freedesktop.DBus.Properties", "GetAll", (PLAYER_IFACE,))?;
    Ok(parse_props(&all))
}

fn prop<T: arg::Arg + Clone + 'static>(all: &Props, key: &str) -> Option<T> {
    all.get(key).and_then(|v| arg::cast::<T>(v.0.as_ref()).cloned())
}

fn string(value: &dyn RefArg) -> Option<String> {
    (value.arg_type() == ArgType::String).then(|| value.as_str().map(str::to_string)).flatten()
}

fn parse_props(all: &Props) -> MprisPlayerProps {
    let mut props = MprisPlayerProps {
        playback_status: prop::<String>(all, "PlaybackStatus").unwrap_or_default(),
        position_us: prop::<i64>(all, "Position"),
        can_control: prop::<bool>(all, "CanControl").unwrap_or(true),
        can_seek: prop::<bool>(all, "CanSeek").unwrap_or(false),
        volume: prop::<f64>(all, "Volume"),
        ..Default::default()
    };
    parse_metadata(all.get("Metadata"), &mut props);
    props
}

/// Decode the nested `Metadata` `a{sv}`; a value of the wrong type is ignored, not fatal.
fn parse_metadata(meta: Option<&Variant<Box<dyn RefArg>>>, props: &mut MprisPlayerProps) {
    let Some(meta) = meta.filter(|meta| meta.0.signature() == "a{sv}") else { return };
    // The dictionary iterator yields interleaved keys and values.
    let Some(mut entries) = meta.0.as_iter() else { return };
    while let (Some(key), Some(wrapped)) = (entries.next(), entries.next()) {
        let (Some(key), Some(value)) = (key.as_str(), wrapped.as_iter().and_then(|mut inner| inner.next())) else {
            continue;
        };
        match key {
            "xesam:title" => props.title = string(value),
            "xesam:album" => props.album = string(value),
            "xesam:artist" if value.signature() == "as" => {
                props.artists = value.as_iter().map(|artists| artists.filter_map(string).collect()).unwrap_or_default();
            }
            "mpris:length" if value.arg_type() == ArgType::Int64 => props.length_us = value.as_i64(),
            "mpris:length" if value.arg_type() == ArgType::UInt64 => {
                props.length_us = value.as_u64().and_then(|us| i64::try_from(us).ok());
            }
            "mpris:trackid" if value.arg_type() == ArgType::ObjectPath => props.track_id = value.as_str().map(str::to_string),
            _ => {}
        }
    }
}

/// The two calls the reader makes on the bus (a stand-in in the tests).
trait Bus {
    fn list(&self) -> Result<Vec<String>, dbus::Error>;
    fn get_all(&self, bus_name: &str) -> Result<MprisPlayerProps, dbus::Error>;
}

impl Bus for Connection {
    fn list(&self) -> Result<Vec<String>, dbus::Error> {
        list_players(self)
    }

    fn get_all(&self, bus_name: &str) -> Result<MprisPlayerProps, dbus::Error> {
        get_all(&player(self, bus_name))
    }
}

/// Every player on the bus, each stamped at the middle of its own call (`Position` is live).
/// A player's presence is the bus's listing (`ListNames`), and an unanswered `GetAll` is its last
/// answer, under the limit: the rule of [`Presence`].
fn read_players<B: Bus>(bus: &B, presence: &mut Presence, volumes: &Volumes) -> Result<Vec<NowPlaying>, dbus::Error> {
    let mut players = Vec::new();
    let names = bus.list()?;
    presence.listed(&names);
    for bus_name in names {
        let (before, asked) = (now_ms(), volumes.asked());
        let outcome = bus.get_all(&bus_name);
        let read_at = before + now_ms().saturating_sub(before) / 2;
        let outcome = outcome.map(|props| {
            let track = now_playing_from_props(&bus_name, &props, read_at);
            if let Some(track) = &track {
                volumes.read(&track.source, &props, asked);
            }
            track
        });
        players.extend(presence.answered(&bus_name, outcome, read_at));
    }
    Ok(players)
}

/// One read for the poller. A listing that gets no answer (the same 200 ms timeout, under load)
/// reads every player of the last listing as unanswered, and the connection is dropped, so the next
/// read reconnects. No bus is no player, except right after a listing that named players: a
/// reconnect that fails then is the same listing with no answer (the same rule, the same limit,
/// after which its players are gone).
fn read_once<B: Bus>(conn: &mut Option<B>, connect: impl FnOnce() -> Option<B>, presence: &mut Presence, volumes: &Volumes) -> Vec<NowPlaying> {
    if conn.is_none() {
        *conn = connect();
    }
    let Some(bus) = conn.as_ref() else {
        return if presence.has_players() { presence.unlisted("no session bus", now_ms()) } else { Vec::new() };
    };
    read_players(bus, presence, volumes).unwrap_or_else(|error| {
        *conn = None;
        presence.unlisted(error, now_ms())
    })
}

fn perform(bus_name: &str, action: PlaybackAction) -> Result<(), dbus::Error> {
    let conn = Connection::new_session()?;
    let proxy = player(&conn, bus_name);
    let props = get_all(&proxy)?;
    if !props.can_control {
        return Err(dbus::Error::new_failed("player cannot be controlled"));
    }
    let call = |method: &str| proxy.method_call::<(), _, _, _>(PLAYER_IFACE, method, ());
    match action {
        PlaybackAction::Play => call("Play"),
        PlaybackAction::Pause => call("Pause"),
        PlaybackAction::Next => call("Next"),
        PlaybackAction::Previous => call("Previous"),
        PlaybackAction::Seek(position_ms) => {
            if !props.can_seek {
                return Err(dbus::Error::new_failed("player cannot seek"));
            }
            let target_us = i64::try_from(position_ms).unwrap_or(i64::MAX / 1_000).saturating_mul(1_000);
            match props.track_id.as_deref().and_then(|id| dbus::Path::new(id).ok()) {
                // Absolute when the player names the track; relative otherwise.
                Some(track) => proxy.method_call(PLAYER_IFACE, "SetPosition", (track, target_us)),
                None => proxy.method_call(PLAYER_IFACE, "Seek", (target_us.saturating_sub(props.position_us.unwrap_or(0)),)),
            }
        }
    }
}

fn turn_up_to(bus_name: &str, percent: u8) -> Result<(), dbus::Error> {
    let conn = Connection::new_session()?;
    let volume = Variant(f64::from(percent) / 100.0);
    player(&conn, bus_name).method_call("org.freedesktop.DBus.Properties", "Set", (PLAYER_IFACE, "Volume", volume))
}

/// The Linux source: as the bus tells of a change, and at the [`pace`] of what plays, reads every MPRIS player and keeps the
/// one that owns the clock.
pub struct MprisSource {
    latest: Latest,
    volumes: Volumes,
    wake: Wake,
    _reader: ReaderHandle,
}

impl MprisSource {
    pub fn start(own: OwnIdentity) -> Arc<Self> {
        Self::on(None, own)
    }

    /// On the bus at `address` ([`connect`]).
    fn on(address: Option<String>, own: OwnIdentity) -> Arc<Self> {
        let latest = Latest::with_own(own);
        let mut conn = None;
        let mut presence = Presence::new("mpris player");
        let volumes = Volumes::default();
        let read = volumes.clone();
        let wake = Wake::default();
        spawn_listener(address.clone(), wake.clone());
        let reader = spawn_reader("mpris", wake.clone(), latest.clone(), None, pace, move || {
            let players = read_once(&mut conn, || connect(address.as_deref()).ok(), &mut presence, &read);
            Found { sessions: Ok(players), quiet: presence.quiet() }
        });
        Arc::new(Self { latest, volumes, wake, _reader: reader })
    }
}

impl NowPlayingSource for MprisSource {
    fn name(&self) -> &'static str {
        "mpris"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.latest.current()
    }

    fn answered(&self) -> bool {
        self.latest.answered()
    }

    fn release(&self) -> bool {
        self.latest.release()
    }

    fn watched(&self, seen: bool) {
        self.wake.watched(seen);
    }

    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        let track = self.current();
        let volume = track.as_ref().and_then(|track| self.volumes.of(&track.source)).map(Loudness::At);
        (track, volume)
    }

    fn set_volume(&self, percent: u8) -> bool {
        let Some(source) = self.current().map(|np| np.source) else { return false };
        let Some(bus_name) = bus_name_for_source(&source) else { return false };
        self.volumes.turn(&source, percent, |percent| turn_up_to(&bus_name, percent).map_err(|error| tracing::warn!(%error, "mpris volume failed")).is_ok())
    }

    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        let Some(bus_name) = self.current().and_then(|np| bus_name_for_source(&np.source)) else { return false };
        perform(&bus_name, action).map_err(|error| tracing::warn!(%error, ?action, "mpris action failed")).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dbus::{Message, Path};
    use std::collections::BTreeMap;

    fn variant<T: RefArg + 'static>(value: T) -> Variant<Box<dyn RefArg>> {
        Variant(Box::new(value))
    }

    /// Round-trip `GetAll` through a real D-Bus message, as the bus delivers it.
    fn from_get_all_message(metadata: Variant<Box<dyn RefArg>>) -> MprisPlayerProps {
        let all = HashMap::from([
            ("PlaybackStatus".to_string(), variant("Playing".to_string())),
            ("Metadata".to_string(), metadata),
            ("CanSeek".to_string(), variant(true)),
            ("Volume".to_string(), variant(0.35_f64)),
        ]);
        let mut call = Message::new_method_call("org.mpris.MediaPlayer2.test", PLAYER_PATH, "org.freedesktop.DBus.Properties", "GetAll").unwrap();
        call.set_serial(1);
        let reply = call.method_return().append1(all);
        let decoded: Props = reply.read1().unwrap();
        parse_props(&decoded)
    }

    #[test]
    fn get_all_wire_metadata_preserves_every_field_and_artist() {
        let metadata = BTreeMap::from([
            ("mpris:trackid".to_string(), variant(Path::new("/org/mpris/MediaPlayer2/Track/1").unwrap())),
            ("mpris:length".to_string(), variant(120_000_000_i64)),
            ("xesam:title".to_string(), variant("Linea QA Tone".to_string())),
            ("xesam:artist".to_string(), variant(vec!["Artist One".to_string(), "Artist Two".to_string()])),
            ("xesam:album".to_string(), variant("QA Album".to_string())),
            ("unknown:flag".to_string(), variant(true)),
        ]);
        let props = from_get_all_message(variant(metadata));
        assert_eq!(props.title.as_deref(), Some("Linea QA Tone"));
        assert_eq!(props.artists, ["Artist One", "Artist Two"]);
        assert_eq!(props.album.as_deref(), Some("QA Album"));
        assert_eq!(props.track_id.as_deref(), Some("/org/mpris/MediaPlayer2/Track/1"));
        assert_eq!(props.length_us, Some(120_000_000));
        assert_eq!(props.volume, Some(0.35));
        let np = now_playing_from_props("org.mpris.MediaPlayer2.test", &props, 0).unwrap();
        assert_eq!(np.artist, "Artist One, Artist Two");
        assert_eq!(np.duration_ms, Some(120_000));
    }

    #[test]
    fn get_all_wire_unsigned_length_is_read() {
        let metadata = BTreeMap::from([
            ("xesam:title".to_string(), variant("t".to_string())),
            ("mpris:length".to_string(), variant(90_000_000_u64)),
        ]);
        assert_eq!(from_get_all_message(variant(metadata)).length_us, Some(90_000_000));
    }

    #[test]
    fn get_all_wire_metadata_rejects_wrong_types_without_losing_playback() {
        let metadata = BTreeMap::from([
            ("xesam:title".to_string(), variant(vec!["not a scalar".to_string()])),
            ("xesam:artist".to_string(), variant(vec![42_i32])),
            ("xesam:album".to_string(), variant(42_u32)),
            ("mpris:length".to_string(), variant(true)),
            ("mpris:trackid".to_string(), variant(true)),
        ]);
        let props = from_get_all_message(variant(metadata));
        assert!(props.title.is_none() && props.artists.is_empty() && props.album.is_none());
        assert!(props.length_us.is_none() && props.track_id.is_none());
        assert_eq!(props.playback_status, "Playing");
        assert!(props.can_seek);
    }

    #[test]
    fn get_all_wire_metadata_ignores_non_dictionary_and_empty_dictionary() {
        for metadata in [variant(vec!["not metadata".to_string()]), variant(BTreeMap::<String, Variant<Box<dyn RefArg>>>::new())] {
            let props = from_get_all_message(metadata);
            assert!(now_playing_from_props("org.mpris.MediaPlayer2.test", &props, 0).is_none());
            assert_eq!(props.playback_status, "Playing");
        }
    }

    #[test]
    fn no_session_bus_means_no_source() {
        let mut conn = None;
        let reach = || connect(Some("unix:path=/nonexistent/linea-bus")).ok();
        assert_eq!(read_once(&mut conn, reach, &mut Presence::new("mpris player"), &Volumes::default()), Vec::new());
        assert!(conn.is_none());
    }

    /// A stand-in bus: its listing, and each player's answer; `None` is no answer.
    struct FakeBus {
        names: Option<Vec<String>>,
        props: HashMap<String, MprisPlayerProps>,
        /// Runs before a player's answer comes.
        meanwhile: Option<Box<dyn Fn()>>,
    }

    impl Bus for FakeBus {
        fn list(&self) -> Result<Vec<String>, dbus::Error> {
            self.names.clone().ok_or_else(|| dbus::Error::new_failed("Did not receive a reply"))
        }

        fn get_all(&self, bus_name: &str) -> Result<MprisPlayerProps, dbus::Error> {
            if let Some(happens) = &self.meanwhile {
                happens();
            }
            self.props.get(bus_name).cloned().ok_or_else(|| dbus::Error::new_failed("Did not receive a reply"))
        }
    }

    /// The wiring of the reader: a `ListNames` with no answer drops the connection and reads the last
    /// listing's players as their last answers; a reconnect that fails right after is the same; a
    /// `GetAll` with no answer is the player's last answer.
    #[test]
    fn the_reader_holds_the_last_listing_through_a_listing_or_a_reconnect_with_no_answer() {
        const CHROME: &str = "org.mpris.MediaPlayer2.chromium.instance1";
        let props = MprisPlayerProps {
            playback_status: "Playing".into(),
            position_us: Some(10_000_000),
            title: Some("Song".into()),
            artists: vec!["Artist".into()],
            length_us: Some(200_000_000),
            can_control: true,
            ..Default::default()
        };
        let mut presence = Presence::new("mpris player");
        let volumes = Volumes::default();
        let answering = || Some(FakeBus { names: Some(vec![CHROME.into()]), props: HashMap::from([(CHROME.to_string(), props.clone())]), meanwhile: None });
        let mut conn = None;
        let first = read_once(&mut conn, answering, &mut presence, &volumes);
        assert_eq!(first.iter().map(|np| np.title.as_str()).collect::<Vec<_>>(), ["Song"]);
        // `GetAll` gets no answer: the last answer.
        let mut conn = Some(FakeBus { names: Some(vec![CHROME.into()]), props: HashMap::new(), meanwhile: None });
        assert_eq!(read_once(&mut conn, || None, &mut presence, &volumes).len(), 1, "the GetAll with no answer");
        // `ListNames` gets no answer: the last listing, and the connection is dropped.
        let mut conn = Some(FakeBus { names: None, props: HashMap::new(), meanwhile: None });
        assert_eq!(read_once(&mut conn, || None, &mut presence, &volumes).len(), 1, "the ListNames with no answer");
        assert!(conn.is_none(), "dropped, so the next read reconnects");
        // The reconnect fails: the same listing with no answer.
        assert_eq!(read_once(&mut conn, || None::<FakeBus>, &mut presence, &volumes).len(), 1, "the reconnect that fails");
        // Before any listing, no bus is no player.
        assert!(read_once(&mut None, || None::<FakeBus>, &mut Presence::new("mpris player"), &Volumes::default()).is_empty());
    }

    /// A real bus of the test's own, with one player on it, which counts how often it is asked.
    /// `LINEA_MEDIA_E2E=1` selects it (`media.yml`): it needs `dbus-daemon`.
    #[test]
    fn a_paused_player_is_only_read_as_the_bus_tells_of_it() {
        use dbus::channel::Sender;
        use std::io::BufRead;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Mutex;
        use std::time::Instant;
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

    #[test]
    fn only_what_no_player_tells_of_is_read_at_a_pace() {
        let look = Look { plays: false, unsure: false, seen: true };
        assert_eq!(pace(look), None, "with nothing playing, or paused, the bus tells of all there is");
        assert_eq!(pace(Look { plays: true, ..look }), Some(POSITION));
        assert_eq!(pace(Look { plays: true, seen: false, ..look }), None, "nobody sees where it is");
        for (plays, seen) in [(false, false), (true, false), (true, true)] {
            assert_eq!(pace(Look { plays, seen, unsure: true }), Some(RETRY));
        }
    }

    /// A change asked for while a `GetAll` is on its way: that answer has the level from before it.
    #[test]
    fn an_answer_on_its_way_does_not_undo_the_volume_just_asked_for() {
        const VLC: &str = "org.mpris.MediaPlayer2.vlc";
        let props = MprisPlayerProps { playback_status: "Playing".into(), title: Some("Song".into()), can_control: true, volume: Some(0.4), ..Default::default() };
        let volumes = Volumes::default();
        let read = |meanwhile: Option<Box<dyn Fn()>>| {
            let bus = FakeBus { names: Some(vec![VLC.into()]), props: HashMap::from([(VLC.to_string(), props.clone())]), meanwhile };
            read_players(&bus, &mut Presence::new("mpris player"), &volumes).unwrap();
            volumes.of("mpris:vlc")
        };
        assert_eq!(read(None), Some(40));
        let asks = volumes.clone();
        assert_eq!(read(Some(Box::new(move || assert!(asks.turn("mpris:vlc", 90, |_| true))))), Some(90));
        assert_eq!(read(None), Some(40), "somebody turned it down since");
    }
}
