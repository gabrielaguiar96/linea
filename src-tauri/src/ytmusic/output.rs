//! Whether what the page plays comes out of the computer (Linux).
//!
//! **What goes wrong.** PipeWire's PulseAudio server (`pipewire-pulse`, 1.0.5 and every one before it) counts what a stream
//! has played in its main loop, told by its audio thread through a queue of 32 KB. With the main loop stopped for longer than
//! the queue holds (some 200 pieces of all that plays: 0.27 s with a quantum of 64, and half of it with another program heard
//! too; a disk or a memory with too much to do stops it as long), what does not fit is lost from the count for good. GStreamer's sink, WebKit's here, says at which sample of the stream each piece goes, by that count: every
//! piece goes from then on to where the server has already been. The page's clock runs, and nothing is heard, until the stream
//! is flushed or another one is made: pausing does neither, and a seek flushes it.
//!
//! **What is done.** The page cannot see it: its clock is right again, and the sound it decodes is there. So the server is
//! asked something every [`ASKED_EVERY`] while the page plays. One that answers late ([`LATE`]), or that went, is in
//! [`Rule::Doubt`], which costs nothing to a song that is heard: once it answers in time, what comes out of the page's own stream is listened to, for [`LISTENS`]. With not
//! one sample in it the page puts its song anew in the output, at the same place (`page.js`, `anew`), and is listened to again,
//! for as long as the stop took besides: GStreamer's clock ran on through the stop, never goes back, and holds the song still
//! until the stream comes to where it was (5.6 s after a stop of 6).
//!
//! So a silence of the song's own is nothing to it while the server answers in time. One that falls on a late answer, with not
//! one sample for all of [`LISTENS`], is put anew as a lost song would be, in the silence itself. A song that is paused, or that
//! the person silenced, is not listened to: its stream says so.
//!
//! **A server that goes** (it is updated, or started again) ends the page's media with an error, which no seek brings back; and
//! what the page makes while there is no server sounds nowhere, for good. So once another one answers, the page has [`ANOTHER`] to
//! have a stream of its own in it. With none it is given its song again, once, from where it was, playing or paused (`page.js`,
//! `renew`). One that was there and does not come back in [`MISSES`] looks is told to the person, as any song that does not play.
use std::collections::HashMap;
use std::io::{self, BufReader, Read};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use pulseaudio::protocol::{self, Command, CommandReply, Prop, ProtocolError};

use super::driver::Event;

const ASKED_EVERY: Duration = Duration::from_millis(50);
/// An answer takes under 1 ms. A question falls at most [`ASKED_EVERY`] into a stop, so none of 80 ms or more goes unseen: the
/// shortest that silences a song, with a quantum of 64 and three programs heard, is of 90.
const LATE: Duration = Duration::from_millis(30);
const LISTENS: Duration = Duration::from_millis(1_000);
/// How many times in a row the song is put anew in the output before it is left as it is: with a server that answers in
/// time, one is enough.
const TIMES: u32 = 3;
/// A server that went, or is not there, is looked for this often, and so is a stream that is to be heard.
const LOOKS_EVERY: Duration = Duration::from_secs(1);
/// How many times the server that went is looked for before the person is told: 15 s. One that is started again takes 1.
const MISSES: u32 = 15;
/// How long the page has to have a stream in a server that came in the place of another.
const ANOTHER: Duration = Duration::from_secs(1);
/// The same, once it was given its song again: that comes from the network.
const RENEWED: Duration = Duration::from_secs(10);
/// One that says nothing for this long is as good as gone.
const GONE: Duration = Duration::from_secs(60);

