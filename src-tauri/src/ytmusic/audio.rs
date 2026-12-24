//! The page's audio, on its way to the sync (`linea_sync::page`, which has the contract): what each piece the page copied
//! (`audio.js`) is worth, and when no more will come. Pure: the page and the session are on the other side (`mod.rs`).
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use linea_sync::page::{PagePart, PARTS, PART_BYTES};
use serde::Deserialize;

/// What the page answers to `audio(most, pieces)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heard {
    /// When the document began, by the page: a later one has a later number.
    document: f64,
    /// Why nothing can be copied of this song, if so: `"worker"` or `"protected"`.
    shut: Option<String>,
    parts: Vec<Piece>,
}

/// What one `appendBuffer` was given, or as much of it as fits in a piece.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Piece {
    /// The `SourceBuffer`, counted in its document.
    stream: u32,
    /// The video the player named as the `SourceBuffer` was made.
    id: String,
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
    /// Of another video than the one listened to.
    Another,
    /// Not WebM/Opus: this song comes in no other way.
    Foreign,
    /// The buffer was used again: the player names another video, or an ad, over what the stream was made for.
    Reused,
    /// Its times are not the song's: the browser gives them as they come.
    Untimed,
    /// What came right before it is missing.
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
    /// Nor of this song.
    Close,
}

/// The whole of it: a stream that was `over` stays so.
fn what(over: bool, is: Is) -> Do {
    match (is, over) {
        (Is::Late | Is::Another, _) => Do::Skip,
        (Is::Foreign, _) => Do::Close,
        (_, true) => Do::Skip,
        (Is::Reused | Is::Untimed | Is::Torn, false) => Do::End,
        (Is::Next, false) => Do::Give,
    }
}

#[derive(Debug, PartialEq)]
pub enum Give {
    Part(PagePart),
    /// No more will come of this song.
    Close,
}

/// The song in the page, the one listened to, and the stream it comes in.
#[derive(Default)]
pub struct Audio {
    song: Option<String>,
    /// The song before it may still be in the page: a session begins as soon as the player names its song.
    listened: Option<String>,
    /// The newest source heard: its document and its number there.
    source: Option<(f64, u32)>,
    /// How many there have been: the number the session knows it by.
    streams: u32,
    /// Bytes of it that were given.
    given: u64,
    over: bool,
}

impl Audio {
    /// The page was asked for this song now, or for none: whether that is the end of what is listened to. It is not when
    /// the song before it only stops, or is asked for again.
    pub fn plays(&mut self, video_id: Option<&str>) -> bool {
        let before = std::mem::replace(&mut self.song, video_id.map(Into::into));
        self.listened.is_some() && self.listened != self.song && (self.listened == before || self.song.is_some() && self.song != before)
    }

    /// Somebody listens to `video_id` from now on. What another one was given is gone: of a stream already begun nothing
    /// more is worth giving.
    pub fn listen(&mut self, video_id: &str) {
        self.over |= self.given > 0;
        self.listened = Some(video_id.into());
    }

    /// What to ask of the page for a session that has `room` for so many pieces.
    pub fn ask(room: usize) -> Option<String> {
        (room > 0).then(|| format!("audio({PART_BYTES}, {})", room.min(PARTS)))
    }

    pub fn heard(&mut self, heard: Heard) -> Vec<Give> {
        let mut gives = Vec::new();
        for piece in heard.parts {
            let source = (heard.document, piece.stream);
            let late = self.source.is_some_and(|newest| source < newest);
            if !late && self.source != Some(source) {
                tracing::info!(mime = piece.mime, mode = piece.mode, "the YouTube Music page's audio has a new source");
                (self.source, self.given, self.over) = (Some(source), 0, false);
                self.streams += 1;
            }
            let is = if late {
                Is::Late
            } else if self.listened.as_ref() != Some(&piece.id) {
                Is::Another
            } else if !is_opus(&piece.mime) {
                Is::Foreign
            } else if piece.now_ad || !piece.now_id.is_empty() && piece.now_id != piece.id {
                Is::Reused
            } else if piece.mode != "segments" {
                Is::Untimed
            } else if piece.at != self.given {
                Is::Torn
            } else {
                Is::Next
            };
            let bytes = STANDARD.decode(&piece.bytes).ok().filter(|bytes| bytes.len() <= PART_BYTES);
            match (what(self.over, is), bytes) {
                (Do::Give, Some(bytes)) => {
                    self.given += bytes.len() as u64;
                    gives.push(Give::Part(PagePart { stream: self.streams, video_id: piece.id, ad: false, offset_ms: piece.offset_ms, restart: piece.restart, bytes }));
                }
                (Do::Skip, _) => {}
                (Do::Give | Do::End, _) => {
                    tracing::info!(?is, "the YouTube Music page's audio: this source ends here");
                    self.over = true;
                }
                (Do::Close, _) => {
                    gives.push(Give::Close);
                    return gives;
                }
            }
        }
        if let Some(why) = heard.shut {
            tracing::info!(why, "the YouTube Music page's audio cannot be heard");
            gives.push(Give::Close);
        }
        gives
    }
}

