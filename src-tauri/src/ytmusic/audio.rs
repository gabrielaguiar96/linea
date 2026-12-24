//! The page's audio, on its way to the sync (`linea_sync::page`, which has the contract): who listens to which song, what
//! is asked of the page (`audio.js`), what each piece it copied is worth, and when no more will come. No webview here: what
//! is to be said to the page is handed back ([`Say`]), and its answer comes with the number of its question.
//!
//! **One rule keeps the songs apart: an answer counts only for the question that waits for it** ([`Audio::heard`]). Another
//! load, another page, another listener, and nothing waits any more; and a question changes nothing in the page but what it
//! says was taken, so one whose answer is lost is asked again.
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use linea_sync::page::{PagePart, PARTS, PART_BYTES};
use serde::Deserialize;
use tokio::sync::mpsc;

/// How many ticks an answer is waited for (5 s) before it is asked for again.
const PATIENCE: u32 = 20;
/// How many answers in a row with the song sounding (5 s) say that it has no source here: what sounds came in one, so
/// the page plays it in a way that is not copied, and none will come.
const SOURCELESS: u32 = 20;

/// What the page answers to `audio(load, n, at, most, pieces)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heard {
    /// Why nothing can be copied of this song, if so: `"worker"` or `"protected"`.
    shut: Option<String>,
    /// The newest source of the song, if it has any yet.
    last: Option<Last>,
    parts: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Last {
    stream: u32,
    /// The page let go of some of it, and copies no more of it.
    over: bool,
}

/// What one `appendBuffer` was given, or a part of it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Piece {
    /// The `SourceBuffer`, counted in its document.
    stream: u32,
    mime: String,
    /// How many bytes of the stream came before these.
    at: u64,
    offset_ms: f64,
    mode: String,
    restart: bool,
    /// What the player named as these bytes were appended.
    now_id: String,
    now_ad: bool,
    /// In base64.
    bytes: String,
}

/// What a piece is to the stream it comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    /// Of a source older than one that was already heard.
    Late,
    /// The buffer was used again: the player names another video, or an ad, over what the stream was made for.
    Reused,
    /// Not WebM/Opus.
    Foreign,
    /// Its times are not the song's: the browser gives them as they come.
    Untimed,
    /// What came right before it is missing, or it cannot be read itself.
    Torn,
    /// The next one.
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Give,
    Skip,
    /// Nothing more of this stream is given.
    End,
}

/// The whole of it: a stream that was `over` stays so.
fn what(over: bool, is: Is) -> Do {
    match (is, over) {
        (Is::Late, _) | (_, true) => Do::Skip,
        (Is::Reused | Is::Foreign | Is::Untimed | Is::Torn, false) => Do::End,
        (Is::Next, false) => Do::Give,
    }
}

/// What to say to the page.
#[derive(Debug, PartialEq)]
pub enum Say {
    /// The question of this number: what comes back goes to [`Audio::heard`] with it.
    Ask(u64, String),
    /// Nothing comes back.
    Tell(String),
}

/// The source being read.
struct Source {
    stream: u32,
    /// Bytes of it that were given.
    given: u64,
    over: bool,
}

/// The song in the page, whoever listens to it, and the source it comes in.
#[derive(Default)]
pub struct Audio {
    /// The page was asked for this last: the number of the load, and its video.
    load: Option<(u64, String)>,
    /// The session that listens, and the video it listens to: it begins as soon as the player names its song, and a page
    /// that opens is asked for it only later.
    ear: Option<(String, mpsc::Sender<PagePart>)>,
    /// How many questions there were, and the one that waits for its answer, with for how many ticks.
    asks: u64,
    asked: Option<(u64, u32)>,
    source: Option<Source>,
    /// How many there have been: the number the session knows one by.
    streams: u32,
    /// How many answers had no source of the song while it sounded.
    sourceless: u32,
}

