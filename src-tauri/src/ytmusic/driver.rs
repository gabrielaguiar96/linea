//! What the engine does with each thing that happens: an order from the player, a document of the page, one of its
//! answers, the passing of time. Pure: the webview and the player are the other side of [`Effect`] (`engine.rs`).
use linea_core::player::{PlayerCommand, PlayerReport};
use tauri::Url;

use super::place::{place, Bounds, Rect, Screen};
use super::reading::{Failure, Reader, Snapshot};

/// The page is read this often.
pub const READ_MS: u64 = 250;
/// How many reads in a row a page that worked may leave with no answer: 10 s.
const UNANSWERED: u32 = 40;
/// The same for one that is still opening: `NO_PLAYER_MS` of `reading.rs`.
const NOT_OPEN: u32 = 160;
/// A page this silent (1 s) may be asleep: with nothing playing out of sight, the system stops its process.
const QUIET: u32 = 4;
/// How long a silent page has to wake up, once it is needed (5 s): it is opened anew after that.
const WAKES: u32 = 20;
/// Two ticks this far apart: the computer slept in between, and the page with it.
const SLEPT_MS: u64 = 2_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An order for the page: any but `Show`, which is the window's.
    Command(PlayerCommand),
    /// Where Linea's screen keeps the video now; `None`: nowhere.
    Place(Option<Rect>),
    /// The page's window has another document, at this address.
    Document(Url),
    /// The page's process is gone.
    Ended,
    /// Somebody is about to ask for a song: the page opens now, with nobody waiting for it yet.
    Prepare,
    /// Linea's window is in view again.
    Seen,
    /// Every [`READ_MS`].
    Tick,
    /// What the page said to the `Effect::Read` of this `turn`; `None` when that was no snapshot.
    Answer { turn: u64, page: Option<Snapshot> },
}

/// What is true around the page as an event comes.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    /// A clock that never goes back.
    pub ms: u64,
    /// The computer's clock, which goes on while it sleeps: `ms` may not.
    pub wall_ms: u64,
    /// The song is wanted playing (`YouTubePlayer::plays`). When it is not, a page that is silent or gone is no failure.
    pub plays: bool,
    /// The player's stay that waits for the page (`YouTubePlayer::awaits`).
    pub awaits: Option<u64>,
    /// The scale of the window's monitor.
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Open the page in a new webview; the one before, if there is one, goes.
    Open,
    /// The page's webview goes now, and its sound with it.
    Close,
    /// Ask the page for a snapshot; its answer is this turn's.
    Read(u64),
    /// Tell the page, in its own words (`window.__linea`).
    Tell(String),
    /// Move the page there; `None` is out of sight.
    Move(Option<Bounds>),
    /// An address that is not the page's: the person's browser opens it.
    Browse(Url),
    Ready(u64),
    Report(PlayerReport),
    Reload(u64),
    Fail(Option<u64>, &'static str),
}

/// The page's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Never opened, or closed.
    None,
    /// Asked for, with no document of its own yet: what the last one said counts no more.
    Opening,
    /// It has a document of YouTube Music; `ready` once that one had a player.
    There { ready: bool },
}

pub struct Driver {
    origin: String,
    /// The corners the page gives its video, in its px (0: the system rounds the page itself).
    radius: u32,
    page: Page,
    reader: Reader,
    /// The last `load` told to the page, and when the read now on its way was asked for.
    load: Option<u64>,
    asked: Option<Option<u64>>,
    turn: u64,
    /// Ticks since the page last said anything.
    silent: u32,
    /// It was silent as something needed it: it wakes up soon, or another one opens.
    called: bool,
    ticked_ms: Option<u64>,
    last: Option<Snapshot>,
    rect: Option<Rect>,
    at: Option<Bounds>,
}

impl Driver {
    /// For the page of `origin` (`https://music.youtube.com`).
    pub fn new(origin: &str, radius: u32) -> Self {
        Driver { origin: origin.into(), radius, page: Page::None, reader: Reader::default(), load: None, asked: None, turn: 0, silent: 0, called: false, ticked_ms: None, last: None, rect: None, at: None }
    }