/// What is known of the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Nothing happened since the song was last heard.
    Fine,
    /// The server stopped for this long, and the song was not heard since: it was put anew this many times.
    Doubt { stopped: Duration, times: u32 },
    /// The server went, or there was none, and the page has no stream in another one since: was it given its song again?
    /// `missed`: how many times it was looked for in vain; of one that was never there nothing is told, as the computer may
    /// sound without it.
    Gone { renewed: bool, missed: Option<u32> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Happens {
    Answers(Duration),
    /// The server went.
    Goes,
    /// There is none.
    Missing,
    /// Whether the page has a stream, by the end of a [`Do::Look`].
    Has(bool),
    /// What came out of the page's stream.
    Heard(Heard),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heard {
    Something,
    Nothing,
    /// The page has no stream that is to be heard now: none, a paused one, or one that the person silenced.
    NotDue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Nothing,
    /// For as long as this, or until something is heard.
    Listen(Duration),
    /// Whether the page has a stream: for as long as this, or until it has.
    Look(Duration),
    /// The page puts its song anew in the output.
    Anew,
    /// The page is given its song again.
    Renew,
    /// The person is told that there is no sound.
    Tell,
    /// It did not help: the output is as it is.
    GiveUp,
}

impl Rule {
    fn on(&mut self, happens: Happens) -> Do {
        const DOUBT: Rule = Rule::Doubt { stopped: Duration::ZERO, times: 0 };
        let (next, what) = match (*self, happens) {
            (_, Happens::Goes) => (Rule::Gone { renewed: false, missed: Some(0) }, Do::Nothing),
            (Rule::Gone { missed: Some(missed), .. }, Happens::Missing) if missed + 1 < MISSES => (Rule::Gone { renewed: false, missed: Some(missed + 1) }, Do::Nothing),
            (Rule::Gone { missed: Some(_), .. }, Happens::Missing) => (Rule::Gone { renewed: false, missed: Some(0) }, Do::Tell),
            (_, Happens::Missing) => (Rule::Gone { renewed: false, missed: None }, Do::Nothing),
            (Rule::Gone { renewed, .. }, Happens::Answers(_)) => (*self, Do::Look(if renewed { RENEWED } else { ANOTHER })),
            (Rule::Gone { .. }, Happens::Has(true)) => (DOUBT, Do::Nothing),
            (Rule::Gone { renewed: false, missed }, Happens::Has(false)) => (Rule::Gone { renewed: true, missed }, Do::Renew),
            (Rule::Gone { renewed: true, .. }, Happens::Has(false)) => (Rule::Fine, Do::GiveUp),
            (Rule::Fine, Happens::Answers(after)) if after >= LATE => (Rule::Doubt { stopped: after, times: 0 }, Do::Nothing),
            (Rule::Doubt { stopped, .. }, Happens::Answers(after)) if after >= LATE => (Rule::Doubt { stopped: stopped.max(after), times: 0 }, Do::Nothing),
            (Rule::Doubt { times: 0, .. }, Happens::Answers(_)) => (*self, Do::Listen(LISTENS)),
            (Rule::Doubt { stopped, .. }, Happens::Answers(_)) => (*self, Do::Listen(LISTENS + stopped)),
            (Rule::Doubt { .. }, Happens::Heard(Heard::Something)) => (Rule::Fine, Do::Nothing),
            (Rule::Doubt { stopped, times }, Happens::Heard(Heard::Nothing)) if times < TIMES => (Rule::Doubt { stopped, times: times + 1 }, Do::Anew),
            (Rule::Doubt { .. }, Happens::Heard(Heard::Nothing)) => (Rule::Fine, Do::GiveUp),
            (Rule::Doubt { .. }, Happens::Heard(Heard::NotDue)) => (*self, Do::Nothing),
            // Of what was asked before the rest happened.
            (Rule::Fine, _) | (Rule::Gone { .. }, Happens::Heard(_)) | (Rule::Doubt { .. }, Happens::Has(_)) => (*self, Do::Nothing),
        };
        *self = next;
        what
    }
}

/// Says whether the page is to sound: with nothing to be heard, nobody asks nor listens. Dropped, never again.
pub struct Output {
    sounds: Sender<bool>,
    said: bool,
}

impl Output {
    /// `tell` hears of a song that does not come out ([`Event::Unheard`]), of one that went with its server ([`Event::Cut`]),
    /// and of a server that does not come back ([`Event::SoundGone`]).
    pub fn start(tell: impl Fn(Event) + Send + 'static) -> Output {
        let (sounds, heard) = std::sync::mpsc::channel();
        // A thread of its own: the server is waited for, and one that stopped answers nobody.
        let started = std::thread::Builder::new().name("linea-output".into()).spawn(move || watch(&heard, tell));
        if let Err(error) = started {
            tracing::warn!(%error, "nobody listens to the output");
        }
        Output { sounds, said: false }
    }

    pub fn sounds(&mut self, sounds: bool) {
        if std::mem::replace(&mut self.said, sounds) != sounds {
            let _ = self.sounds.send(sounds);
        }
    }
}

/// The turns of who listens, while the page is to sound.
struct Turns<'a> {
    heard: &'a Receiver<bool>,
    sounds: bool,
}

impl Turns<'_> {
    /// The next one, after this long, or whenever the page is to sound. `None`: the app goes.
    fn next(&mut self, after: Duration) -> Option<()> {
        let until = Instant::now() + after;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if !self.sounds {
                self.sounds = self.heard.recv().ok()?;
            } else if left.is_zero() {
                return Some(());
            } else {
                match self.heard.recv_timeout(left) {
                    Ok(sounds) => self.sounds = sounds,
                    Err(RecvTimeoutError::Timeout) => return Some(()),
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
            }
        }
    }
}