impl Audio {
    /// The page is asked for this load now, or for none. The same song asked for again goes on with whoever listens.
    pub fn plays(&mut self, load: Option<(u64, &str)>) {
        self.load = load.map(|(id, video)| (id, video.into()));
        self.another_page();
        if self.ear.as_ref().map(|(video, _)| video) != self.load.as_ref().map(|(_, video)| video) {
            self.ear = None; // its song is over
        }
    }

    /// The page has another document, or is gone: its sources, and what was asked of it.
    pub fn another_page(&mut self) {
        (self.asked, self.source, self.sourceless) = (None, None, 0);
    }

    /// A session listens to `video_id` from now on. Of a source that was given to another one, nothing more is worth giving.
    pub fn listen(&mut self, video_id: String, ear: mpsc::Sender<PagePart>) {
        if ear.is_closed() {
            return; // it left before it was heard of
        }
        self.asked = None;
        if let Some(source) = &mut self.source {
            source.over |= source.given > 0;
        }
        self.ear = Some((video_id, ear));
    }

    /// Time went by, with a page that can be asked: what to say to it.
    pub fn tick(&mut self) -> Option<Say> {
        let (listens_to, ear) = self.ear.as_ref()?;
        if ear.is_closed() {
            return self.leave();
        }
        let (load, _) = self.load.as_ref().filter(|(_, video)| video == listens_to)?;
        if let Some((_, ticks)) = self.asked.as_mut() {
            *ticks += 1;
            if *ticks < PATIENCE {
                return None;
            }
        }
        // There is room for what is asked for: nobody else gives.
        let room = ear.capacity().min(PARTS);
        if room == 0 {
            return None;
        }
        self.asks += 1;
        self.asked = Some((self.asks, 0));
        let (stream, at) = match &self.source {
            None => (0, "0".into()),
            Some(Source { stream, over: true, .. }) => (*stream, "null".into()),
            Some(Source { stream, given, .. }) => (*stream, given.to_string()),
        };
        Some(Say::Ask(self.asks, format!("audio({load}, {stream}, {at}, {PART_BYTES}, {room})")))
    }

    /// What came of the question `ask`; `None`: nothing that can be read, or the page has another load. `sounds`: the song
    /// is playing, and not an ad.
    pub fn heard(&mut self, ask: u64, heard: Option<Heard>, sounds: bool) -> Option<Say> {
        if self.asked.is_none_or(|(asked, _)| asked != ask) {
            return None;
        }
        self.asked = None;
        let heard = heard?;
        for piece in heard.parts {
            self.piece(piece);
        }
        // Paused, on its way or in an ad, nothing is known.
        match (&heard.last, sounds) {
            (Some(_), _) => self.sourceless = 0,
            (None, true) => self.sourceless += 1,
            (None, false) => {}
        }
        // Its newest source is over, or there is none, and no other to wait for: whoever listens would, for ever.
        let over = heard.last.is_some_and(|last| last.over || self.source.as_ref().is_some_and(|source| source.over && source.stream == last.stream));
        let none = self.sourceless >= SOURCELESS;
        if over || none || heard.shut.is_some() {
            tracing::info!(why = heard.shut.as_deref().unwrap_or(if none { "it plays with no source" } else { "its source is over" }), "the YouTube Music page gives no more of the song's audio");
            return self.leave();
        }
        None
    }