    pub fn on(&mut self, event: Event, now: Now) -> Vec<Effect> {
        let mut fx = Vec::new();
        match event {
            Event::Command(command) => {
                if matches!(command, PlayerCommand::Load { .. } | PlayerCommand::Play | PlayerCommand::Seek { .. }) {
                    self.needed(now, &mut fx);
                }
                self.command(command, &mut fx);
            }
            Event::Place(rect) => {
                self.rect = rect;
                if rect.is_some() {
                    self.needed(now, &mut fx);
                }
            }
            Event::Document(url) => self.document(url, &mut fx),
            Event::Ended => self.lost("ytmusic-crashed", now, &mut fx),
            Event::Prepare if self.page == Page::None => self.open(&mut fx),
            Event::Prepare | Event::Seen => self.needed(now, &mut fx),
            Event::Tick => self.tick(now, &mut fx),
            Event::Answer { turn, page } if turn == self.turn => self.answer(page, now, &mut fx),
            Event::Answer { .. } => {}
        }
        let at = match (&self.last, self.load) {
            (Some(page), Some(load)) => place(self.rect, now.scale, Screen { playing: true, sheet: false }, load, page),
            _ => None,
        };
        if at != self.at {
            self.at = at;
            // First: the cover is back in the video's place before the page is told of another song.
            fx.insert(0, Effect::Move(at));
        }
        fx
    }

    fn command(&mut self, command: PlayerCommand, fx: &mut Vec<Effect>) {
        let words = match command {
            PlayerCommand::Load { video_id, play, start_ms, load_id } => {
                self.load = Some(load_id);
                format!("load({}, {play}, {start_ms}, {load_id})", serde_json::Value::from(video_id))
            }
            PlayerCommand::Play => "play()".into(),
            PlayerCommand::Pause => "pause()".into(),
            PlayerCommand::Seek { position_ms } => format!("seek({position_ms})"),
            PlayerCommand::Stop => {
                self.load = None;
                "stop()".into()
            }
            PlayerCommand::Show => return,
        };
        fx.push(Effect::Tell(words));
    }

    /// The page's window goes only to YouTube Music. A page that worked and left it followed a link: that is the
    /// browser's, and the page opens anew. On its way in it may pass by Google's own (consent), and it waits there.
    fn document(&mut self, url: Url, fx: &mut Vec<Effect>) {
        let left = self.page == Page::There { ready: true };
        self.last = None;
        self.restart();
        if url.origin().ascii_serialization() == self.origin {
            self.page = Page::There { ready: false };
        } else if left && matches!(url.scheme(), "http" | "https") {
            fx.push(Effect::Browse(url));
            self.open(fx);
        } else {
            self.page = Page::Opening;
        }
    }

    fn open(&mut self, fx: &mut Vec<Effect>) {
        self.page = Page::Opening;
        self.restart();
        fx.push(Effect::Open);
    }

    /// Nothing asked before this is heard.
    fn restart(&mut self) {
        self.reader = Reader::default();
        self.turn += 1;
        self.asked = None;
        self.silent = 0;
        self.called = false;
    }

    /// Something is wanted of the page. One that sleeps is asked again, and is given a little time; one that went while
    /// nothing played opens again, and is given its song back once it has a player (`Reading::gone`).
    fn needed(&mut self, now: Now, fx: &mut Vec<Effect>) {
        match self.page {
            Page::None if self.load.is_some() => self.reopen(now, fx),
            Page::There { ready: true } if self.silent >= QUIET && !self.called => {
                self.turn += 1;
                self.asked = None;
                self.silent = QUIET;
                self.called = true;
            }
            _ => {}
        }
    }

    fn reopen(&mut self, now: Now, fx: &mut Vec<Effect>) {
        self.last = None;
        self.open(fx);
        // Said now: the song wanted playing is loading, for as long as the page takes to come.
        if let (true, Some(load)) = (now.plays, self.load) {
            fx.push(Effect::Reload(load));
        }
    }

