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

/// What the reader logs about the players it reads, once per change: a player that leaves the
/// bus, and one still on the bus that does not answer its `GetAll` (then back).
#[derive(Default)]
struct Watch {
    listed: std::collections::HashSet<String>,
    unanswered: std::collections::HashSet<String>,
}

impl Watch {
    fn listed(&mut self, names: &[String]) {
        for gone in self.listed.iter().filter(|name| !names.contains(name)) {
            tracing::warn!(player = %gone, "mpris player left the bus");
        }
        self.listed = names.iter().cloned().collect();
        self.unanswered.retain(|name| names.contains(name));
    }

    fn answered(&mut self, bus_name: &str, outcome: &Result<MprisPlayerProps, dbus::Error>) {
        match outcome {
            Err(error) if self.unanswered.insert(bus_name.to_string()) => {
                tracing::warn!(player = %bus_name, %error, "mpris player on the bus did not answer");
            }
            Ok(_) if self.unanswered.remove(bus_name) => tracing::warn!(player = %bus_name, "mpris player answers again"),
            _ => {}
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
        watch.answered(&bus_name, &outcome);
        let Ok(props) = outcome else { continue }; // the player just quit
        let read_at = before + now_ms().saturating_sub(before) / 2;
        players.extend(now_playing_from_props(&bus_name, &props, read_at));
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

    #[test]
    fn no_session_bus_means_no_source() {
        let mut conn = None;
        assert_eq!(read_once(&mut conn, Some("unix:path=/nonexistent/linea-bus"), &mut Watch::default()), Ok(Vec::new()));
        assert!(conn.is_none());
    }
}