fn is_opus(mime: &str) -> bool {
    mime.starts_with("audio/webm") && mime.contains("opus")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "lineaplay01";

    fn piece(stream: u32, at: u64, bytes: &[u8]) -> Piece {
        Piece {
            stream,
            id: SONG.into(),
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
        Heard { document: 1.0, shut: None, parts }
    }
    /// Somebody listens to the song that plays.
    fn listening() -> Audio {
        let mut audio = Audio::default();
        assert!(!audio.plays(Some(SONG)));
        audio.listen(SONG);
        audio
    }
    /// What was given: the number of the stream and its bytes, or `None` for the end.
    fn given(gives: Vec<Give>) -> Vec<Option<(u32, Vec<u8>)>> {
        gives.into_iter().map(|give| if let Give::Part(part) = give { Some((part.stream, part.bytes)) } else { None }).collect()
    }
    fn hears(audio: &mut Audio, parts: Vec<Piece>) -> Vec<Option<(u32, Vec<u8>)>> {
        given(audio.heard(heard(parts)))
    }

    /// The table, said again: a stream that ended gives nothing, whatever comes.
    #[test]
    fn what_each_piece_is_worth() {
        use Is::*;
        for (is, going, over) in [
            (Late, Do::Skip, Do::Skip),
            (Another, Do::Skip, Do::Skip),
            (Foreign, Do::Close, Do::Close),
            (Reused, Do::End, Do::Skip),
            (Untimed, Do::End, Do::Skip),
            (Torn, Do::End, Do::Skip),
            (Next, Do::Give, Do::Skip),
        ] {
            assert_eq!((what(false, is), what(true, is)), (going, over), "{is:?}");
        }
    }

    #[test]
    fn a_piece_is_given_as_it_came() {
        let mut audio = listening();
        let came = Piece { offset_ms: 1500.0, restart: true, ..piece(4, 0, b"abc") };
        let part = PagePart { stream: 1, video_id: SONG.into(), ad: false, offset_ms: 1500.0, restart: true, bytes: b"abc".to_vec() };
        assert_eq!(audio.heard(heard(vec![came])), [Give::Part(part)]);
        assert_eq!(hears(&mut audio, vec![piece(4, 3, b"d"), piece(4, 4, b"e")]), [Some((1, b"d".to_vec())), Some((1, b"e".to_vec()))]);
    }

    #[test]
    fn a_stream_that_cannot_be_given_whole_ends_and_the_next_one_is_given() {
        type Wrong = fn(Piece) -> Piece;
        let wrong: [(&str, Wrong); 6] = [
            ("another song in it", |p| Piece { now_id: "lineaplay02".into(), ..p }),
            ("an ad in it", |p| Piece { now_ad: true, ..p }),
            ("times of its own", |p| Piece { mode: "sequence".into(), ..p }),
            ("a hole", |p| Piece { at: p.at + 1, ..p }),
            ("no base64", |p| Piece { bytes: "?".into(), ..p }),
            ("too much", |p| Piece { bytes: STANDARD.encode(vec![0; PART_BYTES + 1]), ..p }),
        ];
        for (name, wrong) in wrong {
            let mut audio = listening();
            assert_eq!(hears(&mut audio, vec![piece(1, 0, b"ab")]).len(), 1);
            assert_eq!(hears(&mut audio, vec![wrong(piece(1, 2, b"c")), piece(1, 2, b"c"), piece(1, 3, b"d")]), [], "{name}");
            assert_eq!(hears(&mut audio, vec![piece(2, 0, b"e"), piece(1, 4, b"f")]), [Some((2, b"e".to_vec()))], "{name}");
        }
    }

    #[test]
    fn a_player_that_says_nothing_yet_says_no_other_song() {
        assert_eq!(hears(&mut listening(), vec![Piece { now_id: String::new(), ..piece(1, 0, b"a") }]).len(), 1);
    }

    #[test]
    fn another_page_goes_on_with_the_same_song_under_higher_numbers() {
        let mut audio = listening();
        assert_eq!(hears(&mut audio, vec![piece(1, 0, b"a"), piece(3, 0, b"b")]), [Some((1, b"a".to_vec())), Some((2, b"b".to_vec()))]);
        let next = Heard { document: 2.0, ..heard(vec![piece(1, 0, b"c")]) };
        assert_eq!(given(audio.heard(next)), [Some((3, b"c".to_vec()))]);
        assert_eq!(hears(&mut audio, vec![piece(3, 1, b"d")]), [], "the page before");
    }

    /// A session begins as the player names its song, and the page is asked for it before, right after, or once it is open.
    #[test]
    fn who_listens_is_done_only_when_its_own_song_goes() {
        const NEXT: &str = "lineaplay02";
        for (before, then, over) in [
            (None, Some(SONG), false),
            (Some(NEXT), Some(SONG), false),
            (Some(NEXT), None, false),
            (Some(NEXT), Some(NEXT), false),
            (Some(SONG), Some(SONG), false),
            (Some(SONG), Some(NEXT), true),
            (Some(SONG), None, true),
            (None, None, false),
            (None, Some(NEXT), true),
        ] {
            let mut audio = Audio::default();
            assert!(!audio.plays(before), "nobody listens");
            audio.listen(SONG);
            assert_eq!(audio.plays(then), over, "{before:?}, then {then:?}");
        }
    }

    #[test]
    fn what_is_left_of_another_song_is_not_given() {
        let mut audio = listening();
        audio.listen("lineaplay02");
        assert_eq!(hears(&mut audio, vec![piece(1, 0, b"a")]), []);
    }

    #[test]
    fn who_listens_second_has_no_stream_without_its_start() {
        let mut audio = listening();
        assert_eq!(hears(&mut audio, vec![piece(1, 0, b"a")]).len(), 1);
        audio.listen(SONG);
        assert_eq!(hears(&mut audio, vec![piece(1, 1, b"b"), piece(2, 0, b"c")]), [Some((2, b"c".to_vec()))]);
        // One that nothing was given of yet is whole.
        let mut audio = listening();
        audio.listen(SONG);
        assert_eq!(hears(&mut audio, vec![piece(1, 0, b"a")]).len(), 1);
    }

    #[test]
    fn a_song_that_cannot_be_heard_is_said_at_once() {
        let mut audio = listening();
        let foreign = Piece { mime: r#"audio/mp4; codecs="mp4a.40.2""#.into(), ..piece(1, 0, b"a") };
        assert_eq!(hears(&mut audio, vec![foreign, piece(2, 0, b"b")]), [None]);
        for why in ["worker", "protected"] {
            assert_eq!(given(listening().heard(Heard { shut: Some(why.into()), ..heard(vec![]) })), [None], "{why}");
        }
    }

    #[test]
    fn no_more_is_asked_for_than_the_session_has_room_for() {
        assert_eq!(Audio::ask(0), None);
        assert_eq!(Audio::ask(1).as_deref(), Some("audio(262144, 1)"));
        assert_eq!(Audio::ask(PARTS + 5).as_deref(), Some("audio(262144, 4)"));
    }

    #[test]
    fn what_the_page_writes_is_what_is_read() {
        let written = r#"{"document":1766.5,"shut":null,"parts":[{"bytes":"YQ==","mime":"audio/webm; codecs=\"opus\"","at":0,"offsetMs":0,"mode":"segments","restart":false,"nowId":"lineaplay01","nowAd":false,"stream":1,"id":"lineaplay01"}]}"#;
        assert_eq!(serde_json::from_str::<Heard>(written).unwrap(), Heard { document: 1766.5, ..heard(vec![piece(1, 0, b"a")]) });
    }
}