    /// The page is gone, or as good as gone. That is a failure to who waits for it; with nothing wanted playing it is
    /// closed and nothing is said: the song stays where it is until the page is `needed`.
    fn lost(&mut self, reason: &'static str, now: Now, fx: &mut Vec<Effect>) {
        if now.plays || now.awaits.is_some() || self.load.is_none() {
            return self.fail(reason, true, now, fx);
        }
        self.page = Page::None;
        self.last = None;
        fx.push(Effect::Close);
        self.restart();
    }

    fn tick(&mut self, now: Now, fx: &mut Vec<Effect>) {
        if self.ticked_ms.replace(now.wall_ms).is_some_and(|before| now.wall_ms.saturating_sub(before) >= SLEPT_MS) {
            self.silent = self.silent.min(QUIET);
        }
        if self.page == Page::None {
            if now.awaits.is_some() {
                self.open(fx);
            }
            return;
        }
        self.silent = self.silent.saturating_add(1);
        if now.awaits.is_some() {
            self.needed(now, fx);
        }
        match self.page {
            Page::There { ready: true } if self.called && self.silent >= QUIET + WAKES => self.reopen(now, fx),
            Page::There { ready: true } if self.silent >= UNANSWERED && now.plays => self.lost("ytmusic-crashed", now, fx),
            Page::There { ready: false } if self.silent >= NOT_OPEN => self.lost(Failure::Changed.reason(), now, fx),
            Page::Opening if self.silent >= NOT_OPEN => self.lost(Failure::Offline.reason(), now, fx),
            Page::There { .. } if self.asked.is_none() => {
                self.turn += 1;
                self.asked = Some(self.load);
                fx.push(Effect::Read(self.turn));
            }
            _ => {}
        }
    }

    fn answer(&mut self, page: Option<Snapshot>, now: Now, fx: &mut Vec<Effect>) {
        let Some(asked) = self.asked.take() else { return };
        let Some(page) = page else { return };
        self.silent = 0;
        self.called = false;
        if page.ready {
            self.page = Page::There { ready: true };
            if !page.only {
                fx.push(Effect::Tell(format!("only(true, {})", self.radius)));
            }
            if let Some(session) = now.awaits {
                fx.push(Effect::Ready(session));
            }
        }
        let reading = self.reader.read(&page, asked, now.ms);
        fx.extend(reading.report.map(Effect::Report));
        let offline = !page.online;
        self.last = Some(page);
        if asked != self.load {
            return; // another song was asked for since: what is wrong was of the one before
        }
        if let Some(load) = reading.again {
            fx.push(Effect::Tell(format!("again({load})")));
        }
        if let (true, Some(load)) = (reading.gone, self.load.take_if(|_| reading.gone)) {
            fx.push(Effect::Reload(load));
        }
        if let Some(failure) = reading.failure {
            // A page that cannot be used as it is is opened anew; one that only lacks the network or a stream is not.
            let ready = self.page == Page::There { ready: true };
            let anew = !ready || failure == Failure::Changed && !offline;
            self.fail(failure.reason(), anew, now, fx);
        }
    }

