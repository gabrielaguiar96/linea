// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/media/linux_mpris.rs (dbus_io) e linux_mpris_metadata.rs
//! The session bus talk. No session bus (a headless box) means no player, not an error.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use dbus::arg::{self, ArgType, RefArg, Variant};
use dbus::blocking::{Connection, Proxy};
use linea_core::playback::{NowPlaying, NowPlayingSource, PlaybackAction};

use super::{bus_name_for_source, now_playing_from_props, MprisPlayerProps, BUS_PREFIX};
use crate::latest::{now_ms, spawn_poller, Latest, PollerHandle};

const DBUS_TIMEOUT: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(250);
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";

type Props = HashMap<String, Variant<Box<dyn RefArg>>>;

/// Connect to the session bus at `address`, or the user's session bus when `None`.
fn connect(address: Option<&str>) -> Result<Connection, dbus::Error> {
    match address {
        None => Connection::new_session(),
        Some(address) => {
            let mut channel = dbus::channel::Channel::open_private(address)?;
            channel.register()?;
            Ok(Connection::from(channel))
        }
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

/// What the reader knows of the players it reads. The one rule of a player's presence: it is there
/// while the bus lists it (`ListNames`). A listed player whose `GetAll` gets no answer within
/// `DBUS_TIMEOUT` is still there, read as its last answer (its clock runs on from that answer): under
/// load, Chrome missed the 200 ms for seconds on end while it played (measured: the media e2e at load
/// 6–7 on the Linux test machine, each miss a blank the reader used to give up after
/// `EMPTY_GRACE_MS`, and the latency runs at load 26–53, a blank of about 44 s that restarted the
/// track's sync session). Logged once per change: a player that leaves the bus, and one on the bus
/// that does not answer (then back).
#[derive(Default)]
struct Watch {
    listed: std::collections::HashSet<String>,
    unanswered: std::collections::HashSet<String>,
    /// Each listed player's last answer, as a track (`None`: it answered with no track).
    last: HashMap<String, Option<NowPlaying>>,
}

impl Watch {
    fn listed(&mut self, names: &[String]) {
        for gone in self.listed.iter().filter(|name| !names.contains(name)) {
            tracing::info!(player = %gone, "mpris player left the bus");
        }
        self.listed = names.iter().cloned().collect();
        self.unanswered.retain(|name| names.contains(name));
        self.last.retain(|name, _| names.contains(name));
    }

    /// The track of the listed player `bus_name` after its `GetAll` (`outcome`), read at `read_at`:
    /// its answer, or without one its last answer.
    fn answered<E: std::fmt::Display>(&mut self, bus_name: &str, outcome: Result<MprisPlayerProps, E>, read_at: u64) -> Option<NowPlaying> {
        match outcome {
            Ok(props) => {
                if self.unanswered.remove(bus_name) {
                    tracing::info!(player = %bus_name, "mpris player answers again");
                }
                let track = now_playing_from_props(bus_name, &props, read_at);
                self.last.insert(bus_name.to_string(), track.clone());
                track
            }
            Err(error) => {
                if self.unanswered.insert(bus_name.to_string()) {
                    tracing::warn!(player = %bus_name, %error, "mpris player on the bus did not answer: read as its last answer");
                }
                self.last.get(bus_name).cloned().flatten()
            }
        }
    }
}

/// Every player on the bus, each stamped at the middle of its own call (`Position` is live).
fn read_players(conn: &Connection, watch: &mut Watch) -> Result<Vec<NowPlaying>, dbus::Error> {
    let mut players = Vec::new();
    let names = list_players(conn)?;
    watch.listed(&names);
    for bus_name in names {
        let before = now_ms();
        let outcome = get_all(&player(conn, &bus_name));
        let read_at = before + now_ms().saturating_sub(before) / 2;
        players.extend(watch.answered(&bus_name, outcome, read_at));
    }
    Ok(players)
}

/// One read for the poller: no bus is no player; a bus that breaks mid-run is an error, and the
/// next read reconnects.
fn read_once(conn: &mut Option<Connection>, address: Option<&str>, watch: &mut Watch) -> Result<Vec<NowPlaying>, String> {
    if conn.is_none() {
        *conn = connect(address).ok();
    }
    let Some(connection) = conn.as_ref() else { return Ok(Vec::new()) };
    read_players(connection, watch).map_err(|error| {
        *conn = None;
        error.to_string()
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

/// The Linux source: every 250 ms, read every MPRIS player and keep the one that owns the clock.
pub struct MprisSource {
    latest: Latest,
    _poller: PollerHandle,
}

impl MprisSource {
    pub fn start() -> Arc<Self> {
        let latest = Latest::default();
        let mut conn = None;
        let mut watch = Watch::default();
        let poller = spawn_poller("mpris", POLL, latest.clone(), move || read_once(&mut conn, None, &mut watch));
        Arc::new(Self { latest, _poller: poller })
    }
}

impl NowPlayingSource for MprisSource {
    fn name(&self) -> &'static str {
        "mpris"
    }

    fn current(&self) -> Option<NowPlaying> {
        self.latest.current()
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

    fn playing(title: &str, position_us: i64) -> MprisPlayerProps {
        MprisPlayerProps {
            playback_status: "Playing".into(),
            position_us: Some(position_us),
            title: Some(title.into()),
            artists: vec!["Artist".into()],
            length_us: Some(200_000_000),
            can_control: true,
            ..Default::default()
        }
    }

    /// A player the bus still lists but that misses its `GetAll` (Chrome under load) is still there,
    /// at its last answer, its clock running on: no blank, so nothing gives the track up. Only leaving
    /// the bus takes it away; an answer with no track is a blank (`Latest`'s grace).
    #[test]
    fn a_listed_player_that_does_not_answer_is_read_as_its_last_answer() {
        const CHROME: &str = "org.mpris.MediaPlayer2.chromium.instance1";
        let mut watch = Watch::default();
        let latest = Latest::with_own(crate::own::OwnIdentity::for_os(crate::own::Os::Linux, std::path::Path::new("/x/linea"), linea_core::player::OwnCell::default()));
        let names = vec![CHROME.to_string()];
        let read = |watch: &mut Watch, outcome: Result<MprisPlayerProps, &str>, at: u64| {
            watch.listed(&names);
            let players: Vec<NowPlaying> = watch.answered(CHROME, outcome, at).into_iter().collect();
            latest.update(Ok(players), at);
            latest.current_at(at)
        };
        let first = read(&mut watch, Ok(playing("Song", 10_000_000)), 1_000).expect("the track");
        // 44 s of missed answers, one read every 250 ms: the same track all along, its clock running.
        for k in 1..=176u64 {
            let at = 1_000 + k * 250;
            let held = read(&mut watch, Err("Did not receive a reply"), at).expect("never blank while listed");
            assert_eq!((held.title.as_str(), held.position_at_ms), ("Song", 1_000));
            assert_eq!(held.position_now(at), 10_000 + k * 250);
        }
        assert_eq!(read(&mut watch, Ok(playing("Song", 54_100_000)), 45_100).unwrap().position_ms, 54_100, "it answers again");
        assert_eq!(first.title, "Song");
        // An answer with no track is a blank, and a later miss keeps that blank.
        let blank = MprisPlayerProps { playback_status: "Playing".into(), ..Default::default() };
        assert!(watch.answered(CHROME, Ok::<_, &str>(blank), 45_350).is_none());
        assert!(watch.answered(CHROME, Err("Did not receive a reply"), 45_600).is_none());
        // Off the bus, it is gone: a miss after that is nothing.
        watch.answered(CHROME, Ok::<_, &str>(playing("Song", 0)), 45_850);
        watch.listed(&[]);
        assert!(watch.answered(CHROME, Err("Did not receive a reply"), 46_100).is_none());
    }

    #[test]
    fn no_session_bus_means_no_source() {
        let mut conn = None;
        assert_eq!(read_once(&mut conn, Some("unix:path=/nonexistent/linea-bus"), &mut Watch::default()), Ok(Vec::new()));
        assert!(conn.is_none());
    }
}