    fn piece(&mut self, piece: Piece) {
        let Some((listens_to, ear)) = &self.ear else { return };
        if self.source.as_ref().is_none_or(|source| source.stream < piece.stream) {
            tracing::info!(mime = piece.mime, mode = piece.mode, "the YouTube Music page's audio has a new source");
            self.source = Some(Source { stream: piece.stream, given: 0, over: false });
            self.streams += 1;
        }
        let Some(source) = &mut self.source else { return };
        let is = if piece.stream < source.stream {
            Is::Late
        } else if piece.now_ad || !piece.now_id.is_empty() && piece.now_id != *listens_to {
            Is::Reused
        } else if !(piece.mime.starts_with("audio/webm") && piece.mime.contains("opus")) {
            Is::Foreign
        } else if piece.mode != "segments" {
            Is::Untimed
        } else if piece.at != source.given {
            Is::Torn
        } else {
            Is::Next
        };
        let (is, bytes) = match what(source.over, is) {
            Do::Skip => return,
            Do::End => (is, None),
            Do::Give => (Is::Torn, STANDARD.decode(&piece.bytes).ok().filter(|bytes| bytes.len() <= PART_BYTES)),
        };
        let Some(bytes) = bytes else {
            tracing::info!(?is, "the YouTube Music page's audio: this source ends here");
            source.over = true;
            return;
        };
        source.given += bytes.len() as u64;
        // A session that left meanwhile is seen at the next tick.
        let _ = ear.try_send(PagePart { stream: self.streams, video_id: listens_to.clone(), ad: false, offset_ms: piece.offset_ms, restart: piece.restart, bytes });
    }