    /// The player is told, when it waits for something of the page, and the page is silent until it is asked again. One to
    /// be opened `anew` is closed: it may hear nothing any more, and still sound.
    fn fail(&mut self, reason: &'static str, anew: bool, now: Now, fx: &mut Vec<Effect>) {
        let load = self.load.take();
        let told = load.is_some() || now.awaits.is_some();
        if anew {
            self.page = Page::None;
            self.last = None;
            fx.push(Effect::Close);
        } else if told {
            fx.push(Effect::Tell("stop()".into()));
        }
        if told {
            fx.push(Effect::Fail(load, reason));
        }
        self.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::tests::snapshot;
    use super::super::reading::{Again, Song};
    use super::*;

    const ORIGIN: &str = "https://music.youtube.com";
    const RECT: Rect = Rect { x: 20.0, y: 50.0, width: 480.0, height: 270.0 };

    struct Rig {
        driver: Driver,
        now: Now,
    }

    impl Rig {
        fn new() -> Self {
            Rig { driver: Driver::new(ORIGIN, 10), now: Now { ms: 0, wall_ms: 0, plays: false, awaits: None, scale: 1.0 } }
        }
        /// The page open and ready, with nothing asked of it.
        fn ready() -> Self {
            let mut rig = Rig::new();
            rig.now.awaits = Some(1);
            assert_eq!(rig.tick(), [Effect::Open]);
            assert_eq!(rig.document("https://music.youtube.com/"), []);
            assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
            rig.now.awaits = None;
            rig
        }
        /// Load 7 (`snapshot()`) playing in its place.
        fn playing() -> Self {
            let mut rig = Rig::ready();
            rig.on(Event::Place(Some(RECT)));
            rig.now.plays = true;
            rig.command(load(7));
            let fx = rig.reads(Some(snapshot()));
            assert!(matches!(&fx[..], [Effect::Move(Some(_)), Effect::Report(_)]), "{fx:?}");
            rig
        }
        /// The same, paused, and then silent for a long while: its process sleeps, or hangs.
        fn asleep() -> Self {
            let mut rig = Rig::playing();
            rig.now.plays = false;
            assert_eq!(rig.command(PlayerCommand::Pause), [tell("pause()")]);
            rig.turn();
            for _ in 0..10 * UNANSWERED {
                assert_eq!(rig.tick(), [], "nothing plays: its silence is no failure");
            }
            rig
        }
        fn on(&mut self, event: Event) -> Vec<Effect> {
            self.driver.on(event, self.now)
        }
        fn command(&mut self, command: PlayerCommand) -> Vec<Effect> {
            self.on(Event::Command(command))
        }
        fn document(&mut self, url: &str) -> Vec<Effect> {
            self.on(Event::Document(url.parse().unwrap()))
        }
        fn tick(&mut self) -> Vec<Effect> {
            self.now.ms += READ_MS;
            self.now.wall_ms += READ_MS;
            self.on(Event::Tick)
        }
        fn turn(&mut self) -> u64 {
            let fx = self.tick();
            let [Effect::Read(turn)] = fx[..] else { panic!("no read: {fx:?}") };
            turn
        }
        /// One read, and what comes of this answer.
        fn reads(&mut self, page: Option<Snapshot>) -> Vec<Effect> {
            let turn = self.turn();
            self.on(Event::Answer { turn, page })
        }
    }

    /// A ready page with no song.
    fn idle() -> Snapshot {
        Snapshot { song: None, ..snapshot() }
    }

    fn with(change: impl FnOnce(&mut Snapshot, &mut Song)) -> Option<Snapshot> {
        let mut page = snapshot();
        let mut song = page.song.take().unwrap();
        change(&mut page, &mut song);
        page.song = Some(song);
        Some(page)
    }

    fn load(load_id: u64) -> PlayerCommand {
        PlayerCommand::Load { video_id: "lineaplay01".into(), play: true, start_ms: 1_500, load_id }
    }

    fn tell(words: &str) -> Effect {
        Effect::Tell(words.into())
    }

    #[test]
    fn the_page_is_born_when_the_mode_waits_for_it_and_not_before() {
        let mut rig = Rig::new();
        assert_eq!(rig.tick(), []);
        rig.now.awaits = Some(3);
        assert_eq!(rig.tick(), [Effect::Open]);
        assert_eq!(rig.tick(), [], "once, and it is not read before it has a document");
        rig.document("https://music.youtube.com/");
        // Loading: nothing of it is ready, or its script is not there yet.
        assert_eq!(rig.reads(Some(Snapshot { ready: false, only: false, ..idle() })), []);
        assert_eq!(rig.reads(None), []);
        assert_eq!(rig.reads(Some(Snapshot { only: false, ..idle() })), [tell("only(true, 10)"), Effect::Ready(3)]);
    }

    #[test]
    fn another_stay_in_the_mode_finds_the_same_page_ready() {
        let mut rig = Rig::ready();
        assert_eq!(rig.reads(Some(idle())), [], "nobody waits");
        rig.now.awaits = Some(2);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(2)]);
    }

    #[test]
    fn the_players_orders_go_to_the_page_in_its_words() {
        let mut rig = Rig::ready();
        assert_eq!(rig.command(load(1)), [tell(r#"load("lineaplay01", true, 1500, 1)"#)]);
        assert_eq!(rig.command(PlayerCommand::Pause), [tell("pause()")]);
        assert_eq!(rig.command(PlayerCommand::Seek { position_ms: 30_000 }), [tell("seek(30000)")]);
        assert_eq!(rig.command(PlayerCommand::Play), [tell("play()")]);
        assert_eq!(rig.command(PlayerCommand::Stop), [tell("stop()")]);
        // The id is a string of JavaScript, whatever is in it.
        let odd = PlayerCommand::Load { video_id: "\"+alert(1)+\"".into(), play: false, start_ms: 0, load_id: 2 };
        assert_eq!(rig.command(odd), [tell(r#"load("\"+alert(1)+\"", false, 0, 2)"#)]);
    }

    #[test]
    fn the_video_is_seen_in_its_place_until_another_song_is_asked_for() {
        let mut rig = Rig::ready();
        rig.on(Event::Place(Some(RECT)));
        rig.command(load(7));
        let before = with(|_, song| song.frame = false);
        assert!(!rig.reads(before).iter().any(|e| matches!(e, Effect::Move(_))), "no frame yet: the cover shows");
        let there = Bounds { x: 20, y: 50, width: 480, height: 270 };
        assert_eq!(rig.reads(Some(snapshot()))[0], Effect::Move(Some(there)));
        // The screen moves it at once, with no reading.
        let moved = Rect { width: 640.0, height: 360.0, ..RECT };
        assert_eq!(rig.on(Event::Place(Some(moved))), [Effect::Move(Some(Bounds { width: 640, height: 360, ..there }))]);
        assert_eq!(rig.on(Event::Place(None)), [Effect::Move(None)]);
        rig.on(Event::Place(Some(RECT)));
        // Out of sight before the page hears of the next one.
        assert_eq!(rig.command(load(8)), [Effect::Move(None), tell(r#"load("lineaplay01", true, 1500, 8)"#)]);
        let mut rig = Rig::playing();
        assert_eq!(rig.command(PlayerCommand::Stop)[0], Effect::Move(None));
    }

    #[test]
    fn a_load_that_did_not_hold_is_asked_for_again() {
        let mut rig = Rig::playing();
        let again = with(|page, _| page.again = Some(Again::Replaced));
        assert!(rig.reads(again.clone()).contains(&tell("again(7)")));
        // Of the song before, nothing is asked again nor failed.
        let turn = rig.turn();
        rig.command(load(8));
        let fx = rig.on(Event::Answer { turn, page: again });
        assert!(matches!(fx[..], [Effect::Report(_)]), "{fx:?}");
    }

    #[test]
    fn a_page_the_system_opened_again_takes_the_song_from_where_it_was() {
        let mut rig = Rig::playing();
        assert_eq!(rig.document("https://music.youtube.com/"), [Effect::Move(None)], "the page as it draws itself is never seen");
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)]);
        assert_eq!(rig.reads(Some(idle())), [], "once");
    }

    #[test]
    fn an_answer_of_the_document_before_is_not_heard() {
        let mut rig = Rig::playing();
        let turn = rig.turn();
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.on(Event::Answer { turn, page: Some(snapshot()) }), []);
    }

    #[test]
    fn a_refusal_stops_the_song_and_keeps_the_page() {
        let mut rig = Rig::playing();
        let gave_up = with(|page, _| page.gave_up = Some(Again::Refused));
        let fx = rig.reads(gave_up);
        assert!(fx.ends_with(&[tell("stop()"), Effect::Fail(Some(7), "ytmusic-refused")]), "{fx:?}");
        // "Try again": the same page, at once.
        rig.now.awaits = Some(1);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
    }

    #[test]
    fn a_page_that_changed_is_opened_anew_for_the_next_try() {
        let mut rig = Rig::playing();
        let fx = rig.reads(with(|page, _| page.gave_up = Some(Again::Stopped)));
        assert!(fx.ends_with(&[Effect::Close, Effect::Fail(Some(7), "ytmusic-changed")]), "{fx:?}");
        assert_eq!(rig.tick(), [], "until somebody waits for it");
        rig.now.awaits = Some(1);
        assert_eq!(rig.tick(), [Effect::Open]);
    }

    #[test]
    fn a_page_that_stops_answering_is_dead() {
        let mut rig = Rig::playing();
        rig.turn();
        for _ in 2..UNANSWERED {
            assert_eq!(rig.tick(), [], "one read at a time");
        }
        assert_eq!(rig.tick(), [Effect::Move(None), Effect::Close, Effect::Fail(Some(7), "ytmusic-crashed")]);
        rig.now.awaits = Some(1);
        assert_eq!(rig.tick(), [Effect::Open]);
    }

    #[test]
    fn a_page_whose_process_ends_is_dead_at_once() {
        let mut rig = Rig::playing();
        assert_eq!(rig.on(Event::Ended), [Effect::Move(None), Effect::Close, Effect::Fail(Some(7), "ytmusic-crashed")]);
        assert_eq!(rig.tick(), [], "until somebody waits for it");
        rig.now.awaits = Some(1);
        assert_eq!(rig.tick(), [Effect::Open]);
        // With no song and nobody waiting it is no news to the player.
        let mut rig = Rig::ready();
        assert_eq!(rig.on(Event::Ended), [Effect::Close]);
    }

    #[test]
    fn a_page_asked_for_ahead_opens_once_and_fails_nobody() {
        let mut rig = Rig::new();
        assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
        assert_eq!(rig.on(Event::Prepare), []);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [], "nobody waits");
        assert_eq!(rig.on(Event::Prepare), []);
        rig.now.awaits = Some(1);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
        // One that does not open is closed, and tried again only when somebody asks.
        let mut rig = Rig::new();
        rig.on(Event::Prepare);
        let after: Vec<_> = (0..=NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close]);
        assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
    }

    #[test]
    fn a_page_that_never_opens_fails_and_says_why() {
        for (document, reason) in [(false, "ytmusic-offline"), (true, "ytmusic-changed")] {
            let mut rig = Rig::new();
            rig.now.awaits = Some(1);
            rig.tick();
            if document {
                rig.document("https://music.youtube.com/");
            }
            let failed = (0..=NOT_OPEN).find_map(|_| rig.tick().into_iter().find(|e| matches!(e, Effect::Fail(..))));
            assert_eq!(failed, Some(Effect::Fail(None, reason)));
        }
    }

    #[test]
    fn a_page_that_dies_with_nobody_waiting_fails_nothing_and_is_there_for_who_comes() {
        let mut rig = Rig::ready();
        rig.turn();
        for _ in 0..3 * UNANSWERED {
            assert_eq!(rig.tick(), []);
        }
        rig.now.awaits = Some(2);
        assert!(matches!(rig.tick()[..], [Effect::Read(_)]), "it may only sleep: it is asked again");
        let after: Vec<_> = (0..WAKES).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Open]);
    }

    #[test]
    fn a_page_that_sleeps_with_its_song_paused_wakes_up_when_it_is_needed() {
        type Wants = fn(&mut Rig) -> Vec<Effect>;
        let play: Wants = |rig| {
            rig.now.plays = true;
            rig.command(PlayerCommand::Play)
        };
        for (wants, says) in [
            (play, vec![tell("play()")]),
            (|rig| rig.command(PlayerCommand::Seek { position_ms: 9_000 }), vec![tell("seek(9000)")]),
            (|rig| rig.on(Event::Place(Some(RECT))), vec![]),
            (|rig| rig.on(Event::Seen), vec![]),
        ] as [(Wants, Vec<Effect>); 4] {
            let mut rig = Rig::asleep();
            assert_eq!(wants(&mut rig), says);
            let turn = rig.turn(); // asked again, whatever came of the last ask
            assert_eq!(rig.tick(), []);
            let fx = rig.on(Event::Answer { turn, page: Some(snapshot()) });
            assert!(matches!(fx[..], [Effect::Report(_)]), "{fx:?}");
            // Awake, it is as any other page.
            rig.now.plays = true;
            rig.turn();
            let failed: Vec<_> = (1..UNANSWERED).flat_map(|_| rig.tick()).collect();
            assert_eq!(failed, [Effect::Move(None), Effect::Close, Effect::Fail(Some(7), "ytmusic-crashed")]);
        }
    }

    #[test]
    fn a_page_that_does_not_wake_up_is_opened_again_with_its_song_and_nothing_is_said() {
        for plays in [true, false] {
            let mut rig = Rig::asleep();
            rig.now.plays = plays;
            rig.on(Event::Seen);
            rig.turn();
            let after: Vec<_> = (1..WAKES).flat_map(|_| rig.tick()).collect();
            // Wanted playing, the song is said to load at once.
            let expected = [Effect::Move(None), Effect::Open, Effect::Reload(7)];
            assert_eq!(after, expected[..if plays { 3 } else { 2 }]);
            rig.document("https://music.youtube.com/");
            assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)], "the song, once there is a player to take it");
        }
    }

    #[test]
    fn a_page_that_ends_with_its_song_paused_comes_back_when_it_is_needed() {
        let paused = || {
            let mut rig = Rig::playing();
            rig.now.plays = false;
            rig.command(PlayerCommand::Pause);
            assert_eq!(rig.on(Event::Ended), [Effect::Move(None), Effect::Close], "the song stays paused where it is");
            assert_eq!((0..10 * NOT_OPEN).flat_map(|_| rig.tick()).collect::<Vec<_>>(), []);
            rig
        };
        let mut rig = paused();
        assert_eq!(rig.on(Event::Place(None)), []);
        assert_eq!(rig.on(Event::Seen), [Effect::Open]);
        assert_eq!(rig.on(Event::Seen), [], "once");
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)]);
        // A play: loading from now on, and only if this one does not open either is it a failure.
        let mut rig = paused();
        rig.now.plays = true;
        assert_eq!(rig.command(PlayerCommand::Play), [Effect::Open, Effect::Reload(7), tell("play()")]);
        let after: Vec<_> = (0..NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close, Effect::Fail(Some(7), "ytmusic-offline")]);
        // One that does not open with nothing wanted playing goes as quietly, and the next need tries again.
        let mut rig = paused();
        rig.on(Event::Seen);
        assert_eq!((0..NOT_OPEN).flat_map(|_| rig.tick()).collect::<Vec<_>>(), [Effect::Close]);
        assert_eq!(rig.on(Event::Seen), [Effect::Open]);
        // Left for good, there is nothing to come back to.
        let mut rig = paused();
        rig.command(PlayerCommand::Stop);
        assert_eq!(rig.on(Event::Seen), []);
    }

    #[test]
    fn the_time_the_computer_sleeps_is_not_the_pages_silence() {
        let mut rig = Rig::playing();
        rig.turn();
        for _ in 0..10 {
            for _ in 0..UNANSWERED - QUIET - 2 {
                assert_eq!(rig.tick(), []);
            }
            rig.now.wall_ms += 3_600_000;
        }
        // Awake for good, and still silent: that is a failure.
        let after: Vec<_> = (0..UNANSWERED).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Move(None), Effect::Close, Effect::Fail(Some(7), "ytmusic-crashed")]);
    }

    #[test]
    fn a_link_out_of_youtube_music_is_the_browsers() {
        let mut rig = Rig::playing();
        let ad = "https://ads.example/offer";
        assert_eq!(rig.document(ad), [Effect::Move(None), Effect::Browse(ad.parse().unwrap()), Effect::Open]);
        assert_eq!(rig.tick(), []);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)]);
        // On its way in, a page of Google's is no link of the person's: no browser opens, again and again.
        let mut rig = Rig::new();
        rig.now.awaits = Some(1);
        rig.tick();
        assert_eq!(rig.document("https://consent.youtube.com/m"), []);
        assert_eq!(rig.document("https://music.youtube.com/"), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
    }
}