fn watch(heard: &Receiver<bool>, tell: impl Fn(Event)) {
    let mut turns = Turns { heard, sounds: false };
    let mut rule = Rule::Fine;
    let mut server: Option<Server> = None;
    let mut wait = Duration::ZERO;
    while turns.next(wait).is_some() {
        wait = ASKED_EVERY;
        let there = match &mut server {
            Some(there) => there,
            None => match Server::connect() {
                Ok(found) => server.insert(found),
                Err(error) => {
                    tracing::debug!(%error, "no sound server to listen to");
                    if rule.on(Happens::Missing) == Do::Tell {
                        tracing::warn!("the sound server does not come back");
                        tell(Event::SoundGone);
                    }
                    wait = LOOKS_EVERY;
                    continue;
                }
            },
        };
        let what = there.answers().and_then(|after| match rule.on(Happens::Answers(after)) {
            Do::Listen(until) => there.listens(until).map(|heard| {
                if heard == Heard::NotDue {
                    wait = LOOKS_EVERY;
                }
                rule.on(Happens::Heard(heard))
            }),
            Do::Look(until) => there.looks(until).map(|has| rule.on(Happens::Has(has))),
            other => Ok(other),
        });
        match what {
            Ok(Do::Nothing | Do::Listen(_) | Do::Look(_) | Do::Tell) => {}
            Ok(Do::Anew) => {
                tracing::warn!("the song plays and nothing comes out: it is put anew in the output");
                tell(Event::Unheard);
            }
            Ok(Do::Renew) => {
                tracing::warn!("the sound server went, and the song with it: the page is given it again");
                tell(Event::Cut);
            }
            Ok(Do::GiveUp) => tracing::warn!("the song still does not come out"),
            Err(error) => {
                tracing::info!(%error, "the sound server went");
                rule.on(Happens::Goes);
                server = None;
            }
        }
    }
}

type Said<T> = Result<T, ProtocolError>;

/// The sound server, by PulseAudio's own protocol: PipeWire's or PulseAudio itself.
struct Server {
    socket: BufReader<UnixStream>,
    version: u16,
    asked: u32,
}

impl Server {
    fn connect() -> Said<Server> {
        let path = pulseaudio::socket_path_from_env().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let socket = UnixStream::connect(path)?;
        socket.set_read_timeout(Some(GONE))?;
        let mut server = Server { socket: BufReader::new(socket), version: protocol::MAX_VERSION, asked: 0 };
        let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok()).unwrap_or_default();
        let auth: protocol::AuthReply = server.ask(&Command::Auth(protocol::AuthParams { version: protocol::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie }))?;
        server.version = auth.version.min(protocol::MAX_VERSION);
        let mut props = protocol::Props::new();
        props.set(Prop::ApplicationName, c"Linea");
        let _: protocol::SetClientNameReply = server.ask(&Command::SetClientName(props))?;
        Ok(server)
    }

    fn ask<R: CommandReply>(&mut self, command: &Command) -> Said<R> {
        self.asked += 1;
        protocol::write_command_message(self.socket.get_mut(), self.asked, command, self.version)?;
        let (_, reply) = protocol::read_reply_message(&mut self.socket, self.version)?;
        Ok(reply)
    }

    /// How long it takes to answer.
    fn answers(&mut self) -> Said<Duration> {
        let at = Instant::now();
        let _: protocol::StatInfo = self.ask(&Command::Stat)?;
        Ok(at.elapsed())
    }

    /// The page's streams, of those that pass.
    fn ours(&mut self, passes: impl Fn(&protocol::SinkInputInfo) -> bool) -> Said<Vec<protocol::SinkInputInfo>> {
        let mut streams: protocol::SinkInputInfoList = self.ask(&Command::GetSinkInputInfoList)?;
        streams.retain(passes);
        if !streams.is_empty() {
            let parents = parents();
            streams.retain(|stream| process_of(stream).is_some_and(|process| descends(process, std::process::id(), &parents)));
        }
        Ok(streams)
    }

    /// Listens to the stream of ours that is to be heard now.
    fn listens(&mut self, until: Duration) -> Said<Heard> {
        self.ours(is_due)?.iter().max_by_key(|stream| stream.index).map_or(Ok(Heard::NotDue), |stream| hears(stream.index, until))
    }

    /// Whether the page has a stream, paused or not, or comes to have one.
    fn looks(&mut self, until: Duration) -> Said<bool> {
        let since = Instant::now();
        loop {
            if !self.ours(|_| true)?.is_empty() {
                return Ok(true);
            }
            if since.elapsed() >= until {
                return Ok(false);
            }
            std::thread::sleep(ASKED_EVERY);
        }
    }
}