    /// Nobody listens any more. The page copies no more of a source that was given, even in part: nobody else can have it.
    fn leave(&mut self) -> Option<Say> {
        (self.ear, self.asked) = (None, None);
        let source = self.source.as_mut().filter(|source| source.given > 0 || source.over)?;
        source.over = true;
        let (load, _) = self.load.as_ref()?;
        Some(Say::Tell(format!("audio({load}, {}, null, 0, 0)", source.stream)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "lineaplay01";
    const NEXT: &str = "lineaplay02";

    fn piece(stream: u32, at: u64, bytes: &[u8]) -> Piece {
        Piece {
            stream,
            mime: r#"audio/webm; codecs="opus""#.into(),
            at,
            offset_ms: 0.0,
            mode: "segments".into(),
            restart: false,
            now_id: SONG.into(),
            now_ad: false,
            bytes: STANDARD.encode(bytes),
        }
    }
    fn heard(parts: Vec<Piece>) -> Heard {
        let last = parts.last().map(|piece| Last { stream: piece.stream, over: false });
        Heard { shut: None, last, parts }
    }

    /// The song that plays, with somebody who listens to it.
    struct Rig {
        audio: Audio,
        ear: mpsc::Receiver<PagePart>,
    }
    impl Rig {
        fn new() -> Self {
            let mut audio = Audio::default();
            audio.plays(Some((1, SONG)));
            let ear = listens(&mut audio, SONG);
            Self { audio, ear }
        }
        /// Asks, and is answered: what was said to the page after that, if anything.
        fn hears(&mut self, answer: Heard) -> Option<Say> {
            let (ask, _) = asked(self.audio.tick());
            self.audio.heard(ask, Some(answer), true)
        }
        fn given(&mut self) -> Vec<(u32, Vec<u8>)> {
            std::iter::from_fn(|| self.ear.try_recv().ok()).map(|part| (part.stream, part.bytes)).collect()
        }
        fn over(&mut self) -> bool {
            matches!(self.ear.try_recv(), Err(mpsc::error::TryRecvError::Disconnected))
        }
    }
    fn listens(audio: &mut Audio, video: &str) -> mpsc::Receiver<PagePart> {
        let (tx, rx) = mpsc::channel(PARTS);
        audio.listen(video.into(), tx);
        rx
    }
    fn asked(say: Option<Say>) -> (u64, String) {
        match say {
            Some(Say::Ask(ask, words)) => (ask, words),
            other => panic!("{other:?}"),
        }
    }
    fn told(words: &str) -> Option<Say> {
        Some(Say::Tell(words.into()))
    }

    /// The table, said again: a stream that ended gives nothing, whatever comes.
    #[test]
    fn what_each_piece_is_worth() {
        use Is::*;
        for (is, going) in [(Late, Do::Skip), (Reused, Do::End), (Foreign, Do::End), (Untimed, Do::End), (Torn, Do::End), (Next, Do::Give)] {
            assert_eq!((what(false, is), what(true, is)), (going, Do::Skip), "{is:?}");
        }
    }

    #[test]
    fn a_piece_is_given_as_it_came() {
        let mut rig = Rig::new();
        assert_eq!(rig.hears(heard(vec![Piece { offset_ms: 1500.0, restart: true, ..piece(4, 0, b"abc") }])), None);
        assert_eq!(rig.ear.try_recv().unwrap(), PagePart { stream: 1, video_id: SONG.into(), ad: false, offset_ms: 1500.0, restart: true, bytes: b"abc".to_vec() });
        rig.hears(heard(vec![piece(4, 3, b"d"), piece(4, 4, b"e")]));
        assert_eq!(rig.given(), [(1, b"d".to_vec()), (1, b"e".to_vec())]);
    }

    /// Each question says what was taken so far, for as much as there is room for.
    #[test]
    fn what_is_asked_of_the_page() {
        let mut rig = Rig::new();
        assert_eq!(asked(rig.audio.tick()), (1, "audio(1, 0, 0, 262144, 4)".into()));
        rig.audio.heard(1, Some(heard(vec![piece(3, 0, b"abc"), piece(3, 3, b"d")])), true);
        assert_eq!(asked(rig.audio.tick()), (2, "audio(1, 3, 4, 262144, 2)".into()));
        rig.audio.heard(2, Some(heard(vec![piece(3, 4, b"e"), piece(3, 5, b"f")])), true);
        assert_eq!(rig.audio.tick(), None, "no room");
        rig.given();
        assert_eq!(asked(rig.audio.tick()), (3, "audio(1, 3, 6, 262144, 4)".into()));
        rig.audio.heard(3, Some(Heard { last: Some(Last { stream: 4, over: false }), ..heard(vec![piece(3, 9, b"a hole")]) }), true);
        assert_eq!(asked(rig.audio.tick()).1, "audio(1, 3, null, 262144, 4)", "the page keeps no more of it, and the next one is waited for");
    }

    #[test]
    fn a_stream_that_cannot_be_given_whole_ends_and_the_next_one_is_given() {
        type Wrong = fn(Piece) -> Piece;
        let wrong: [(&str, Wrong); 8] = [
            ("another song in it", |p| Piece { now_id: NEXT.into(), ..p }),
            ("an ad in it", |p| Piece { now_ad: true, ..p }),
            ("an ad of another format in it", |p| Piece { now_ad: true, mime: "audio/mp4".into(), ..p }),
            ("another format", |p| Piece { mime: "audio/mp4".into(), ..p }),
            ("times of its own", |p| Piece { mode: "sequence".into(), ..p }),
            ("a hole", |p| Piece { at: p.at + 1, ..p }),
            ("no base64", |p| Piece { bytes: "?".into(), ..p }),
            ("too much", |p| Piece { bytes: STANDARD.encode(vec![0; PART_BYTES + 1]), ..p }),
        ];
        for (name, wrong) in wrong {
            let mut rig = Rig::new();
            rig.hears(heard(vec![piece(1, 0, b"ab")]));
            assert_eq!(rig.hears(heard(vec![wrong(piece(1, 2, b"c")), piece(1, 2, b"c"), piece(2, 0, b"e"), piece(1, 3, b"d")])), None, "{name}");
            assert_eq!(rig.given(), [(1, b"ab".to_vec()), (2, b"e".to_vec())], "{name}");
            // With no other, nothing more comes of the song: whoever listens is told, and so is the page.
            assert_eq!(rig.hears(heard(vec![wrong(piece(2, 1, b"f"))])), told("audio(1, 2, null, 0, 0)"), "{name}");
            assert!(rig.over(), "{name}");
            assert_eq!(rig.audio.tick(), None, "{name}");
        }
    }

    #[test]
    fn whoever_listens_is_told_when_no_more_will_come() {
        let nothing = |stream, over| Heard { last: Some(Last { stream, over }), ..heard(vec![]) };
        for (answer, over) in [
            (heard(vec![]), false),
            (nothing(1, false), false),
            (nothing(1, true), true), // the page let go of it: nobody took it in time
            (Heard { shut: Some("worker".into()), ..heard(vec![]) }, true),
            (Heard { shut: Some("protected".into()), ..nothing(1, false) }, true),
        ] {
            let mut rig = Rig::new();
            assert_eq!(rig.hears(answer.clone()), None);
            assert_eq!(rig.over(), over, "{answer:?}");
        }
        // Given to another one before, and all of it is there: none of it is for this one.
        let mut rig = Rig::new();
        rig.hears(heard(vec![piece(1, 0, b"a")]));
        rig.ear = listens(&mut rig.audio, SONG);
        assert_eq!(asked(rig.audio.tick()).1, "audio(1, 1, null, 262144, 4)");
        assert_eq!(rig.audio.heard(2, Some(nothing(2, false)), true), None);
        assert!(!rig.over(), "another one is on its way");
        rig.hears(nothing(1, true));
        assert!(rig.over());
    }

    /// Whoever listens × what the page is asked for next. A session begins as the player names its song: the page that has
    /// to open for it is asked for it only then, and a song that failed is asked for again.
    #[test]
    fn who_listens_is_done_only_when_its_own_song_goes() {
        for (before, then, over) in [
            (None, Some(SONG), false),
            (Some(NEXT), Some(SONG), false),
            (Some(SONG), Some(SONG), false),
            (Some(SONG), Some(NEXT), true),
            (Some(SONG), None, true),
            (None, Some(NEXT), true),
            (None, None, true),
        ] {
            let mut audio = Audio::default();
            if let Some(before) = before {
                audio.plays(Some((1, before)));
            }
            let ear = listens(&mut audio, SONG);
            let asks = |say: Option<Say>| say.is_some();
            assert_eq!(asks(audio.tick()), before == Some(SONG), "{before:?}: another song's is not asked for");
            audio.plays(then.map(|video| (2, video)));
            assert_eq!((ear.is_closed(), asks(audio.tick())), (over, !over), "{before:?} {then:?}");
        }
    }

    /// Whatever comes between a question and its answer, the answer does nothing: not to the song that came, nor to who listens
    /// to it, nor in the page.
    #[test]
    fn a_late_answer_does_nothing() {
        type Change = fn(&mut Rig);
        let changes: [(&str, Change); 7] = [
            ("another song", |rig| {
                rig.audio.plays(Some((2, NEXT)));
                rig.ear = listens(&mut rig.audio, NEXT);
            }),
            ("the same song, asked for again", |rig| rig.audio.plays(Some((2, SONG)))),
            ("there and back", |rig| {
                rig.audio.plays(Some((2, NEXT)));
                rig.audio.plays(Some((3, SONG)));
                rig.ear = listens(&mut rig.audio, SONG);
            }),
            ("another document", |rig| rig.audio.another_page()),
            ("another session", |rig| rig.ear = listens(&mut rig.audio, SONG)),
            ("a session after the one that left", |rig| {
                rig.ear.close();
                assert_eq!(rig.audio.tick(), None, "nothing was given: the page keeps it for the next one");
                rig.ear = listens(&mut rig.audio, SONG);
            }),
            ("too long a wait", |rig| {
                for _ in 1..PATIENCE {
                    assert_eq!(rig.audio.tick(), None);
                }
            }),
        ];
        let over = || Heard { last: Some(Last { stream: 1, over: true }), ..heard(vec![]) };
        for (name, change) in changes {
            for late in [heard(vec![piece(1, 0, b"old")]), Heard { shut: Some("protected".into()), ..heard(vec![]) }, over()] {
                let mut rig = Rig::new();
                let (ask, _) = asked(rig.audio.tick());
                change(&mut rig);
                // Before the next question, and after it.
                let (again, words) = if name == "too long a wait" { asked(rig.audio.tick()) } else {
                    assert_eq!(rig.audio.heard(ask, Some(late.clone()), true), None, "{name}");
                    asked(rig.audio.tick())
                };
                assert!(words.ends_with(", 0, 0, 262144, 4)"), "{name}: {words}");
                assert_eq!(rig.audio.heard(ask, Some(late.clone()), true), None, "{name}");
                assert_eq!((rig.given(), rig.over()), (vec![], false), "{name} {late:?}");
                let own = Piece { now_id: String::new(), ..piece(1, 0, b"new") };
                assert_eq!(rig.audio.heard(again, Some(heard(vec![own])), true), None, "{name}");
                assert_eq!(rig.given().len(), 1, "{name}");
            }
        }
    }

    #[test]
    fn a_song_that_plays_with_no_source_is_not_waited_for() {
        let none = || Heard { shut: None, last: None, parts: vec![] };
        let mut rig = Rig::new();
        let answers = |rig: &mut Rig, times: u32, sounds: bool| {
            for _ in 0..times {
                let (ask, _) = asked(rig.audio.tick());
                assert_eq!(rig.audio.heard(ask, Some(none()), sounds), None);
            }
        };
        // On its way, paused or in an ad, for as long as it takes.
        answers(&mut rig, 10 * SOURCELESS, false);
        answers(&mut rig, SOURCELESS - 1, true);
        // One that comes at last is heard, and it is not counted against the next song.
        rig.hears(heard(vec![piece(1, 0, b"a")]));
        assert_eq!(rig.given().len(), 1);
        let mut rig = Rig::new();
        answers(&mut rig, SOURCELESS - 1, true);
        rig.audio.plays(Some((2, SONG)));
        answers(&mut rig, SOURCELESS - 1, true);
        assert!(!rig.over());
        answers(&mut rig, 1, true);
        assert!(rig.over());
        assert_eq!(rig.audio.tick(), None);
    }

    #[test]
    fn a_session_that_left_is_let_go_of() {
        let mut rig = Rig::new();
        rig.hears(heard(vec![piece(5, 0, b"a")]));
        rig.ear.close();
        assert_eq!(rig.audio.tick(), told("audio(1, 5, null, 0, 0)"), "nobody else can have the rest of it");
        assert_eq!(rig.audio.tick(), None);
        // One that left before it was heard of is nobody.
        let (tx, rx) = mpsc::channel(PARTS);
        drop(rx);
        let mut rig = Rig::new();
        rig.audio.listen(NEXT.into(), tx);
        assert_eq!(asked(rig.audio.tick()).0, 1);
    }

    #[test]
    fn an_answer_that_cannot_be_read_is_asked_for_again() {
        let mut rig = Rig::new();
        let (ask, words) = asked(rig.audio.tick());
        assert_eq!(rig.audio.heard(ask, None, true), None);
        assert_eq!(asked(rig.audio.tick()), (ask + 1, words));
    }

    #[test]
    fn another_page_goes_on_with_the_same_song_under_higher_numbers() {
        let mut rig = Rig::new();
        rig.hears(heard(vec![piece(1, 0, b"a"), piece(3, 0, b"b")]));
        rig.audio.another_page();
        rig.audio.plays(Some((2, SONG)));
        rig.hears(heard(vec![piece(1, 0, b"c")]));
        assert_eq!(rig.given(), [(1, b"a".to_vec()), (2, b"b".to_vec()), (3, b"c".to_vec())]);
    }

    #[test]
    fn what_the_page_writes_is_what_is_read() {
        let written = r#"{"shut":null,"last":{"stream":1,"over":false},"parts":[{"mime":"audio/webm; codecs=\"opus\"","at":0,"offsetMs":0,"mode":"segments","restart":false,"nowId":"lineaplay01","nowAd":false,"stream":1,"bytes":"YQ=="}]}"#;
        assert_eq!(serde_json::from_str::<Heard>(written).unwrap(), heard(vec![piece(1, 0, b"a")]));
    }
}