/// Whether the person is to hear it: neither they nor the page silenced it, or paused it.
fn is_due(stream: &protocol::SinkInputInfo) -> bool {
    !stream.corked && !stream.muted && stream.cvolume.channels().iter().any(|volume| volume.as_u32() > 0)
}

/// Listens to one stream, before it is mixed with any other's: on a connection of its own, which takes it away as it ends.
fn hears(stream: u32, until: Duration) -> Said<Heard> {
    let mut server = Server::connect()?;
    let asked: Said<protocol::CreateRecordStreamReply> = server.ask(&Command::CreateRecordStream(protocol::RecordStreamParams {
        sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::Float32Le, channels: 1, sample_rate: 8_000 },
        channel_map: protocol::ChannelMap::mono(),
        buffer_attr: protocol::stream::BufferAttr { max_length: u32::MAX, fragment_size: 3_200, ..Default::default() },
        flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
        direct_on_input_index: Some(stream),
        cvolume: Some(protocol::ChannelVolume::norm(1)),
        ..Default::default()
    }));
    match asked {
        // The stream went since the server named it.
        Err(ProtocolError::ServerError(_)) => return Ok(Heard::NotDue),
        other => other?,
    };
    server.socket.get_ref().set_read_timeout(Some(LISTENS))?;
    let since = Instant::now();
    while since.elapsed() < until {
        let part = match protocol::read_descriptor(&mut server.socket) {
            Ok(part) => part,
            // The stream went, or the server stopped again, as it was listened to.
            Err(ProtocolError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => return Ok(Heard::NotDue),
            Err(error) => return Err(error),
        };
        let mut bytes = vec![0; part.length as usize];
        server.socket.read_exact(&mut bytes)?;
        // Its own words come on no channel, between the pieces.
        if part.channel == u32::MAX {
            continue;
        }
        if has_sound(&bytes) {
            return Ok(Heard::Something);
        }
    }
    Ok(Heard::Nothing)
}

/// Any sample at all, in floats: at a low volume whole numbers would have none. A stream with nothing to play gives zeros alone.
fn has_sound(bytes: &[u8]) -> bool {
    bytes.as_chunks().0.iter().any(|sample| f32::from_le_bytes(*sample) != 0.0)
}

fn process_of(stream: &protocol::SinkInputInfo) -> Option<u32> {
    let said = stream.props.get(Prop::ApplicationProcessId)?;
    std::str::from_utf8(said).ok()?.trim_end_matches('\0').parse().ok()
}

/// The parent of each process there is.
fn parents() -> HashMap<u32, u32> {
    let Ok(all) = std::fs::read_dir("/proc") else { return HashMap::new() };
    all.flatten()
        .filter_map(|one| {
            let process: u32 = one.file_name().to_str()?.parse().ok()?;
            Some((process, parent_in(&std::fs::read_to_string(one.path().join("stat")).ok()?)?))
        })
        .collect()
}

/// Of `/proc/<pid>/stat`: the program's name, in brackets, may have anything in it.
fn parent_in(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn descends(process: u32, from: u32, parents: &HashMap<u32, u32>) -> bool {
    std::iter::successors(Some(process), |one| parents.get(one).copied().filter(|parent| parent != one)).take(parents.len() + 1).any(|one| one == from)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IN_TIME: Happens = Happens::Answers(Duration::from_millis(1));
    const NOTHING: Happens = Happens::Heard(Heard::Nothing);
    const SOMETHING: Happens = Happens::Heard(Heard::Something);
    const NOT_DUE: Happens = Happens::Heard(Heard::NotDue);

    const STOPS: Happens = Happens::Answers(LATE);
    const LISTEN: Do = Do::Listen(LISTENS);

    /// What comes of each thing that happens, from a rule that knows nothing yet.
    fn goes(all: &[Happens]) -> Vec<Do> {
        let mut rule = Rule::Fine;
        all.iter().map(|one| rule.on(*one)).collect()
    }

    #[test]
    fn a_server_that_answers_is_never_doubted() {
        assert_eq!(goes(&[IN_TIME; 100]), [Do::Nothing; 100], "whatever the song is, silent or not: nobody listens to it");
        assert_eq!(goes(&[Happens::Answers(LATE - Duration::from_millis(1)), IN_TIME]), [Do::Nothing, Do::Nothing]);
    }

    #[test]
    fn a_server_that_stopped_is_listened_to_once_it_answers_in_time() {
        for doubt in [STOPS, Happens::Answers(Duration::from_secs(6))] {
            assert_eq!(goes(&[doubt, Happens::Answers(LATE), IN_TIME, SOMETHING, IN_TIME]), [Do::Nothing, Do::Nothing, LISTEN, Do::Nothing, Do::Nothing], "{doubt:?}");
        }
    }

    #[test]
    fn a_song_that_does_not_come_out_is_put_anew_and_listened_to_again() {
        assert_eq!(goes(&[STOPS, IN_TIME, NOTHING, IN_TIME, SOMETHING, IN_TIME]), [Do::Nothing, LISTEN, Do::Anew, Do::Listen(LISTENS + LATE), Do::Nothing, Do::Nothing]);
    }

    #[test]
    fn it_is_put_anew_so_many_times_and_then_left_until_the_server_stops_again() {
        let mut rule = Rule::Doubt { stopped: Duration::ZERO, times: 0 };
        for _ in 0..TIMES {
            assert_eq!([rule.on(IN_TIME), rule.on(NOTHING)], [LISTEN, Do::Anew]);
        }
        assert_eq!([rule.on(IN_TIME), rule.on(NOTHING), rule.on(IN_TIME)], [LISTEN, Do::GiveUp, Do::Nothing]);
        rule.on(STOPS);
        assert_eq!([rule.on(IN_TIME), rule.on(NOTHING)], [LISTEN, Do::Anew]);
    }

    #[test]
    fn a_song_put_anew_has_as_long_as_the_stop_took_to_be_heard() {
        let long = Duration::from_secs(6);
        let all = [Happens::Answers(long), Happens::Answers(LATE), IN_TIME, NOTHING, IN_TIME, NOT_DUE, IN_TIME, SOMETHING];
        let after = Do::Listen(long + LISTENS);
        assert_eq!(goes(&all), [Do::Nothing, Do::Nothing, LISTEN, Do::Anew, after, Do::Nothing, after, Do::Nothing]);
        assert_eq!(goes(&[&all[..], &[STOPS, IN_TIME, NOTHING, IN_TIME]].concat())[8..], [Do::Nothing, LISTEN, Do::Anew, Do::Listen(LISTENS + LATE)], "the next stop is another one");
    }

    #[test]
    fn a_paused_or_silenced_song_is_not_put_anew_and_the_doubt_stays_until_it_is_due() {
        assert_eq!(goes(&[STOPS, IN_TIME, NOT_DUE, IN_TIME, NOT_DUE, IN_TIME, NOTHING]), [Do::Nothing, LISTEN, Do::Nothing, LISTEN, Do::Nothing, LISTEN, Do::Anew]);
    }

    #[test]
    fn with_another_server_the_page_is_given_its_song_again_once_when_it_has_no_stream_there() {
        let all = [Happens::Goes, Happens::Goes, STOPS, Happens::Has(false), IN_TIME, Happens::Has(true), IN_TIME, SOMETHING, IN_TIME];
        assert_eq!(goes(&all), [Do::Nothing, Do::Nothing, Do::Look(ANOTHER), Do::Renew, Do::Look(RENEWED), Do::Nothing, LISTEN, Do::Nothing, Do::Nothing]);
        assert_eq!(goes(&[Happens::Goes, IN_TIME, Happens::Has(true), IN_TIME, SOMETHING]), [Do::Nothing, Do::Look(ANOTHER), Do::Nothing, LISTEN, Do::Nothing], "it has one by itself");
        assert_eq!(goes(&[Happens::Goes, IN_TIME, Happens::Has(false), IN_TIME, Happens::Has(false), IN_TIME])[3..], [Do::Look(RENEWED), Do::GiveUp, Do::Nothing], "once, and no more");
        let again = [Happens::Goes, IN_TIME, Happens::Has(false), Happens::Goes, IN_TIME, Happens::Has(false)];
        assert_eq!(goes(&again)[3..], [Do::Nothing, Do::Look(ANOTHER), Do::Renew], "the next server that goes is another one");
        assert_eq!(goes(&[STOPS, Happens::Goes, IN_TIME]), [Do::Nothing, Do::Nothing, Do::Look(ANOTHER)]);
    }

    #[test]
    fn a_server_that_does_not_come_back_is_told_and_one_that_never_was_is_not() {
        let mut rule = Rule::Fine;
        rule.on(Happens::Goes);
        for _ in 0..3 {
            let missed: Vec<_> = (0..MISSES).map(|_| rule.on(Happens::Missing)).collect();
            assert_eq!(missed.iter().position(|what| *what == Do::Tell), Some(MISSES as usize - 1), "each time the song is tried again");
            assert_eq!(missed.iter().filter(|what| **what != Do::Nothing).count(), 1);
        }
        assert_eq!([rule.on(IN_TIME), rule.on(Happens::Has(false))], [Do::Look(ANOTHER), Do::Renew], "whenever it comes");
        let mut never = Rule::Fine;
        assert!((0..100).all(|_| never.on(Happens::Missing) == Do::Nothing));
        assert_eq!([never.on(IN_TIME), never.on(Happens::Has(false))], [Do::Look(ANOTHER), Do::Renew]);
    }

    #[test]
    fn a_stream_is_due_when_it_plays_and_nobody_silenced_it() {
        let plays = protocol::SinkInputInfo { cvolume: protocol::ChannelVolume::norm(2), ..Default::default() };
        assert!(is_due(&plays));
        for quiet in [
            protocol::SinkInputInfo { corked: true, ..plays.clone() },
            protocol::SinkInputInfo { muted: true, ..plays.clone() },
            protocol::SinkInputInfo { cvolume: protocol::ChannelVolume::muted(2), ..plays.clone() },
        ] {
            assert!(!is_due(&quiet), "{quiet:?}");
        }
    }

    #[test]
    fn the_faintest_sound_is_a_sound() {
        let bytes = |samples: &[f32]| samples.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<_>>();
        assert!(has_sound(&bytes(&[0.0, 1e-7])));
        assert!(!has_sound(&bytes(&[0.0, -0.0])) && !has_sound(&[]));
    }

    #[test]
    fn the_pages_stream_is_of_a_process_that_comes_from_ours() {
        let mut stream = protocol::SinkInputInfo::default();
        assert_eq!(process_of(&stream), None);
        stream.props.set(Prop::ApplicationProcessId, c"41");
        assert_eq!(process_of(&stream), Some(41));
        assert_eq!(parent_in("41 (a (b) c) S 7 41 41 0"), Some(7));
        assert_eq!(parent_in("41 (cut"), None);
        let parents = HashMap::from([(41, 7), (7, 3), (3, 1), (9, 1), (1, 0), (20, 21), (21, 20)]);
        assert!(descends(41, 3, &parents) && descends(7, 7, &parents));
        assert!(!descends(9, 3, &parents), "another program's");
        assert!(!descends(20, 3, &parents), "whatever the numbers say, it ends");
    }

    #[test]
    fn nobody_asks_while_nothing_is_to_sound() {
        let (say, heard) = std::sync::mpsc::channel();
        let mut turns = Turns { heard: &heard, sounds: false };
        say.send(true).unwrap();
        assert_eq!(turns.next(Duration::ZERO), Some(()));
        assert_eq!(turns.next(Duration::from_millis(1)), Some(()));
        for sounds in [false, true] {
            say.send(sounds).unwrap();
        }
        assert_eq!(turns.next(Duration::from_millis(1)), Some(()));
        say.send(false).unwrap();
        drop(say);
        assert_eq!(turns.next(Duration::from_millis(1)), None, "the app goes");
    }
}
