//! What the engine does with each thing that happens: an order from the player, a document of the page, one of its
//! answers, the passing of time. Pure: the webview and the player are the other side of [`Effect`] (`mod.rs`).
use linea_core::player::{PlayerCommand, PlayerReport, ReportedState, Wants};
use tauri::{PhysicalSize, Url};

use super::place::{bounds, is_under, place, Bounds, Kept, Rect};
use super::reading::{state, Failure, Key, Reader, Snapshot, Volume};

/// The page is read this often.
pub const READ_MS: u64 = 250;
/// How many reads in a row a page that worked may leave with no answer: 20 s. On a computer short of memory it was silent
/// for 6 s with its sound going on, which another page would cut; at 37 s the sound had stopped too.
const UNANSWERED: u32 = 80;
/// The same for one that is still opening: `NO_PLAYER_MS` of `reading.rs`.
const NOT_OPEN: u32 = 160;
/// A document at the page's address that answers this many reads in a row (3 s) with nothing of ours in it is not the
/// page's: the system has its own for "no network" (WebKitGTK, WebView2). WKWebView has none: the page stays `Opening`, and
/// for this long the system is asked whether anything is on its way ([`Event::NothingComes`]).
const NOT_OURS: u32 = 12;
/// A page this silent (1 s) may be asleep: with nothing playing out of sight, the system stops its process.
const QUIET: u32 = 4;
/// How long a silent page has to wake up, once it is needed (5 s): it is opened anew after that.
const WAKES: u32 = 20;
/// A clip this long in one place has that size: from one form to another its place passes by many.
const AT_REST_MS: u64 = 1_000;
/// Two ticks this far apart: the computer slept in between, and the page with it.
const SLEPT_MS: u64 = 2_000;
/// How many documents in a row the page may go through with no music in between: it comes up with one, and is given its
/// song back in three more.
const DOCUMENTS: u32 = 4;
/// A song that played for this long came back for good.
const PLAYED_MS: u64 = 5_000;
/// How long a song has played, and the same one has come next, before the page is told of that one: a person going from
/// song to song, or changing the queue, asks YouTube for none of the ones in between.
const AHEAD_MS: u64 = 1_000;
/// Around the end of a song the page is read this often: until its end is known here, nothing sounds.
pub const LOOK_MS: u64 = 40;
/// From this long before the end the song is expected at, more than two readings: the first may miss it.
const END_NEAR_MS: u64 = 700;
/// To this long after it: a song that stalls there is read as any other.
const END_LATE_MS: u64 = 2_000;

/// What is to come out of the computer (output.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToSound {
    Nothing,
    /// The song, or an ad, plays at the volume 0.
    Silence,
    Song,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An order for the page: any but `Show`, which is the window's.
    Command(PlayerCommand),
    /// Where Linea's screen keeps the video now; `None`: nowhere.
    Place(Option<Kept>),
    /// The scale of the window's monitor changed.
    Rescaled,
    /// The page's window has another document, at this address.
    Document(Url),
    /// The page has no document, and the system is bringing none: the load failed. Said at each tick it is so,
    /// and only macOS needs it said.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    NothingComes,
    /// The page's process is gone.
    Ended,
    /// What the page keeps changed under it, the account: it opens anew, with the song it had, or goes until it is wanted.
    Renewed,
    /// What the page keeps is about to go: it goes first, whoever wants it, and comes back when it is needed.
    Leaves,
    /// The page is needed with no song to ask for: one is about to be, or somebody waits for the page itself
    /// ([`Now::waited`]). Said once for each need: what becomes of the page from there on is only decided here.
    Prepare,
    /// The player started to wait for the page (`Wants::awaits`).
    Awaited,
    /// Linea's window is in view again.
    Seen,
    /// The page plays, and nothing of it comes out of the computer (output.rs).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Unheard,
    /// What the page played went with the sound server, and there is another one (output.rs).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Cut,
    /// The sound server went and did not come back (output.rs).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    SoundGone,
    /// Every [`READ_MS`], while the driver [`listens`](Driver::listens).
    Tick,
    /// Every [`LOOK_MS`], while the song [`ends`](Driver::ends): a read more, which counts for nothing else.
    Look,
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
    pub wants: Wants,
    /// Somebody waits for the page itself, whatever the player wants: the Home, a list, the account (`Engine::up`). They are
    /// told by [`Effect::Up`], or by the page closed: it did not come up.
    pub waited: bool,
    /// One of them waits by what the person pressed, and not by a screen that only opened (`Engine::up`).
    pub pressed: bool,
    /// The scale of the window's monitor.
    pub scale: f64,
}

/// The two webviews that share the clip's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Top {
    Linea,
    Page,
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
    /// This one goes over the other, where it is.
    Top(Top),
    /// Linea's page closes the place of the clip in its background, and what follows waits until it is painted: whatever leaves or
    /// moves under a page that is open there shows the desktop.
    Cover,
    /// Linea's page may open its background in the clip's place, and what follows waits until that is painted: it is over the clip, or
    /// is about to be.
    Through,
    /// The page is drawn with these corners from now on, where it does not round its video itself.
    Corners([u32; 4]),
    /// The size it has out of sight, from now on.
    Stays(PhysicalSize<u32>),
    /// An address that is not the page's: the person's browser opens it.
    Browse(Url),
    Ready(u64),
    /// Who waits for the page itself has it ([`Now::waited`]): whether somebody is signed in to it.
    Up(bool),
    Report(PlayerReport),
    Reload(u64),
    /// What the player was told had failed is over (`YouTubePlayer::go_on`).
    GoOn,
    /// YouTube asks for the person's consent first, on this page, and the one there was is closed. `opens`: they asked for
    /// what only it can give, so the question is put to them now (`Worker::consent`).
    Consent { page: Url, opens: bool },
    /// The page plays this loud, and nobody in Linea asked for it (`YouTubePlayer::sounds_at`).
    SoundsAt(u8),
    Fail(Option<u64>, &'static str),
    /// A key of Linea's window, pressed with the focus in the page.
    Key(Key),
}

/// Where the page is. Only the last three hear what is told to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Never opened, or closed.
    None,
    /// Asked for, with no document of its own yet.
    Opening,
    /// On a page of Google's about the account, which goes back by itself.
    Away,
    /// It has a document of YouTube Music, with no player in it yet.
    Rising,
    /// It has a player.
    Ready,
    /// It fell silent with nothing wanted playing: its process may only be stopped, and nothing is wrong.
    Asleep,
    /// It was asleep and something is wanted of it: it wakes up soon, or another one opens.
    Called,
}

/// What can happen to a page, as far as where it is changes what is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Happens {
    /// A `Load`, or a `Play` or a `Seek` of the song it was given.
    Wanted,
    /// Any other order: it is no reason to have a page.
    Told,
    /// Something else needs it: somebody waits for it, or its song is about to be looked at.
    Needed,
    /// Another document in its window: of YouTube Music, of Google's own on the way there, the question of consent, which
    /// waits for the person, or of anybody.
    Document(Of),
    /// Its process ended.
    Ended,
    /// It spoke, and has a player.
    Spoke,
    /// It has been silent for as long as [`silence`] lets it.
    Silent,
    /// What is at its address is not the page ([`NOT_OURS`]).
    Strange,
    /// It has to open anew, for no fault of its own.
    Renewed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Page,
    Google,
    Consent,
    Others,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Nothing,
    /// Open it, with the song it had.
    Open,
    /// Tell it the order.
    Tell,
    /// It is in this state now. (`Called`: it is asked again, whatever came of the last ask.)
    Now(Page),
    /// The same, and tell it the order: it hears it as it wakes up.
    CallAndTell,
    /// What it had went with its document: from here on it is a page coming up, in this state.
    Comes(Page),
    /// The same, if somebody wants it ([`Driver::wanted`]); if not, it goes.
    OpenIfWanted,
    /// It is no use until the person answers: the question is told of ([`Effect::Consent`]), and the page is lost.
    Asks,
    /// It followed a link out: that is the browser's, and the page opens anew. With nobody there, it only goes.
    Leaves,
    /// It is gone, or as good as gone ([`Driver::lost`]).
    Lose(&'static str),
    /// The same, but it had worked, or may by now: with somebody waiting, another one opens in its place, once.
    Replace(&'static str),
}

/// The whole of it: what is done when this happens to a page that is there. An order to a page with no player is only
/// remembered (`Driver::load`): as it gets one it is given what is wanted by then, from the player (`Effect::Reload`).
fn what(page: Page, happens: Happens) -> Do {
    use Happens::*;
    use Page::{Asleep, Away, Called, Opening, Ready, Rising};
    match (happens, page) {
        (Wanted | Needed, Page::None) => Do::Open,
        (Told | Document(_) | Ended | Spoke | Silent | Strange | Renewed, Page::None) => Do::Nothing,

        (Wanted | Told | Needed, Opening | Away | Rising) => Do::Nothing,
        (Wanted | Told, Ready | Called) | (Told, Asleep) => Do::Tell,
        (Wanted, Asleep) => Do::CallAndTell,
        (Needed, Asleep) => Do::Now(Called),
        (Needed, Ready | Called) => Do::Nothing,

        (Document(Of::Page), _) => Do::Comes(Rising),
        (Document(Of::Google), _) => Do::Comes(Away),
        // Nobody would see it where the page is, and it goes nowhere by itself.
        (Document(Of::Consent), _) => Do::Asks,
        // On its way in it may pass by anything.
        (Document(Of::Others), Opening | Away | Rising) => Do::Comes(Opening),
        (Document(Of::Others), Ready | Asleep | Called) => Do::Leaves,

        (Ended, _) => Do::Replace("ytmusic-crashed"),

        (Spoke, _) => Do::Now(Ready),

        (Silent, Opening) => Do::Lose("ytmusic-offline"),
        (Silent, Away | Rising) => Do::Lose("ytmusic-changed"),
        (Silent, Ready) => Do::Replace("ytmusic-crashed"),
        (Silent, Asleep) => Do::Nothing,
        (Silent, Called) => Do::OpenIfWanted,

        // The network may be back already: one more try, and then it is said.
        (Strange, Opening | Rising) => Do::Replace("ytmusic-offline"),
        (Renewed, _) => Do::OpenIfWanted,

        (Strange, Away | Ready | Asleep | Called) => Do::Nothing,
    }
}

/// Whether the page is asked for the audio it carries, at each tick. Of one that sleeps, or is only waking up, nothing is
/// asked twice; one on its way has none.
fn hears(page: Page) -> bool {
    match page {
        Page::Ready => true,
        Page::None | Page::Opening | Page::Away | Page::Rising | Page::Asleep | Page::Called => false,
    }
}

/// How many ticks a page may be silent; `None`: for ever.
fn silence(page: Page) -> Option<u32> {
    match page {
        Page::None | Page::Asleep => None,
        Page::Opening | Page::Away | Page::Rising => Some(NOT_OPEN),
        Page::Ready => Some(UNANSWERED),
        Page::Called => Some(WAKES),
    }
}

/// Google's own page that YouTube Music passes by, for the account, and that goes back to it by itself: nobody followed a
/// link to it. The one it was seen to use, and no other.
const GOOGLES: &str = "https://accounts.google.com";
/// Where YouTube asks for consent, of who has no account in the European Union, before it gives any page.
const CONSENT: &str = "https://consent.youtube.com";

/// Whether this is the question of consent, for the page of `origin`: the fake's is on another host, as YouTube's is.
fn is_consent(url: &Url, origin: &str) -> bool {
    let of = url.origin().ascii_serialization();
    #[cfg(feature = "control")]
    if origin.starts_with("http:") {
        return of == origin.replace("127.0.0.1", "localhost") && url.path() == "/consent";
    }
    let _ = origin;
    of == CONSENT
}

pub struct Driver {
    origin: String,
    /// The page rounds its video's corners itself; if not, it is drawn round ([`Effect::Corners`]).
    rounds: bool,
    /// Their radii, in its px, as the last place kept has them.
    corners: [u32; 4],
    page: Page,
    reader: Reader,
    /// The song wanted in the page: the last `Load`, whether it was told or not.
    load: Option<u64>,
    /// The `load` there was when the read now on its way was asked for.
    asked: Option<Option<u64>>,
    turn: u64,
    /// Ticks since the page last said anything.
    silent: u32,
    /// Reads in a row that a page coming up answered with nothing of ours.
    strange: u32,
    /// Its silence is no news: nothing was due of it ([`due`]) as it last spoke, or nobody has listened to it since, or its song failed.
    may_sleep: bool,
    ticked_ms: Option<u64>,
    last: Option<Snapshot>,
    kept: Option<Kept>,
    /// The song's picture is wanted: the last place kept was its clip's, and not longer ago than `gone` allows. Over a cover the page draws nothing but an ad,
    /// so the clip does not show there for the moment an ad's end takes to be read.
    clip: bool,
    at: Option<Bounds>,
    /// Linea's page is over it there ([`is_under`]). Never while it is out of sight: a page that opens is born over the
    /// others, and one told of a song is over them already when an ad comes first.
    under: bool,
    /// The clip's last place, or one no smaller while there was none. YouTube chooses the picture of a song by the size
    /// the page has as it is loaded, mostly out of sight, and hardly changes it afterwards: this is the one owner of it.
    clip_at: Rect,
    /// That, as it was last said ([`Effect::Stays`]).
    stays: Option<PhysicalSize<u32>>,
    /// The clip's place now, and since when.
    clip_now: Option<(Rect, u64)>,
    /// Since when no screen keeps a place for the page. The way from one form to another has such moments.
    gone: Option<u64>,
    /// The documents it has gone through since a song last played for good, or was last asked for.
    documents: u32,
    /// Since then it was already given one more chance on its own: another page for one that hung or died, or the same
    /// song again for one that never came.
    retried: bool,
    /// Its song failed with no network: once there is one, the song goes on.
    adrift: bool,
    playing_since: Option<u64>,
    /// When the song that plays comes to its end, by the last reading.
    ends_at: Option<u64>,
    /// The song that comes next, and since when.
    next: Option<(String, u64)>,
    /// The video of the last `Load`.
    song: String,
    /// The songs the page was told to have ready since that one came: each of them once, whatever became of it.
    told: Vec<String>,
    orders: u64,
    listens: bool,
}

/// Something is due of the page now: its song is to sound, or to be there, or the player waits for the page itself. Its
/// silence is a failure then, and a failure is told.
fn due(now: Now) -> bool {
    now.wants.plays || now.wants.loading || now.wants.awaits.is_some()
}

/// Somebody waits for the page now, the player or who wants the page itself.
fn awaited(now: Now) -> bool {
    due(now) || now.waited
}

impl Driver {
    /// For the page of `origin` (`https://music.youtube.com`), whose clip goes to no bigger a place than `first`, the first time.
    pub fn new(origin: &str, rounds: bool, first: Rect) -> Self {
        Driver {
            origin: origin.into(),
            rounds,
            corners: [super::RADIUS; 4],
            page: Page::None,
            reader: Reader::default(),
            load: None,
            asked: None,
            turn: 0,
            silent: 0,
            strange: 0,
            may_sleep: true,
            ticked_ms: None,
            last: None,
            kept: None,
            clip: true,
            at: None,
            under: false,
            clip_at: first,
            stays: None,
            clip_now: None,
            gone: None,
            documents: 0,
            retried: false,
            adrift: false,
            playing_since: None,
            ends_at: None,
            next: None,
            song: String::new(),
            told: Vec::new(),
            orders: 0,
            listens: false,
        }
    }

    /// Whether it wants its ticks: of a page nobody waits for, with no song in an open mode, there is nothing to know.
    pub fn listens(&self) -> bool {
        self.listens
    }

    /// Whether the page is on its way, with no document of its own yet.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn is_opening(&self) -> bool {
        self.page == Page::Opening
    }

    /// Whether the song's audio is asked for now.
    pub fn hears(&self) -> bool {
        hears(self.page)
    }

    /// Whether the song plays, by the last the page said, and not an ad.
    pub fn sounds(&self) -> bool {
        self.playing_since.is_some()
    }

    /// What of the page is to come out of the computer now: a song that ended, or that is not wanted playing, is nothing.
    pub fn to_sound(&self, now: Now) -> ToSound {
        let there = self.last.as_ref().and_then(|page| page.song.as_ref()).filter(|_| self.page == Page::Ready && self.load.is_some());
        match there {
            Some(song) if now.wants.plays && (song.ad || state(song.state) != ReportedState::Ended) => {
                if now.wants.volume == Some(0) {
                    ToSound::Silence
                } else {
                    ToSound::Song
                }
            }
            _ => ToSound::Nothing,
        }
    }

    /// Whether the page plays, the song or an ad, by the last it said.
    fn plays(&self) -> bool {
        self.page == Page::Ready && self.last.as_ref().and_then(|page| page.song.as_ref()).is_some_and(|song| state(song.state) == ReportedState::Playing)
    }

    /// Whether the song is at its end, or about to be.
    pub fn ends(&self, now_ms: u64) -> bool {
        self.ends_at.is_some_and(|at| now_ms + END_NEAR_MS >= at && now_ms < at + END_LATE_MS)
    }

    /// The page is told of `next`, the song that comes after the one that plays, to have it ready. That is a request to YouTube
    /// which the song's own load then does without, so it is made once: one refused is not asked for again until its turn.
    pub fn prepares(&mut self, next: Option<String>, now_ms: u64) -> Option<Effect> {
        if self.next.as_ref().map(|(id, _)| id) != next.as_ref() {
            self.next = next.map(|id| (id, now_ms));
        }
        let (next, since) = self.next.as_ref()?;
        if now_ms - self.playing_since?.max(*since) < AHEAD_MS || self.told.contains(next) {
            return None;
        }
        self.told.push(next.clone());
        Some(Effect::Tell(format!("prepare({})", serde_json::Value::from(next.as_str()))))
    }

    /// Whether somebody is signed in to the page that is there now.
    pub fn has_account(&self) -> bool {
        hears(self.page) && self.last.as_ref().is_some_and(|page| page.signed_in)
    }

    pub fn on(&mut self, event: Event, now: Now) -> Vec<Effect> {
        let mut fx = Vec::new();
        if matches!(event, Event::Tick | Event::Answer { .. }) {
            self.sleeps(now);
        }
        if std::mem::replace(&mut self.orders, now.wants.orders) != now.wants.orders {
            self.forgive();
        }
        if let Some((rect, _)) = self.clip_now.take_if(|(_, since)| now.ms.saturating_sub(*since) >= AT_REST_MS) {
            self.clip_at = rect;
        }
        // In the bar nobody sees the clip: it is as over a cover.
        if self.gone.take_if(|since| now.ms.saturating_sub(*since) >= AT_REST_MS).is_some() {
            self.wants_clip(false, &mut fx);
        }
        match event {
            Event::Command(command) => self.command(command, now, &mut fx),
            Event::Place(kept) => {
                self.kept = kept;
                self.clip_now = kept.filter(|kept| kept.clip && bounds(kept.rect, now.scale).is_some()).map(|kept| (kept.rect, now.ms));
                self.gone = kept.is_none().then_some(now.ms);
                if let Some(Kept { clip, corners, .. }) = kept {
                    let same = std::mem::replace(&mut self.corners, corners) == corners;
                    if !same && !self.rounds {
                        fx.push(Effect::Corners(corners));
                    }
                    if !self.wants_clip(clip, &mut fx) && !same && self.rounds && self.takes_words() {
                        fx.push(self.only());
                    }
                    if clip {
                        self.looked_at(now, &mut fx);
                    }
                }
            }
            Event::Rescaled => {}
            Event::Document(url) => {
                let of = if url.origin().ascii_serialization() == self.origin {
                    Of::Page
                } else if is_consent(&url, &self.origin) {
                    Of::Consent
                } else if url.origin().ascii_serialization() == GOOGLES {
                    Of::Google
                } else {
                    Of::Others
                };
                self.happens(Happens::Document(of), Some(&url), now, &mut fx);
            }
            Event::NothingComes if self.page == Page::Opening => self.is_strange(now, &mut fx),
            Event::NothingComes => {}
            Event::Ended => self.happens(Happens::Ended, None, now, &mut fx),
            Event::Renewed => self.happens(Happens::Renewed, None, now, &mut fx),
            Event::Leaves if self.page == Page::None => {}
            Event::Leaves => self.closes(&mut fx),
            Event::Prepare => {
                self.happens(Happens::Needed, None, now, &mut fx);
                if now.waited && self.page == Page::Ready {
                    self.asks(&mut fx); // a page that is there says so at once
                }
            }
            Event::Seen => self.looked_at(now, &mut fx),
            Event::Unheard if self.plays() && self.to_sound(now) != ToSound::Silence => fx.push(Effect::Tell("anew()".into())),
            Event::Unheard => {}
            // Paused too: it waits where it was. One on its way finds the server that is there.
            Event::Cut if self.page == Page::Ready && self.load.is_some() => fx.push(Effect::Tell("renew()".into())),
            Event::Cut => {}
            Event::SoundGone if self.to_sound(now) == ToSound::Song => self.fail("sound-gone", false, now, &mut fx),
            Event::SoundGone => {}
            Event::Awaited if now.wants.awaits.is_some() => self.happens(Happens::Needed, None, now, &mut fx),
            Event::Awaited => {}
            Event::Tick => self.tick(now, &mut fx),
            Event::Look if self.page == Page::Ready => self.asks(&mut fx),
            Event::Look => {}
            Event::Answer { turn, page } if turn == self.turn => self.answer(page, now, &mut fx),
            Event::Answer { .. } => {}
        }
        let (at, under) = match (&self.last, self.load) {
            (Some(page), Some(load)) => (place(self.kept, now.scale, load, page), is_under(self.kept, page)),
            _ => (None, false),
        };
        // First: the cover is back in the video's place before the page is told of another song.
        fx.splice(0..0, self.goes_to(at, under && at.is_some()));
        // Before that: out of sight is at this size, and so is the page that opens.
        let stays = bounds(self.clip_at, now.scale).map(|at| PhysicalSize::new(at.width, at.height));
        if let Some(size) = stays.filter(|_| stays != self.stays) {
            self.stays = stays;
            fx.insert(0, Effect::Stays(size));
        }
        self.listens = match self.page {
            Page::None | Page::Asleep => false,
            Page::Opening | Page::Away | Page::Rising | Page::Called => true,
            Page::Ready => self.wanted(now),
        };
        if !self.listens {
            // Nobody counts while nobody listens.
            self.silent = 0;
            self.may_sleep = true;
        }
        fx
    }

    /// The page's way from where it is to `at`, and under Linea's or over it. The desktop is never seen between the two: Linea's
    /// background is open only where the clip is, under it or still over it.
    fn goes_to(&mut self, at: Option<Bounds>, under: bool) -> Vec<Effect> {
        let stays = at.is_some() && self.at == at;
        let moves = (std::mem::replace(&mut self.at, at) != at).then_some(Effect::Move(at));
        let mut way = Vec::new();
        match (std::mem::replace(&mut self.under, under), under) {
            // In sight already, it covers all that opens: opened after, Linea's background would blink over the clip.
            (false, true) if stays => way.extend([Effect::Through, Effect::Top(Top::Linea)]),
            (false, true) => {
                way.push(Effect::Top(Top::Linea));
                way.extend(moves);
                way.push(Effect::Through);
            }
            // An ad: over all the rest at once, at the size it has.
            (true, false) if at.is_some() => {
                way.extend([Effect::Top(Top::Page), Effect::Cover]);
                way.extend(moves);
            }
            // Over the others only once it is gone, or every control would blink.
            (true, false) => {
                way.push(Effect::Cover);
                way.extend(moves);
                way.push(Effect::Top(Top::Page));
            }
            (false, false) | (true, true) => way.extend(moves),
        }
        way
    }

    /// Somebody wants the page now: it is waited for, or the mode is open on the song it has, or had until there was
    /// no network.
    fn wanted(&self, now: Now) -> bool {
        awaited(now) || (now.wants.shown && (self.load.is_some() || self.adrift))
    }

    /// The page's place is in view. Out of the mode nothing of it shows, and nothing opens.
    fn looked_at(&mut self, now: Now, fx: &mut Vec<Effect>) {
        if self.wanted(now) {
            self.happens(Happens::Needed, None, now, fx);
        }
    }

    fn command(&mut self, command: PlayerCommand, now: Now, fx: &mut Vec<Effect>) {
        let (words, wanted) = match command {
            PlayerCommand::Load { video_id, play, start_ms, load_id } => {
                (self.load, self.adrift) = (Some(load_id), false);
                self.ends_at = None;
                if self.song != video_id {
                    self.told.clear();
                    self.song.clone_from(&video_id);
                }
                (format!("load({}, {play}, {start_ms}, {load_id})", serde_json::Value::from(video_id)), true)
            }
            PlayerCommand::Play => ("play()".into(), self.load.is_some()),
            PlayerCommand::Seek { position_ms } => (format!("seek({position_ms})"), self.load.is_some()),
            PlayerCommand::Pause => ("pause()".into(), false),
            PlayerCommand::Stop => {
                (self.load, self.adrift) = (None, false);
                ("stop()".into(), false)
            }
            PlayerCommand::Volume { percent } => (format!("volume({percent})"), false),
            PlayerCommand::Fade { ms } => (format!("fade({ms})"), false),
            PlayerCommand::Show => return,
        };
        let is_load = words.starts_with("load(");
        match what(self.page, if wanted { Happens::Wanted } else { Happens::Told }) {
            Do::Tell => fx.push(Effect::Tell(words)),
            Do::CallAndTell => {
                self.call();
                fx.push(Effect::Tell(words));
            }
            // A `Load` is loading to the player already.
            Do::Open if is_load => self.open(fx),
            other => self.does(other, None, now, fx),
        }
    }

    fn happens(&mut self, happens: Happens, url: Option<&Url>, now: Now, fx: &mut Vec<Effect>) {
        self.does(what(self.page, happens), url, now, fx);
    }

    fn does(&mut self, what: Do, url: Option<&Url>, now: Now, fx: &mut Vec<Effect>) {
        match what {
            Do::Nothing | Do::Tell | Do::CallAndTell => {}
            Do::Now(Page::Called) => self.call(),
            Do::Now(page) => self.page = page,
            Do::Open => {
                self.goes(now, fx);
                self.open(fx);
            }
            Do::OpenIfWanted | Do::Leaves if !self.wanted(now) => self.closes(fx),
            Do::OpenIfWanted => self.does(Do::Open, url, now, fx),
            Do::Leaves => {
                self.goes(now, fx);
                fx.extend(url.filter(|url| matches!(url.scheme(), "http" | "https")).cloned().map(Effect::Browse));
                self.open(fx);
            }
            // From one door to the next: it is still on its way, for as long as it has been.
            Do::Comes(page @ (Page::Opening | Page::Away)) if matches!(self.page, Page::Opening | Page::Away) => self.page = page,
            Do::Comes(page) => {
                self.documents += u32::from(page == Page::Rising);
                // Given up, its song is not asked for again: the failure would be of the one before.
                if self.documents > DOCUMENTS {
                    return self.lost("ytmusic-crashed", now, fx);
                }
                self.goes(now, fx);
                self.restart(page);
            }
            Do::Asks => {
                fx.extend(url.cloned().map(|page| Effect::Consent { page, opens: now.wants.plays || now.pressed }));
                self.lost("ytmusic-consent", now, fx);
            }
            Do::Lose(reason) => self.lost(reason, now, fx),
            Do::Replace(reason) if self.retried || !awaited(now) => self.lost(reason, now, fx),
            Do::Replace(reason) => {
                tracing::warn!(reason, "the YouTube Music page is replaced");
                self.retried = true;
                self.goes(now, fx);
                self.open(fx);
            }
        }
    }

    /// The song goes with the document that had it. Said now, when it is wanted playing: it is loading, for as long as
    /// the page takes to come back, and its clock stops.
    fn goes(&mut self, now: Now, fx: &mut Vec<Effect>) {
        let had = !matches!(self.page, Page::Opening | Page::Away | Page::Rising);
        self.last = None;
        if let (true, true, Some(load)) = (had, now.wants.plays, self.load) {
            fx.push(Effect::Reload(load));
        }
    }

    fn open(&mut self, fx: &mut Vec<Effect>) {
        self.last = None;
        self.restart(Page::Opening);
        fx.push(Effect::Open);
    }

    /// Asked again, whatever came of the last ask, and given a little time.
    fn call(&mut self) {
        self.restart(Page::Called);
    }

    /// The page is in this state from now on: nothing asked before is heard.
    fn restart(&mut self, page: Page) {
        if page != Page::Called {
            self.reader = Reader::default();
        }
        self.page = page;
        self.turn += 1;
        self.asked = None;
        (self.silent, self.strange) = (0, 0);
        self.playing_since = None;
        self.ends_at = None;
        if !matches!(page, Page::Ready | Page::Called) {
            self.told.clear(); // what it had ready went with its document
        }
    }

    /// The page is gone, or as good as gone. That is a failure to who waits for it; with nothing due it is
    /// closed and nothing is said: the song stays where it is until the page is needed.
    fn lost(&mut self, reason: &'static str, now: Now, fx: &mut Vec<Effect>) {
        if due(now) || self.load.is_none() {
            return self.fail(reason, true, now, fx);
        }
        self.closes(fx);
    }

    /// What went wrong until now counts no more.
    fn forgive(&mut self) {
        (self.documents, self.retried) = (0, false);
    }

    fn closes(&mut self, fx: &mut Vec<Effect>) {
        (self.last, self.adrift) = (None, false);
        self.forgive();
        self.restart(Page::None);
        fx.push(Effect::Close);
    }

    /// The time the computer slept is nobody's: not the page's silence, nor its wait for the song, nor the song's playing.
    fn sleeps(&mut self, now: Now) {
        if self.ticked_ms.replace(now.wall_ms).is_some_and(|before| now.wall_ms.saturating_sub(before) >= SLEPT_MS) {
            self.silent = self.silent.min(QUIET);
            self.reader.slept();
            self.playing_since = self.playing_since.map(|_| now.ms);
        }
    }

    /// The page is asked for a snapshot, unless its last answer is still to come.
    fn asks(&mut self, fx: &mut Vec<Effect>) {
        if self.asked.is_none() {
            self.turn += 1;
            self.asked = Some(self.load);
            fx.push(Effect::Read(self.turn));
        }
    }

    fn tick(&mut self, now: Now, fx: &mut Vec<Effect>) {
        self.silent = self.silent.saturating_add(1);
        if self.silent == WAKES && self.page != Page::Called {
            tracing::info!(page = ?self.page, asked = self.asked.is_some(), "the YouTube Music page is silent for 5 s");
        }
        if self.page == Page::Ready && self.may_sleep && self.silent >= QUIET {
            self.page = Page::Asleep;
            if awaited(now) {
                self.happens(Happens::Needed, None, now, fx);
            }
        }
        if silence(self.page).is_some_and(|most| self.silent >= most) {
            return self.happens(Happens::Silent, None, now, fx);
        }
        if matches!(self.page, Page::Rising | Page::Ready | Page::Called) {
            self.asks(fx);
        }
    }

    /// Whether the clip is to be seen, said to the page when it changes: answers whether it was.
    fn wants_clip(&mut self, clip: bool, fx: &mut Vec<Effect>) -> bool {
        let says = clip != std::mem::replace(&mut self.clip, clip) && self.takes_words();
        if says {
            fx.push(self.only());
        }
        says
    }

    /// The page hears what is told to it.
    fn takes_words(&self) -> bool {
        matches!(self.page, Page::Ready | Page::Asleep | Page::Called)
    }

    fn only(&self) -> Effect {
        Effect::Tell(format!("only(true, {:?}, {})", if self.rounds { self.corners } else { [0; 4] }, self.clip))
    }

    /// One more tick with nothing of the page's at its address.
    fn is_strange(&mut self, now: Now, fx: &mut Vec<Effect>) {
        self.strange += 1;
        if self.strange >= NOT_OURS {
            self.happens(Happens::Strange, None, now, fx);
        }
    }

    fn answer(&mut self, page: Option<Snapshot>, now: Now, fx: &mut Vec<Effect>) {
        let Some(asked) = self.asked.take() else { return };
        let Some(mut page) = page else { return self.is_strange(now, fx) };
        fx.extend(std::mem::take(&mut page.keys).into_iter().map(Effect::Key));
        (self.silent, self.strange) = (0, 0);
        self.may_sleep = !due(now);
        if page.ready {
            self.happens(Happens::Spoke, None, now, fx);
            if !page.only {
                fx.push(self.only());
            }
            self.is_as_loud(page.volume, now, fx); // before it has a song to play
            if let Some(session) = now.wants.awaits {
                fx.push(Effect::Ready(session));
            }
            if now.waited {
                fx.push(Effect::Up(page.signed_in));
            }
            if page.online && std::mem::take(&mut self.adrift) {
                fx.push(Effect::GoOn);
            }
        }
        let reading = self.reader.read(&page, asked, now.ms);
        self.played(reading.report.as_ref(), now);
        self.ends_at = reading.report.as_ref().filter(|report| asked == self.load && report.state == ReportedState::Playing && !report.ad).and_then(|report| {
            let left_ms = report.duration_ms?.checked_sub(report.position_ms)?;
            Some(now.ms + left_ms * 1_000 / u64::from(report.rate_permille.unwrap_or(1_000)).max(1))
        });
        fx.extend(reading.report.map(Effect::Report));
        let (offline, has_player) = (!page.online, page.ready);
        self.last = Some(page);
        if asked != self.load {
            return; // another song was asked for since: what is wrong was of the one before
        }
        if let Some(load) = reading.again {
            tracing::info!(why = ?self.last.as_ref().and_then(|page| page.again), "the YouTube Music page is asked for the song again");
            fx.push(Effect::Tell(format!("again({load})")));
        }
        if let (true, Some(load)) = (reading.gone, self.load.take_if(|_| reading.gone)) {
            fx.push(Effect::Reload(load));
        }
        if let Some(failure) = reading.failure {
            // With a network it is the computer, or the way to YouTube, that is slow: the song is asked for once more.
            if let (Failure::Offline, false, Page::Ready, false, Some(load)) = (failure, offline, self.page, self.retried, self.load) {
                self.retried = true;
                self.restart(Page::Ready);
                return fx.push(Effect::Reload(load));
            }
            // A page that cannot be used as it is is opened anew; one that only lacks the network or a stream is not.
            let anew = self.page != Page::Ready || !has_player || failure == Failure::Changed && !offline;
            self.fail(failure.reason(), anew, now, fx);
            self.adrift = offline && !anew;
        }
    }

    /// The page is told how loud it plays until it says it knows: one that just came up, or one an order missed. What it
    /// says of the last it was told is Linea's; anything else, somebody changed there.
    fn is_as_loud(&self, page: Option<Volume>, now: Now, fx: &mut Vec<Effect>) {
        let Some(wanted) = now.wants.volume else { return };
        match page {
            Some(Volume { told, now }) if told == wanted && now == wanted => {}
            Some(Volume { told, now }) if told == wanted => fx.push(Effect::SoundsAt(now.min(100))),
            _ => fx.push(Effect::Tell(format!("volume({wanted})"))),
        }
    }

    /// A song that plays for a while is what the page's documents are for.
    fn played(&mut self, report: Option<&PlayerReport>, now: Now) {
        if !report.is_some_and(|report| report.state == ReportedState::Playing && !report.ad) {
            self.playing_since = None;
        } else if now.ms - *self.playing_since.get_or_insert(now.ms) >= PLAYED_MS {
            self.forgive();
        }
    }

    /// The player is told, when it waits for something of the page, and the page is silent until it is asked again. One to
    /// be opened `anew` is closed: it may hear nothing any more, and still sound.
    fn fail(&mut self, reason: &'static str, anew: bool, now: Now, fx: &mut Vec<Effect>) {
        // To who waits for the page, the song it had before is nothing.
        let load = self.load.take().filter(|_| now.wants.awaits.is_none());
        let told = load.is_some() || now.wants.awaits.is_some();
        if anew {
            self.closes(fx);
        } else {
            if told {
                fx.push(Effect::Tell("stop()".into()));
            }
            self.forgive();
            self.restart(self.page);
            // With its song stopped, the system may leave it for last at once: it is not one that hangs, to be closed, and the song with it.
            self.may_sleep = true;
        }
        if told {
            fx.push(Effect::Fail(load, reason));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::reading::tests::snapshot;
    use super::super::reading::{Again, Song};
    use super::*;

    const ORIGIN: &str = "https://music.youtube.com";
    const RECT: Rect = Rect { x: 20.0, y: 50.0, width: 480.0, height: 270.0 };
    const CLIP: Kept = Kept { rect: RECT, clip: true, over: false, corners: [10; 4] };
    /// The same, with Linea's controls over it.
    const UNDER: Kept = Kept { over: true, ..CLIP };
    const COVER: Kept = Kept { rect: RECT, clip: false, over: false, corners: [10; 4] };

    struct Rig {
        driver: Driver,
        now: Now,
    }

    impl Rig {
        fn new() -> Self {
            let mut rig = Rig { driver: Driver::new(ORIGIN, true, RECT), now: Now { ms: 0, wall_ms: 0, wants: Wants { shown: true, ..Wants::default() }, waited: false, pressed: false, scale: 1.0 } };
            assert_eq!(rig.on(Event::Rescaled), [Effect::Stays(PhysicalSize::new(480, 270))]);
            rig
        }
        /// The page open and ready, with nothing asked of it.
        fn ready() -> Self {
            let mut rig = Rig::new();
            assert_eq!(rig.awaited(1), [Effect::Open]);
            assert_eq!(rig.document("https://music.youtube.com/"), []);
            assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
            rig.now.wants.awaits = None;
            assert_eq!(rig.reads(Some(idle())), []);
            rig
        }
        /// Load 7 (`snapshot()`) playing in its place.
        fn playing() -> Self {
            let mut rig = Rig::ready();
            rig.on(Event::Place(Some(CLIP)));
            rig.now.wants.plays = true;
            rig.command(load(7));
            let fx = rig.reads(Some(snapshot()));
            assert!(matches!(&fx[..], [Effect::Move(Some(_)), Effect::Report(_)]), "{fx:?}");
            rig
        }
        /// The same, paused, and then silent for a long while: its process sleeps, or hangs.
        fn asleep() -> Self {
            let mut rig = Rig::playing();
            rig.now.wants.plays = false;
            assert_eq!(rig.command(PlayerCommand::Pause), [tell("pause()")]);
            assert!(matches!(rig.reads(Some(snapshot()))[..], [Effect::Report(_)]));
            rig.turn();
            for _ in 0..10 * UNANSWERED {
                assert_eq!(rig.tick(), [], "nothing plays: its silence is no failure");
            }
            assert!(!rig.driver.listens());
            rig
        }
        fn on(&mut self, event: Event) -> Vec<Effect> {
            self.driver.on(event, self.now)
        }
        /// The player waits for the page from now on.
        fn awaited(&mut self, session: u64) -> Vec<Effect> {
            self.now.wants.awaits = Some(session);
            self.on(Event::Awaited)
        }
        fn command(&mut self, command: PlayerCommand) -> Vec<Effect> {
            self.on(Event::Command(command))
        }
        fn document(&mut self, url: &str) -> Vec<Effect> {
            self.on(Event::Document(url.parse().unwrap()))
        }
        /// The worker's: none comes to a driver that does not listen.
        fn tick(&mut self) -> Vec<Effect> {
            self.now.ms += READ_MS;
            self.now.wall_ms += READ_MS;
            if self.driver.listens() { self.on(Event::Tick) } else { vec![] }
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

    /// Load 7 playing under Linea's controls.
    fn under() -> Rig {
        let mut rig = Rig::playing();
        assert_eq!(rig.on(Event::Place(Some(UNDER))), [Effect::Through, Effect::Top(Top::Linea)], "it stays where it is");
        rig
    }

    const THERE: Bounds = Bounds { x: 20, y: 50, width: 480, height: 270 };
    /// The page under Linea's leaves the screen.
    const LEAVES: [Effect; 3] = [Effect::Cover, Effect::Move(None), Effect::Top(Top::Page)];

    #[test]
    fn a_clip_with_controls_over_it_comes_under_lineas_page_which_opens_last() {
        let mut rig = Rig::ready();
        rig.on(Event::Place(Some(UNDER)));
        rig.now.wants.plays = true;
        assert_eq!(rig.command(load(7)), [tell(r#"load("lineaplay01", true, 1500, 7)"#)], "over the others, where a page is born");
        assert!(!rig.reads(with(|_, song| song.frame = false)).iter().any(|e| matches!(e, Effect::Top(_) | Effect::Through)), "no frame yet");
        assert_eq!(rig.reads(Some(snapshot()))[..3], [Effect::Top(Top::Linea), Effect::Move(Some(THERE)), Effect::Through]);
        let moved = Kept { rect: Rect { width: 640.0, height: 360.0, ..RECT }, ..UNDER };
        assert_eq!(rig.on(Event::Place(Some(moved))), [Effect::Move(Some(Bounds { width: 640, height: 360, ..THERE }))], "who is over whom is said once");
    }

    #[test]
    fn an_ad_is_over_everything_at_once_and_moves_only_once_lineas_background_is_back() {
        let mut rig = under();
        let ad = rig.reads(with(|_, song| song.ad = true));
        assert!(matches!(&ad[..], [Effect::Top(Top::Page), Effect::Cover, Effect::Report(_)]), "before the screen is told of it: {ad:?}");
        // The window makes room for it, and takes it back once it is over: the page stays over it until the screen has controls there.
        let room = Kept { rect: Rect { y: 98.0, ..RECT }, ..CLIP };
        assert_eq!(rig.on(Event::Place(Some(room))), [Effect::Move(Some(Bounds { y: 98, ..THERE }))]);
        assert!(!rig.reads(Some(snapshot())).iter().any(|e| matches!(e, Effect::Top(_) | Effect::Move(_))));
        assert_eq!(rig.on(Event::Place(Some(CLIP))), [Effect::Move(Some(THERE))]);
        assert_eq!(rig.on(Event::Place(Some(UNDER))), [Effect::Through, Effect::Top(Top::Linea)]);
    }

    #[test]
    fn an_ad_before_a_song_was_never_under_anything() {
        let mut rig = under();
        let mut fx = LEAVES.to_vec();
        fx.push(tell(r#"load("lineaplay01", true, 1500, 8)"#));
        assert_eq!(rig.command(load(8)), fx, "over the others before the page is told of the song");
        let ad = rig.reads(with(|_, song| (song.load_id, song.ad, song.frame) = (8, true, false)));
        assert_eq!(ad[0], Effect::Move(Some(THERE)));
        assert!(!ad.iter().any(|e| matches!(e, Effect::Top(_) | Effect::Through | Effect::Cover)), "{ad:?}");
        assert_eq!(rig.reads(with(|_, song| song.load_id = 8))[..2], [Effect::Through, Effect::Top(Top::Linea)]);
    }

    #[test]
    fn a_page_leaves_from_under_lineas_only_once_the_background_is_back() {
        assert_eq!(under().on(Event::Place(None)), LEAVES);
        assert_eq!(under().command(PlayerCommand::Stop)[..3], LEAVES);
        assert_eq!(under().on(Event::Leaves), [&LEAVES[..], &[Effect::Close]].concat());
        assert_eq!(under().on(Event::Ended), [&LEAVES[..], &[Effect::Reload(7), Effect::Open]].concat(), "the one that opens is born over the others");
        assert_eq!(under().on(Event::Place(Some(COVER)))[..3], LEAVES);
        assert_eq!(under().on(Event::Place(Some(CLIP))), [Effect::Top(Top::Page), Effect::Cover], "with no controls there any more it stays");
        // What is no place has nobody over it.
        let nowhere = Kept { rect: Rect { width: 0.0, ..RECT }, ..UNDER };
        assert_eq!(under().on(Event::Place(Some(nowhere))), LEAVES);
    }

    #[test]
    fn a_key_pressed_in_the_page_is_told_once() {
        let mut rig = Rig::playing();
        let mut told = |keys: &[Key]| -> Vec<Key> {
            let fx = rig.reads(Some(Snapshot { keys: keys.to_vec(), ..snapshot() }));
            fx.iter().filter_map(|effect| if let Effect::Key(key) = effect { Some(*key) } else { None }).collect()
        };
        assert_eq!(told(&[Key::Play, Key::Search]), [Key::Play, Key::Search]);
        assert_eq!(told(&[]), []);
    }

    #[test]
    fn only_a_page_that_speaks_is_asked_for_its_audio() {
        let mut rig = Rig::new();
        assert!(!rig.driver.hears());
        rig.awaited(1);
        assert!(!rig.driver.hears(), "it opens");
        rig.document("https://music.youtube.com/");
        assert!(!rig.driver.hears(), "it has no player");
        assert!(Rig::ready().driver.hears());
        assert!(Rig::playing().driver.hears());
        let mut rig = Rig::asleep();
        assert!(!rig.driver.hears(), "it sleeps");
        rig.command(PlayerCommand::Play);
        assert!(!rig.driver.hears(), "it wakes up");
        rig.reads(Some(snapshot()));
        assert!(rig.driver.hears());
    }

    #[test]
    fn a_page_is_told_how_loud_it_plays_before_it_has_a_song_and_until_it_knows() {
        let mut rig = Rig::new();
        rig.now.wants.volume = Some(40);
        assert_eq!(rig.command(PlayerCommand::Volume { percent: 40 }), [], "it is no reason to have a page");
        rig.awaited(1);
        rig.document("https://music.youtube.com/");
        let new = Snapshot { volume: None, ..idle() };
        assert_eq!(rig.reads(Some(new.clone())), [tell("volume(40)"), Effect::Ready(1)]);
        assert_eq!(rig.reads(Some(new)), [tell("volume(40)"), Effect::Ready(1)], "it was not heard");
        assert_eq!(rig.reads(Some(at(40, 40))), [Effect::Ready(1)]);
        rig.now.wants.volume = Some(0);
        assert_eq!(rig.command(PlayerCommand::Volume { percent: 0 }), [tell("volume(0)")]);
        assert_eq!(rig.reads(Some(at(40, 40))), [tell("volume(0)"), Effect::Ready(1)], "a reading from before it is of nobody else");
        assert_eq!(rig.reads(Some(at(0, 0))), [Effect::Ready(1)]);
    }

    /// The fade is the page's own: what the player wants of the volume stays, and so does what the page says of it.
    #[test]
    fn a_song_fades_with_no_word_on_the_volume_and_a_page_that_is_not_there_does_not_open_for_it() {
        let mut rig = Rig::new();
        assert_eq!(rig.command(PlayerCommand::Fade { ms: 0 }), []);
        let mut rig = Rig::playing();
        rig.now.wants.volume = Some(40);
        assert_eq!(rig.command(PlayerCommand::Fade { ms: 2_000 }), [tell("fade(2000)")]);
        assert!(matches!(rig.reads(Some(Snapshot { volume: Some(Volume { told: 40, now: 40 }), ..snapshot() }))[..], [Effect::Report(_)]));
    }

    #[test]
    fn another_volume_than_the_one_the_page_was_told_is_somebodys() {
        let mut rig = Rig::ready();
        rig.awaited(1);
        rig.now.wants.volume = Some(40);
        assert_eq!(rig.reads(Some(at(40, 75))), [Effect::SoundsAt(75), Effect::Ready(1)]);
        rig.now.wants.volume = Some(75); // the player's answer
        assert_eq!(rig.reads(Some(at(40, 75))), [tell("volume(75)"), Effect::Ready(1)]);
        assert_eq!(rig.reads(Some(at(75, 75))), [Effect::Ready(1)]);
    }

    fn at(told: u8, now: u8) -> Snapshot {
        Snapshot { volume: Some(Volume { told, now }), ..idle() }
    }

    #[test]
    fn it_has_an_account_only_while_the_page_that_is_there_says_so() {
        let mut rig = Rig::playing();
        rig.reads(Some(Snapshot { signed_in: false, ..snapshot() }));
        assert!(!rig.driver.has_account());
        rig.reads(Some(snapshot()));
        assert!(rig.driver.has_account());
        rig.document("https://music.youtube.com/");
        assert!(!rig.driver.has_account(), "another one is coming");
    }

    /// This many reads of the song playing, each with `next` after it; what the page is told of it.
    fn prepares(rig: &mut Rig, next: Option<&str>, reads: u64) -> Vec<Effect> {
        let mut told = vec![];
        for _ in 0..reads {
            let load_id = rig.driver.load.unwrap_or(7);
            rig.reads(with(|_, song| song.load_id = load_id));
            told.extend(rig.driver.prepares(next.map(String::from), rig.now.ms));
        }
        told
    }
    const A_WHILE: u64 = AHEAD_MS / READ_MS + 1;

    #[test]
    fn the_next_song_is_made_ready_once_whatever_comes_of_it() {
        let mut rig = Rig::playing();
        assert_eq!(prepares(&mut rig, None, A_WHILE), [], "nothing comes after it");
        assert_eq!(prepares(&mut rig, Some("b"), A_WHILE - 1), [], "it has only come next");
        assert_eq!(prepares(&mut rig, Some("b"), 5 * 60 * 1_000 / READ_MS), [tell("prepare(\"b\")")], "once in five minutes: the page may have been refused it");
        // The queue changes: only what stays next for a while is asked for, and never the same one twice.
        for id in ["c", "d", "e"] {
            assert_eq!(prepares(&mut rig, Some(id), A_WHILE - 1), []);
        }
        assert_eq!(prepares(&mut rig, Some("f"), A_WHILE), [tell("prepare(\"f\")")]);
        assert_eq!(prepares(&mut rig, Some("b"), 2 * A_WHILE), []);
    }

    #[test]
    fn one_that_has_only_begun_or_does_not_play_has_no_next_one_made_ready() {
        type Does = fn(&mut Rig);
        for (does, name) in [
            ((|rig| drop(rig.reads(with(|_, song| song.state = 2)))) as Does, "paused"),
            (|rig| drop(rig.reads(with(|_, song| song.ad = true))), "in an ad"),
            (|rig| drop(rig.document("https://music.youtube.com/")), "in another document"),
            (|rig| drop(rig.on(Event::Ended)), "gone"),
        ] {
            let mut rig = Rig::playing();
            assert_eq!(prepares(&mut rig, Some("b"), A_WHILE - 1), []);
            does(&mut rig);
            rig.now.ms += AHEAD_MS;
            assert_eq!(rig.driver.prepares(Some("b".into()), rig.now.ms), None, "{name}");
        }
        // From song to song, one at a time: the page is asked for none of the ones in between.
        let mut rig = Rig::playing();
        for load_id in 8..20 {
            rig.command(load(load_id));
            assert_eq!(prepares(&mut rig, Some(&format!("after {load_id}")), A_WHILE - 1), []);
        }
    }

    #[test]
    fn what_was_ready_is_spent_by_another_song_and_kept_by_the_same_one_given_back() {
        let mut rig = Rig::playing();
        let mut load_id = 7;
        let mut gives = |rig: &mut Rig, id: &str| {
            load_id += 1;
            rig.command(PlayerCommand::Load { video_id: id.into(), play: true, start_ms: 0, load_id });
            prepares(rig, Some("b"), 4 * A_WHILE)
        };
        assert_eq!(gives(&mut rig, "a"), [tell("prepare(\"b\")")]);
        assert_eq!(gives(&mut rig, "a"), [], "asked for again, with b ready still");
        gives(&mut rig, "b");
        assert_eq!(gives(&mut rig, "a"), [tell("prepare(\"b\")")], "b played, and the person went back: it comes next once more");
        // Another document has nothing ready.
        rig.document("https://music.youtube.com/");
        assert_eq!(gives(&mut rig, "a"), [tell("prepare(\"b\")")]);
    }

    #[test]
    fn a_song_about_to_end_is_looked_at_more_often() {
        let mut rig = Rig::playing(); // at 3.457 s of 20 s
        let from = rig.now.ms + 20_000 - 3_457 - END_NEAR_MS;
        assert!(!rig.driver.ends(rig.now.ms) && !rig.driver.ends(from - 1));
        assert!(rig.driver.ends(from) && rig.driver.ends(from + END_NEAR_MS + END_LATE_MS - 1));
        assert!(!rig.driver.ends(from + END_NEAR_MS + END_LATE_MS), "it stalled there");
        // One look is a reading, and never one over another.
        let fx = rig.on(Event::Look);
        assert!(matches!(fx[..], [Effect::Read(_)]), "{fx:?}");
        assert_eq!(rig.on(Event::Look), []);
        for _ in 0..10 * UNANSWERED {
            rig.on(Event::Look);
        }
        assert_eq!(rig.tick(), [], "they say nothing of how long the page is silent");
        assert_eq!(rig.driver.silent, 1);

        for (page, name) in [(with(|_, song| song.state = 2), "paused"), (with(|_, song| song.ad = true), "in an ad"), (with(|_, song| song.duration_s = None), "with no length")] {
            let mut rig = Rig::playing();
            rig.reads(page);
            assert!((0..100).all(|at| !rig.driver.ends(rig.now.ms + at * READ_MS)), "{name}");
        }
        let mut rig = Rig::playing();
        rig.command(load(8));
        assert!((0..100).all(|at| !rig.driver.ends(rig.now.ms + at * READ_MS)), "another one was asked for");
    }

    #[test]
    fn the_page_is_born_when_the_mode_waits_for_it_and_not_before() {
        let mut rig = Rig::new();
        assert!(!rig.driver.listens());
        assert_eq!(rig.awaited(3), [Effect::Open]);
        assert_eq!(rig.tick(), [], "once, and it is not read before it has a document");
        rig.document("https://music.youtube.com/");
        // Loading: nothing of it is ready, or its script is not there yet.
        assert_eq!(rig.reads(Some(Snapshot { ready: false, only: false, ..idle() })), []);
        assert_eq!(rig.reads(None), []);
        assert_eq!(rig.reads(Some(Snapshot { only: false, ..idle() })), [tell("only(true, [10, 10, 10, 10], true)"), Effect::Ready(3)]);
    }

    #[test]
    fn another_stay_in_the_mode_finds_the_same_page_ready() {
        let mut rig = Rig::ready();
        assert!(!rig.driver.listens(), "nobody waits");
        assert_eq!(rig.awaited(2), []);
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
        rig.on(Event::Place(Some(CLIP)));
        rig.command(load(7));
        let before = with(|_, song| song.frame = false);
        assert!(!rig.reads(before).iter().any(|e| matches!(e, Effect::Move(_))), "no frame yet: the cover shows");
        let there = Bounds { x: 20, y: 50, width: 480, height: 270 };
        assert_eq!(rig.reads(Some(snapshot()))[0], Effect::Move(Some(there)));
        // The screen moves it at once, with no reading.
        let moved = Kept { rect: Rect { width: 640.0, height: 360.0, ..RECT }, ..CLIP };
        assert_eq!(rig.on(Event::Place(Some(moved))), [Effect::Move(Some(Bounds { width: 640, height: 360, ..there }))]);
        assert_eq!(rig.on(Event::Place(None)), [Effect::Move(None)]);
        rig.on(Event::Place(Some(CLIP)));
        // Out of sight before the page hears of the next one.
        assert_eq!(rig.command(load(8)), [Effect::Move(None), tell(r#"load("lineaplay01", true, 1500, 8)"#)]);
        let mut rig = Rig::playing();
        assert_eq!(rig.command(PlayerCommand::Stop)[0], Effect::Move(None));
    }

    /// YouTube takes the picture of a song from the size the page has as it is loaded.
    #[test]
    fn the_page_is_never_smaller_than_the_clip_will_be_as_a_song_is_loaded() {
        let first = Rect { x: 0.0, y: 0.0, width: 960.0, height: 530.0 };
        let clip = |width: f64, height: f64| Event::Place(Some(Kept { rect: Rect { width, height, ..RECT }, ..CLIP }));
        let stays = |width, height| Effect::Stays(PhysicalSize::new(width, height));
        for (scale, px) in [(1.0, 1), (2.0, 2)] {
            let mut rig = Rig::new();
            rig.driver = Driver::new(ORIGIN, true, first);
            rig.now.scale = scale;
            // The first song: the page opens at that size, whatever asks for it.
            assert_eq!(rig.awaited(1), [stays(960 * px, 530 * px), Effect::Open]);
            // The clip has a place before its first frame; the next song is loaded at it, wherever the page is by then.
            assert_eq!(rig.on(clip(1228.0, 691.0)), []);
            rig.now.ms += AT_REST_MS;
            // On the way to one column it is smaller and smaller, and then it has no place.
            assert_eq!(rig.on(clip(900.0, 506.0)), [stays(1228 * px, 691 * px)]);
            rig.now.ms += AT_REST_MS - 1;
            assert_eq!(rig.on(clip(582.0, 327.0)), []);
            rig.now.ms += AT_REST_MS - 1;
            // Neither the bar nor a cover, an ad's place, nor a window that has no size, makes it smaller.
            assert_eq!(rig.on(Event::Place(None)), []);
            assert_eq!(rig.on(Event::Place(Some(COVER))), []);
            assert_eq!(rig.on(clip(0.0, 0.0)), []);
            rig.now.ms += AT_REST_MS;
            // To a monitor of another scale.
            rig.now.scale = 3.0 - scale;
            assert_eq!(rig.on(Event::Rescaled), [stays(1228 * (3 - px), 691 * (3 - px))]);
        }
    }

    #[test]
    fn over_the_cover_only_an_ad_is_seen_and_the_page_draws_nothing_else() {
        let mut rig = Rig::playing();
        rig.on(Event::Place(Some(CLIP)));
        assert_eq!(rig.on(Event::Place(Some(COVER))), [Effect::Move(None), tell("only(true, [10, 10, 10, 10], false)")], "the song has a clip, and it is not wanted");
        assert_eq!(rig.on(Event::Place(None)), []);
        assert_eq!(rig.on(Event::Place(Some(COVER))), []);
        let there = Bounds { x: 20, y: 50, width: 480, height: 270 };
        assert!(rig.reads(with(|_, song| song.ad = true)).contains(&Effect::Move(Some(there))));
        assert!(rig.reads(Some(snapshot())).contains(&Effect::Move(None)));
        assert_eq!(rig.on(Event::Place(Some(CLIP))), [Effect::Move(Some(there)), tell("only(true, [10, 10, 10, 10], true)")]);
    }

    #[test]
    fn the_videos_corners_are_its_places_own() {
        let mut rig = Rig::ready();
        rig.on(Event::Place(Some(CLIP)));
        let whole = Kept { corners: [18, 18, 0, 0], ..CLIP };
        assert_eq!(rig.on(Event::Place(Some(whole))), [tell("only(true, [18, 18, 0, 0], true)")]);
        assert_eq!(rig.on(Event::Place(Some(whole))), []);
        // Where the page is drawn round, it is not told.
        rig.driver.rounds = false;
        assert_eq!(rig.on(Event::Place(Some(CLIP))), [Effect::Corners([10; 4])]);
    }

    #[test]
    fn a_clip_that_no_screen_shows_for_a_while_is_not_drawn_until_one_does() {
        let mut rig = Rig::playing();
        rig.on(Event::Place(Some(CLIP)));
        let there = Bounds { x: 20, y: 50, width: 480, height: 270 };
        // From one form to another.
        assert_eq!(rig.on(Event::Place(None)), [Effect::Move(None)]);
        rig.now.ms += AT_REST_MS - 1;
        assert!(!rig.on(Event::Tick).contains(&tell("only(true, [10, 10, 10, 10], false)")));
        assert_eq!(rig.on(Event::Place(Some(CLIP))), [Effect::Move(Some(there))]);
        // To the bar, and back.
        rig.on(Event::Place(None));
        rig.now.ms += AT_REST_MS;
        assert!(rig.on(Event::Tick).contains(&tell("only(true, [10, 10, 10, 10], false)")));
        assert!(!rig.on(Event::Tick).contains(&tell("only(true, [10, 10, 10, 10], false)")), "once");
        assert_eq!(rig.on(Event::Place(Some(CLIP))), [Effect::Move(Some(there)), tell("only(true, [10, 10, 10, 10], true)")]);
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
        assert_eq!(rig.document("https://music.youtube.com/"), [Effect::Move(None), Effect::Reload(7)], "the page as it draws itself is never seen, and the song is loading");
        assert_eq!(rig.command(load(8)), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(8)], "from where it is wanted by now");
        assert_eq!(rig.command(load(9)), [tell(r#"load("lineaplay01", true, 1500, 9)"#)]);
        let fx = rig.reads(with(|_, song| song.load_id = 9));
        assert!(matches!(fx[..], [Effect::Move(Some(_)), Effect::Report(_)]), "once, and it is seen again: {fx:?}");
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
        assert_eq!(rig.awaited(1), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
    }

    #[test]
    fn a_page_that_changed_is_opened_anew_for_the_next_try() {
        let mut rig = Rig::playing();
        let fx = rig.reads(with(|page, _| page.gave_up = Some(Again::Stopped)));
        assert!(fx.ends_with(&[Effect::Close, Effect::Fail(Some(7), "ytmusic-changed")]), "{fx:?}");
        assert!(!rig.driver.listens(), "until somebody waits for it");
        assert_eq!(rig.awaited(1), [Effect::Open]);
    }

    #[test]
    fn a_page_that_hangs_or_dies_as_it_plays_is_replaced_and_its_song_goes_on() {
        let hangs = |rig: &mut Rig| (0..UNANSWERED).flat_map(|_| rig.tick()).filter(|fx| !matches!(fx, Effect::Read(_))).collect::<Vec<_>>();
        let dies = |rig: &mut Rig| rig.on(Event::Ended);
        type Goes<'a> = &'a dyn Fn(&mut Rig) -> Vec<Effect>;
        for (first, second) in [(&hangs as Goes, &hangs as Goes), (&dies, &dies), (&hangs, &dies), (&dies, &hangs)] {
            // `heard`: for how long the song plays in the page that came.
            let again = |heard: u64| {
                let mut rig = Rig::playing();
                assert_eq!(first(&mut rig), [Effect::Move(None), Effect::Reload(7), Effect::Open], "it is loading, and the person has nothing to do");
                rig.document("https://music.youtube.com/");
                assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)]);
                rig.command(load(8));
                (0..=heard / READ_MS).for_each(|_| drop(rig.reads(with(|_, song| song.load_id = 8))));
                let fx = second(&mut rig);
                (fx, rig)
            };
            let (fx, mut rig) = again(PLAYED_MS - READ_MS);
            assert_eq!(fx, [Effect::Move(None), Effect::Close, Effect::Fail(Some(8), "ytmusic-crashed")], "not for ever");
            assert_eq!(rig.awaited(1), [Effect::Open]);
            assert_eq!(again(PLAYED_MS).0, [Effect::Move(None), Effect::Reload(8), Effect::Open], "it played for good in between");
        }
    }

    /// Its first song too, of which it never said a word: it is loading meanwhile, and nobody is left waiting. One that fell
    /// silent with nothing due may only be asleep, and that is no failure of a page's.
    #[test]
    fn a_page_that_hangs_as_it_is_given_a_song_is_replaced_and_a_second_one_is_said() {
        for (idle_before, others) in [(true, vec![QUIET + WAKES, UNANSWERED]), (false, vec![UNANSWERED])] {
            let mut rig = if idle_before { Rig::ready() } else { Rig::playing() };
            rig.now.wants.loading = true;
            let ends = |rig: &mut Rig| (1..=NOT_OPEN).find_map(|reads| Some((reads, rig.tick())).filter(|(_, fx)| fx.iter().any(|e| matches!(e, Effect::Open | Effect::Close)))).unwrap();
            rig.command(load(8));
            for most in others {
                let (reads, fx) = ends(&mut rig);
                assert!(fx.ends_with(&[Effect::Open]) && reads <= most, "{reads} {fx:?}");
                rig.document("https://music.youtube.com/");
                rig.reads(Some(idle()));
                rig.command(load(8));
            }
            let (reads, fx) = ends(&mut rig);
            assert_eq!(fx, [Effect::Close, Effect::Fail(Some(8), "ytmusic-crashed")]);
            assert!(reads <= UNANSWERED, "{reads}");
        }
    }

    #[test]
    fn a_page_that_dies_as_it_comes_up_is_replaced_once() {
        let mut rig = Rig::new();
        rig.awaited(1);
        assert_eq!(rig.on(Event::Ended), [Effect::Open]);
        assert_eq!(rig.on(Event::Ended), [Effect::Close, Effect::Fail(None, "ytmusic-crashed")]);
    }

    #[test]
    fn a_song_that_never_comes_is_asked_for_once_more_when_there_is_a_network() {
        let stalls = |rig: &mut Rig, load_id: u64| (0..100).map(|_| rig.reads(with(|_, song| (song.state, song.load_id) = (3, load_id)))).find(|fx| !matches!(fx[..], [Effect::Report(_)] | [Effect::Move(_), Effect::Report(_)]));
        let mut rig = Rig::playing();
        let fx = stalls(&mut rig, 7).unwrap();
        assert!(fx.ends_with(&[Effect::Reload(7)]), "{fx:?}");
        rig.command(load(8));
        let fx = stalls(&mut rig, 8).unwrap();
        assert!(fx.ends_with(&[tell("stop()"), Effect::Fail(Some(8), "ytmusic-offline")]), "{fx:?}");
        rig.now.wants.plays = false; // to the player it failed
        rig.tick();
        for _ in 0..100 {
            assert_eq!(rig.tick(), [], "there was a network all along: only a play tries it again");
        }
    }

    #[test]
    fn once_the_network_is_back_the_song_goes_on_by_itself() {
        let gone = || {
            let mut rig = Rig::playing();
            let no_network = || with(|page, song| (page.online, song.state) = (false, 3));
            let fx = (0..20).map(|_| rig.reads(no_network())).find(|fx| fx.iter().any(|e| matches!(e, Effect::Fail(..)))).unwrap();
            assert!(fx.ends_with(&[tell("stop()"), Effect::Fail(Some(7), "ytmusic-offline")]), "said at once: {fx:?}");
            rig.now.wants.plays = false; // to the player it failed
            assert_eq!(rig.reads(Some(Snapshot { online: false, ..idle() })), []);
            rig
        };
        let mut rig = gone();
        assert_eq!(rig.reads(Some(idle())), [Effect::GoOn]);
        assert!(!rig.driver.listens(), "once");
        // The person was there before, or left.
        let mut rig = gone();
        rig.now.wants.orders += 1;
        rig.awaited(2);
        assert_eq!(rig.reads(Some(Snapshot { online: false, ..idle() })), [Effect::Ready(2)]);
        rig.now.wants.awaits = None;
        rig.command(load(8));
        assert!(!rig.reads(with(|_, song| song.load_id = 8)).contains(&Effect::GoOn));
        let mut rig = gone();
        rig.now.wants.shown = false;
        rig.on(Event::Place(None));
        assert!(!rig.driver.listens());
    }

    #[test]
    fn a_page_that_dies_with_no_song_is_just_gone() {
        let mut rig = Rig::ready();
        // With no song and nobody waiting it is no news to the player.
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
        assert!(!rig.driver.listens(), "it is there, and there is nothing to know of it");
        assert_eq!(rig.awaited(1), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
        // One that does not open is closed, and tried again only when somebody asks.
        let mut rig = Rig::new();
        rig.on(Event::Prepare);
        let after: Vec<_> = (0..=NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close]);
        assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
    }

    /// As long as any other page: there is no other clock than the driver's.
    #[test]
    fn who_waits_for_the_page_itself_is_told_when_it_is_there_and_whose_it_is() {
        for signed_in in [false, true] {
            let page = || Some(Snapshot { signed_in, ..idle() });
            let mut rig = Rig::new();
            (rig.now.wants.shown, rig.now.waited) = (false, true);
            assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
            // The slowest one measured took 26 s, and its document may take most of them.
            let of_ms = |ms: u64| ms / READ_MS;
            assert_eq!((0..of_ms(20_000)).flat_map(|_| rig.tick()).collect::<Vec<_>>(), []);
            rig.document("https://music.youtube.com/");
            assert_eq!((0..of_ms(15_000)).flat_map(|_| rig.reads(rising())).collect::<Vec<_>>(), []);
            assert_eq!(rig.reads(page()), [Effect::Up(signed_in)]);
            rig.now.waited = false; // told
            assert_eq!(rig.reads(page()), []);
            assert!(!rig.driver.listens());
            // One that is there is asked at once, and only what it says from then on counts.
            rig.now.waited = true;
            let fx = rig.on(Event::Prepare);
            let [Effect::Read(turn)] = fx[..] else { panic!("{fx:?}") };
            assert_eq!(rig.on(Event::Prepare), [], "two who wait, one ask");
            assert_eq!(rig.on(Event::Answer { turn, page: page() }), [Effect::Up(signed_in)]);
        }
        // One that sleeps is woken up, and one that does not wake up is another.
        let mut rig = Rig::asleep();
        rig.now.waited = true;
        assert_eq!(rig.on(Event::Prepare), []);
        let fx = rig.reads(Some(snapshot()));
        assert!(fx.contains(&Effect::Up(true)), "{fx:?}");
    }

    /// It answers, so it is not silent, and it has no player: that has an end too, whatever the network.
    #[test]
    fn who_waits_for_a_page_that_never_has_a_player_is_told_that_it_did_not_come_up() {
        for online in [true, false] {
            for page in [Page::Rising, Page::Ready, Page::Called] {
                let mut rig = Rig::new();
                rig.now.waited = true;
                rig.driver.page = page;
                rig.driver.listens = true;
                let told = (0..=NOT_OPEN).find_map(|_| rig.reads(Some(Snapshot { online, ..rising().unwrap() })).into_iter().find(|e| matches!(e, Effect::Close | Effect::Up(_))));
                assert_eq!(told, Some(Effect::Close), "{page:?}, online: {online}");
            }
        }
    }

    #[test]
    fn a_page_that_never_opens_fails_and_says_why() {
        for (document, reason) in [(None, "ytmusic-offline"), (Some("https://music.youtube.com/"), "ytmusic-changed"), (Some("https://accounts.google.com/ServiceLogin"), "ytmusic-changed")] {
            let mut rig = Rig::new();
            rig.awaited(1);
            if let Some(document) = document {
                rig.document(document);
            }
            let failed = (0..=NOT_OPEN).find_map(|_| rig.tick().into_iter().find(|e| matches!(e, Effect::Fail(..))));
            assert_eq!(failed, Some(Effect::Fail(None, reason)));
        }
    }

    #[test]
    fn with_no_network_the_systems_own_page_is_given_up_after_one_more_try() {
        let mut rig = Rig::new();
        let comes = |rig: &mut Rig| {
            rig.document("https://music.youtube.com/");
            (0..NOT_OURS).flat_map(|_| rig.reads(None)).collect::<Vec<_>>()
        };
        rig.awaited(1);
        assert_eq!(comes(&mut rig), [Effect::Open]);
        assert_eq!(comes(&mut rig), [Effect::Close, Effect::Fail(None, "ytmusic-offline")]);
        // The network is back by the second one.
        rig.awaited(2);
        assert_eq!(comes(&mut rig), [Effect::Open]);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(2)]);
        // One that nobody waits for only goes.
        let mut rig = Rig::new();
        rig.on(Event::Prepare);
        assert_eq!(comes(&mut rig), [Effect::Close]);
    }

    /// The Home, a list and the account want the page itself, and no song: two pages at each ask, as the player has, and
    /// the last one closed is what they are told.
    #[test]
    fn who_waits_for_the_page_itself_has_two_tries_and_only_another_ask_opens_more() {
        let strange = |rig: &mut Rig| {
            rig.document("https://music.youtube.com/");
            (0..NOT_OURS).flat_map(|_| rig.reads(None)).collect::<Vec<_>>()
        };
        let mut rig = Rig::new();
        rig.now.wants.shown = false;
        for _ in 0..2 {
            rig.now.waited = true;
            assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
            assert_eq!(strange(&mut rig), [Effect::Open]);
            assert_eq!(strange(&mut rig), [Effect::Close]);
            rig.now.waited = false; // told
            assert!(!rig.driver.listens(), "nothing opens by itself from here on");
        }
        // Back by the second one.
        rig.now.waited = true;
        assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
        assert_eq!(strange(&mut rig), [Effect::Open]);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Up(true)]);
        // An account that changed is no end of the wait.
        let mut rig = Rig::new();
        rig.now.waited = true;
        rig.on(Event::Prepare);
        assert_eq!(rig.on(Event::Renewed), [Effect::Open]);
        // The song it had, paused, is not a failure of the player's.
        let mut rig = Rig::asleep();
        rig.now.waited = true;
        assert_eq!(rig.on(Event::Prepare), []);
        let after: Vec<_> = (0..WAKES + 2 * NOT_OPEN).flat_map(|_| rig.tick()).filter(|e| !matches!(e, Effect::Read(_) | Effect::Move(_))).collect();
        assert_eq!(after, [Effect::Open, Effect::Close]);
    }

    /// WKWebView has no page of its own for "no network": the load fails, and nothing is there.
    #[test]
    fn a_page_the_system_brings_no_document_of_is_given_up_after_one_more_try() {
        let mut rig = Rig::new();
        let nothing = |rig: &mut Rig| (0..NOT_OURS).flat_map(|_| rig.on(Event::NothingComes)).collect::<Vec<_>>();
        rig.awaited(1);
        assert_eq!(nothing(&mut rig), [Effect::Open]);
        assert_eq!(nothing(&mut rig), [Effect::Close, Effect::Fail(None, "ytmusic-offline")]);
        assert_eq!(nothing(&mut rig), [], "it is gone");
        // Said late of a page that came.
        rig.awaited(2);
        rig.document("https://music.youtube.com/");
        assert_eq!(nothing(&mut rig), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(2)]);
    }

    #[test]
    fn a_page_whose_account_changed_opens_anew_and_gives_its_song_back() {
        let mut rig = Rig::new();
        rig.now.wants = Wants { shown: true, plays: true, ..Wants::default() };
        rig.command(load(7));
        rig.document("https://music.youtube.com/");
        rig.reads(Some(idle()));
        rig.command(load(7));
        rig.reads(Some(snapshot()));
        let fx = rig.on(Event::Renewed);
        assert!(fx.contains(&Effect::Reload(7)) && fx.ends_with(&[Effect::Open]), "{fx:?}");
        // Its one more chance is still there.
        assert!(!rig.driver.retried);
        // Paused, nobody waits for it: it goes, and comes back when its song is asked for.
        rig.document("https://music.youtube.com/");
        rig.reads(Some(idle()));
        rig.now.wants.plays = false;
        assert_eq!(rig.on(Event::Renewed).last(), Some(&Effect::Close));
    }

    #[test]
    fn a_page_that_leaves_is_gone_whoever_wants_it_and_the_next_need_opens_another() {
        let mut rig = Rig::playing();
        assert_eq!(rig.on(Event::Leaves), [Effect::Move(None), Effect::Close]);
        assert_eq!(rig.on(Event::Leaves), []);
        rig.now.wants.plays = false;
        assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
        assert_eq!(rig.on(Event::Leaves), [Effect::Close], "one that is only coming too");
    }

    #[test]
    fn a_page_that_dies_with_nobody_waiting_fails_nothing_and_is_there_for_who_comes() {
        let mut rig = Rig::ready();
        rig.driver.on(Event::Awaited, rig.now);
        assert_eq!(rig.awaited(2), []);
        let after: Vec<_> = (0..QUIET + WAKES).flat_map(|_| rig.tick()).collect();
        assert!(matches!(after[..], [Effect::Read(_), Effect::Read(_), Effect::Open]), "it may only sleep: it is asked again: {after:?}");
    }

    #[test]
    fn what_plays_and_is_not_heard_is_put_anew_in_the_output_and_nothing_else_is() {
        let mut rig = Rig::playing();
        assert!(rig.driver.plays());
        assert_eq!(rig.on(Event::Unheard), [tell("anew()")]);
        rig.reads(with(|_, song| song.ad = true));
        assert!(rig.driver.plays(), "an ad is to be heard too");
        for state in [-1, 0, 2, 3, 5] {
            rig.reads(with(|_, song| song.state = state));
            assert!(!rig.driver.plays(), "{state}");
            assert_eq!(rig.on(Event::Unheard), [], "{state}");
        }
        let mut rig = Rig::playing();
        for (percent, asks) in [(0, vec![]), (1, vec![tell("anew()")])] {
            rig.now.wants.volume = Some(percent);
            assert_eq!(rig.on(Event::Unheard), asks, "at the volume {percent}");
        }
        for mut rig in [Rig::new(), Rig::ready(), Rig::asleep()] {
            assert!(!rig.driver.plays());
            assert_eq!(rig.on(Event::Unheard), []);
        }
    }

    #[test]
    fn a_song_that_went_with_the_sound_server_is_given_again_playing_or_paused() {
        for mut rig in [Rig::playing(), Rig::asleep()] {
            let ready = rig.driver.page == Page::Ready;
            assert_eq!(rig.on(Event::Cut), if ready { vec![tell("renew()")] } else { vec![] }, "one that sleeps has nothing to hear");
        }
        let mut rig = Rig::playing();
        rig.now.wants.plays = false;
        rig.command(PlayerCommand::Pause);
        assert_eq!(rig.on(Event::Cut), [tell("renew()")]);
        rig.command(PlayerCommand::Stop);
        assert_eq!(rig.on(Event::Cut), []);
        assert_eq!(Rig::new().on(Event::Cut), []);
        let mut rig = Rig::playing();
        rig.now.wants.volume = Some(0);
        assert_eq!(rig.on(Event::Cut), [tell("renew()")], "it is to sound once it is turned up");
    }

    #[test]
    fn with_no_sound_server_for_too_long_a_song_wanted_playing_fails_and_the_page_stays() {
        let mut rig = Rig::playing();
        assert_eq!(rig.on(Event::SoundGone), [Effect::Move(None), tell("stop()"), Effect::Fail(Some(7), "sound-gone")]);
        assert_eq!((rig.driver.page, rig.on(Event::SoundGone)), (Page::Ready, vec![]), "once");
        for (plays, volume) in [(false, None), (true, Some(0))] {
            let mut rig = Rig::playing();
            (rig.now.wants.plays, rig.now.wants.volume) = (plays, volume);
            assert_eq!(rig.on(Event::SoundGone), [], "{plays}, {volume:?}");
        }
    }

    #[test]
    fn a_song_is_to_sound_only_while_it_is_wanted_playing_in_a_page_that_has_it_and_not_at_the_volume_0() {
        let mut rig = Rig::playing();
        for (state, sounds) in [(1, ToSound::Song), (3, ToSound::Song), (-1, ToSound::Song), (0, ToSound::Nothing)] {
            rig.reads(with(|_, song| song.state = state));
            assert_eq!(rig.driver.to_sound(rig.now), sounds, "{state}");
        }
        rig.reads(with(|_, song| (song.state, song.ad) = (0, true)));
        for (volume, sounds) in [(None, ToSound::Song), (Some(1), ToSound::Song), (Some(0), ToSound::Silence)] {
            rig.now.wants.volume = volume;
            assert_eq!(rig.driver.to_sound(rig.now), sounds, "an ad after the song, at {volume:?}");
        }
        rig.now.wants.plays = false;
        assert_eq!(rig.driver.to_sound(rig.now), ToSound::Nothing, "paused, over or failed");
        for mut rig in [Rig::new(), Rig::ready(), Rig::asleep()] {
            rig.now.wants.plays = true;
            assert_eq!(rig.driver.to_sound(rig.now), ToSound::Nothing);
        }
    }

    #[test]
    fn a_page_that_sleeps_with_its_song_paused_wakes_up_when_it_is_needed() {
        type Wants = fn(&mut Rig) -> Vec<Effect>;
        let play: Wants = |rig| {
            rig.now.wants.plays = true;
            rig.command(PlayerCommand::Play)
        };
        for (wants, says) in [
            (play, vec![tell("play()")]),
            (|rig| rig.command(PlayerCommand::Seek { position_ms: 9_000 }), vec![tell("seek(9000)")]),
            (|rig| rig.on(Event::Place(Some(CLIP))), vec![]),
            (|rig| rig.on(Event::Seen), vec![]),
        ] as [(Wants, Vec<Effect>); 4] {
            let mut rig = Rig::asleep();
            assert_eq!(wants(&mut rig), says);
            let turn = rig.turn(); // asked again, whatever came of the last ask
            assert_eq!(rig.tick(), []);
            let fx = rig.on(Event::Answer { turn, page: Some(snapshot()) });
            assert!(matches!(fx[..], [Effect::Report(_)]), "{fx:?}");
            // Awake, it is as any other page.
            rig.now.wants.plays = true;
            rig.reads(Some(snapshot()));
            rig.turn();
            let failed: Vec<_> = (1..UNANSWERED).flat_map(|_| rig.tick()).collect();
            assert_eq!(failed, [Effect::Move(None), Effect::Reload(7), Effect::Open]);
        }
    }

    #[test]
    fn a_page_that_does_not_wake_up_is_opened_again_with_its_song_and_nothing_is_said() {
        for plays in [true, false] {
            let mut rig = Rig::asleep();
            rig.now.wants.plays = plays;
            rig.on(Event::Seen);
            rig.turn();
            let after: Vec<_> = (0..WAKES).flat_map(|_| rig.tick()).collect();
            // Wanted playing, the song is said to load at once.
            let expected: &[Effect] = if plays { &[Effect::Move(None), Effect::Reload(7), Effect::Open] } else { &[Effect::Move(None), Effect::Open] };
            assert_eq!(after, expected);
            rig.document("https://music.youtube.com/");
            assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)], "the song, once there is a player to take it");
        }
    }

    #[test]
    fn a_page_that_ends_with_its_song_paused_comes_back_when_it_is_needed() {
        let paused = || {
            let mut rig = Rig::playing();
            rig.now.wants.plays = false;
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
        rig.now.wants.plays = true;
        assert_eq!(rig.command(PlayerCommand::Play), [Effect::Reload(7), Effect::Open]);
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
        // Awake for good, and still silent: it hangs.
        let after: Vec<_> = (0..UNANSWERED).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Move(None), Effect::Reload(7), Effect::Open]);
    }

    /// Windows counts the time asleep in both clocks. What the page answers first may be of before it, or come before a tick.
    #[test]
    fn what_the_page_waited_for_as_the_computer_slept_starts_anew() {
        let buffering = || with(|_, song| song.state = 3);
        for tick_first in [true, false] {
            let mut rig = Rig::playing();
            assert!(matches!(rig.reads(buffering())[..], [Effect::Report(_)]));
            let turn = rig.turn();
            rig.now.ms += 3_600_000;
            rig.now.wall_ms += 3_600_000;
            if tick_first {
                assert_eq!(rig.tick(), []);
            }
            let fx = rig.on(Event::Answer { turn, page: buffering() });
            assert!(matches!(fx[..], [Effect::Report(_)]), "tick first: {tick_first}: {fx:?}");
            // From there on it has the time any other has.
            let after = (0..100).position(|_| rig.reads(buffering()).contains(&Effect::Reload(7)));
            assert!(after.is_some_and(|reads| (78..=81).contains(&reads)), "tick first: {tick_first}: {after:?}");
        }
    }

    /// With no network and its song failed the page may fall asleep, and what it was asked last is what it answers as it
    /// wakes up: it is heard, and no page is opened, nor closed, meanwhile.
    #[test]
    fn a_page_asleep_as_the_network_comes_back_is_heard_as_it_wakes_up() {
        for wakes_offline in [false, true] {
            let mut rig = Rig::playing();
            let no_network = || with(|page, song| (page.online, song.state) = (false, 3));
            assert!((0..20).any(|_| rig.reads(no_network()).iter().any(|e| matches!(e, Effect::Fail(..)))));
            rig.now.wants.plays = false;
            assert_eq!(rig.reads(Some(Snapshot { online: false, ..idle() })), []);
            let mut turn = rig.turn();
            assert_eq!((0..10 * UNANSWERED).flat_map(|_| rig.tick()).collect::<Vec<_>>(), [], "asleep");
            assert_eq!(rig.driver.page, Page::Asleep);
            if wakes_offline {
                assert_eq!(rig.on(Event::Answer { turn, page: Some(Snapshot { online: false, ..idle() }) }), []);
                turn = rig.turn();
            }
            assert_eq!(rig.on(Event::Answer { turn, page: Some(idle()) }), [Effect::GoOn]);
        }
    }

    /// The player still wants the song as the page says that there is no network, and nothing more comes of the page for a while: with its
    /// song stopped it is an App Nap's, and on a busy Mac it was silent for the 20 s in which one that hangs is closed.
    #[test]
    fn a_page_that_sleeps_right_as_its_song_fails_with_no_network_goes_on_too() {
        let mut rig = Rig::playing();
        assert!((0..20).any(|_| rig.reads(with(|page, song| (page.online, song.state) = (false, 3))).iter().any(|e| matches!(e, Effect::Fail(..)))));
        rig.now.wants.plays = false; // to the player it failed
        let turn = rig.turn();
        assert_eq!((0..10 * UNANSWERED).flat_map(|_| rig.tick()).collect::<Vec<_>>(), [], "asleep, and no page is closed");
        assert_eq!(rig.on(Event::Answer { turn, page: Some(idle()) }), [Effect::GoOn]);
    }

    #[test]
    fn a_queue_emptied_with_no_network_has_nothing_to_go_on_with() {
        let mut rig = Rig::playing();
        assert!((0..20).any(|_| rig.reads(with(|page, song| (page.online, song.state) = (false, 3))).iter().any(|e| matches!(e, Effect::Fail(..)))));
        rig.now.wants.plays = false;
        rig.command(PlayerCommand::Stop);
        assert!(!rig.driver.listens());
    }

    #[test]
    fn a_link_out_of_youtube_music_is_the_browsers() {
        let mut rig = Rig::playing();
        let ad = "https://ads.example/offer";
        assert_eq!(rig.document(ad), [Effect::Move(None), Effect::Reload(7), Effect::Browse(ad.parse().unwrap()), Effect::Open]);
        assert_eq!(rig.tick(), []);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(7)]);
        // On its way in, a page of Google's is no link of the person's: no browser opens, again and again.
        let mut rig = Rig::new();
        rig.awaited(1);
        assert_eq!(rig.document("https://accounts.google.com/ServiceLogin"), []);
        assert_eq!(rig.document("https://music.youtube.com/"), []);
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
        // Nor is it one with the page already there: it is waited for, and one that does not come back fails.
        let mut rig = Rig::playing();
        assert_eq!(rig.document("https://accounts.google.com/ServiceLogin"), [Effect::Move(None), Effect::Reload(7)]);
        let after: Vec<_> = (0..NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close, Effect::Fail(Some(7), "ytmusic-changed")]);
    }

    const QUESTION: &str = "https://consent.youtube.com/m?continue=x";
    fn asks(opens: bool) -> Effect {
        Effect::Consent { page: QUESTION.parse().unwrap(), opens }
    }

    #[test]
    fn a_song_that_finds_the_question_of_consent_puts_it_to_the_person_at_once() {
        // Chosen with no page there: the player waits for it.
        let mut rig = Rig::new();
        rig.now.wants.plays = true;
        assert_eq!(rig.awaited(1), [Effect::Open]);
        assert_eq!(rig.document(QUESTION), [asks(true), Effect::Close, Effect::Fail(None, "ytmusic-consent")]);
        // Nothing opens again by itself while they read it.
        rig.now.wants = Wants { shown: true, plays: false, ..Wants::default() };
        assert_eq!([rig.on(Event::Seen), rig.on(Event::Place(Some(CLIP))), rig.tick()].concat(), []);
        // Answered, the song is waited for anew (`YouTubePlayer::go_on`).
        rig.now.wants.plays = true;
        assert_eq!(rig.awaited(1), [Effect::Open]);
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.reads(Some(idle())), [Effect::Ready(1)]);
        // A page that had its song, and was opened again.
        let mut rig = Rig::playing();
        assert_eq!(rig.document(QUESTION), [Effect::Move(None), asks(true), Effect::Close, Effect::Fail(Some(7), "ytmusic-consent")]);
    }

    #[test]
    fn the_question_waits_where_nobody_asked_for_anything() {
        // The search opened: it gets the page ready, and that is all.
        let mut rig = Rig::new();
        rig.on(Event::Prepare);
        assert_eq!(rig.document(QUESTION), [asks(false), Effect::Close]);
        // Home as Linea opens, and what the person presses there.
        for pressed in [false, true] {
            let mut rig = Rig::new();
            (rig.now.waited, rig.now.pressed) = (true, pressed);
            assert_eq!(rig.on(Event::Prepare), [Effect::Open]);
            assert_eq!(rig.document(QUESTION), [asks(pressed), Effect::Close]);
        }
        // The song of the last time, there to wait: it says why it cannot play.
        let mut rig = Rig::new();
        rig.awaited(1);
        assert_eq!(rig.document(QUESTION), [asks(false), Effect::Close, Effect::Fail(None, "ytmusic-consent")]);
        // Paused, nothing is said, and it comes back with its song.
        let mut rig = Rig::playing();
        rig.now.wants.plays = false;
        assert_eq!(rig.document(QUESTION), [Effect::Move(None), asks(false), Effect::Close]);
        assert_eq!(rig.on(Event::Seen), [Effect::Open]);
    }

    #[test]
    fn the_fakes_question_is_one_only_where_the_page_is_the_fakes() {
        let is = |url: &str, origin: &str| is_consent(&url.parse().unwrap(), origin);
        assert!(is(QUESTION, ORIGIN) && !is("https://consent.youtube.com.evil.net/m", ORIGIN) && !is("http://consent.youtube.com/m", ORIGIN));
        assert!(!is("http://localhost:17915/consent", ORIGIN));
        assert_eq!(is("http://localhost:17915/consent", "http://127.0.0.1:17915"), cfg!(feature = "control"));
        assert!(!is("http://localhost:17915/signin", "http://127.0.0.1:17915"));
    }

    #[test]
    fn only_the_pages_youtube_music_passes_by_are_googles() {
        for (url, googles) in [
            (QUESTION, true),
            ("https://accounts.google.com/v3/signin/identifier", true),
            ("https://accounts.google.bad.com/", false),
            ("https://consent.google.x.io/", false),
            ("https://accounts.google./", false),
            ("https://accounts.google.com.evil.net/", false),
            ("https://accounts.google.com:8443/", false),
            ("http://accounts.google.com/", false),
            ("https://ads.google.com/", false),
        ] {
            let mut rig = Rig::playing();
            assert_eq!(rig.document(url).contains(&Effect::Browse(url.parse().unwrap())), !googles, "{url}");
        }
    }

    #[test]
    fn doors_that_lead_to_one_another_are_no_way_in() {
        let mut rig = Rig::new();
        rig.awaited(1);
        let doors = ["https://portal.example/", "https://accounts.google.com/ServiceLogin"];
        let failed = (0..2 * NOT_OPEN as usize).find_map(|n| {
            let mut fx = rig.tick();
            fx.extend(rig.document(doors[n % doors.len()]));
            fx.into_iter().find(|e| matches!(e, Effect::Fail(..) | Effect::Browse(_)))
        });
        assert!(matches!(failed, Some(Effect::Fail(None, _))), "{failed:?}");
    }

    #[test]
    fn a_song_loaded_to_wait_is_not_left_loading_by_a_page_that_fails() {
        let cue = PlayerCommand::Load { video_id: "lineaplay01".into(), play: false, start_ms: 9_000, load_id: 2 };
        // The page never opens.
        let mut rig = Rig::ready();
        rig.on(Event::Ended);
        rig.now.wants.loading = true;
        assert_eq!(rig.command(cue.clone()), [Effect::Open]);
        let after: Vec<_> = (0..NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close, Effect::Fail(Some(2), "ytmusic-offline")]);
        // Or it goes before it had the song, and so does the one after it.
        let mut rig = Rig::ready();
        rig.now.wants.loading = true;
        rig.command(cue);
        assert_eq!(rig.on(Event::Ended), [Effect::Open]);
        assert_eq!(rig.on(Event::Ended), [Effect::Close, Effect::Fail(Some(2), "ytmusic-crashed")]);
    }

    #[test]
    fn a_page_that_hangs_right_after_it_took_its_song_back_is_no_sleeper() {
        let mut rig = Rig::playing();
        rig.document("https://music.youtube.com/");
        rig.command(load(8));
        assert_eq!(rig.reads(Some(idle())), [Effect::Reload(8)]);
        assert!(rig.driver.listens());
        rig.command(load(9));
        let after: Vec<_> = (0..UNANSWERED).flat_map(|_| rig.tick()).filter(|fx| !matches!(fx, Effect::Read(_))).collect();
        assert_eq!(after, [Effect::Reload(9), Effect::Open], "at the end of its time, and not after a second");
    }

    #[test]
    fn out_of_the_mode_a_page_that_leaves_or_does_not_wake_up_only_goes() {
        let leave = |rig: &mut Rig| {
            (rig.now.wants.shown, rig.now.wants.plays) = (false, false);
            rig.command(PlayerCommand::Pause);
            rig.on(Event::Place(None));
        };
        let mut rig = Rig::asleep();
        rig.on(Event::Seen);
        leave(&mut rig);
        let after: Vec<_> = (0..2 * WAKES).flat_map(|_| rig.tick()).filter(|fx| !matches!(fx, Effect::Read(_))).collect();
        assert_eq!(after, [tell("only(true, [10, 10, 10, 10], false)"), Effect::Close], "it may still wake up, and nobody sees its clip");
        let mut rig = Rig::playing();
        leave(&mut rig);
        assert_eq!(rig.document("https://ads.example/offer"), [Effect::Close], "nobody followed it");
    }

    /// Reading the page as it comes up, with no player yet.
    fn rising() -> Option<Snapshot> {
        Some(Snapshot { ready: false, only: false, ..idle() })
    }

    #[test]
    fn nothing_is_said_to_a_page_with_no_player_and_what_is_wanted_then_goes_when_it_has_one() {
        let mut rig = Rig::playing();
        rig.document("https://music.youtube.com/");
        assert_eq!(rig.command(load(8)), [], "the page has nothing to load it in");
        for command in [PlayerCommand::Pause, PlayerCommand::Play, PlayerCommand::Seek { position_ms: 9_000 }] {
            assert_eq!(rig.command(command), []);
        }
        for _ in 0..30 {
            assert_eq!(rig.reads(rising()), []);
        }
        assert!(rig.reads(Some(idle())).contains(&Effect::Reload(8)));
    }

    #[test]
    fn a_song_asked_of_no_page_opens_one() {
        let mut rig = Rig::ready();
        assert_eq!(rig.on(Event::Ended), [Effect::Close]);
        rig.now.wants.plays = true;
        assert_eq!(rig.command(load(1)), [Effect::Open]);
    }

    #[test]
    fn a_page_that_hangs_and_is_paused_goes_with_nothing_said_and_a_play_opens_another() {
        let mut rig = Rig::playing();
        rig.turn();
        rig.now.wants.plays = false;
        rig.command(PlayerCommand::Pause);
        let after: Vec<_> = (0..UNANSWERED).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Move(None), Effect::Close]);
        rig.now.wants.plays = true;
        assert_eq!(rig.command(PlayerCommand::Play), [Effect::Reload(7), Effect::Open]);
    }

    #[test]
    fn out_of_the_mode_the_page_is_not_read_and_nothing_opens_it() {
        let mut rig = Rig::playing();
        (rig.now.wants.shown, rig.now.wants.plays) = (false, false);
        assert_eq!(rig.command(PlayerCommand::Pause), [tell("pause()")]);
        rig.on(Event::Place(None));
        assert!(!rig.driver.listens());
        assert_eq!(rig.on(Event::Seen), []);
        assert_eq!(rig.on(Event::Ended), [Effect::Close]);
        for looked_at in [Event::Seen, Event::Place(Some(CLIP)), Event::Rescaled, Event::Awaited] {
            assert_eq!(rig.on(looked_at.clone()), [], "{looked_at:?}");
        }
        assert!(!rig.driver.listens());
        // Back in the mode, whose failure is of the wait, and not of the song it had.
        rig.now.wants.shown = true;
        assert_eq!(rig.awaited(2), [Effect::Open]);
        let after: Vec<_> = (0..NOT_OPEN).flat_map(|_| rig.tick()).collect();
        assert_eq!(after, [Effect::Close, Effect::Fail(None, "ytmusic-offline")]);
    }

    #[test]
    fn a_page_nobody_listened_to_for_long_has_its_time_to_answer() {
        let mut rig = Rig::playing();
        (rig.now.wants.shown, rig.now.wants.plays) = (false, false);
        rig.command(PlayerCommand::Pause);
        rig.now.ms += 3_600_000;
        rig.now.wall_ms += 3_600_000;
        (rig.now.wants.shown, rig.now.wants.plays) = (true, true);
        assert_eq!(rig.awaited(2), []);
        assert_eq!(rig.tick().len(), 1, "it is read, and nothing else");
        assert_eq!(rig.tick(), []);
    }

    #[test]
    fn a_page_that_reloads_again_and_again_is_given_up() {
        let mut rig = Rig::playing();
        for load_id in 8.. {
            let fx = rig.document("https://music.youtube.com/");
            if rig.driver.page == Page::None {
                assert_eq!((load_id, fx), (8 + u64::from(DOCUMENTS) - 1, vec![Effect::Close, Effect::Fail(Some(load_id - 1), "ytmusic-crashed")]), "and its song is not asked for again");
                break;
            }
            assert!(fx.ends_with(&[Effect::Reload(load_id - 1)]), "{fx:?}");
            // As the player answers that.
            rig.command(load(load_id));
            assert_eq!(rig.reads(Some(idle())), [Effect::Reload(load_id)]);
            rig.command(load(load_id));
        }
        // With nothing wanted playing it goes with nothing said, until it is looked at.
        let mut rig = Rig::playing();
        rig.now.wants.plays = false;
        let fx: Vec<_> = (0..=DOCUMENTS).flat_map(|_| rig.document("https://music.youtube.com/")).collect();
        assert_eq!(fx, [Effect::Move(None), Effect::Close]);
        assert_eq!(rig.on(Event::Seen), [Effect::Open]);
    }

    #[test]
    fn a_song_that_plays_for_a_while_or_is_asked_for_again_starts_the_count_of_documents() {
        let again = |between: fn(&mut Rig)| {
            let mut rig = Rig::playing();
            for _ in 0..5 * DOCUMENTS {
                rig.document("https://music.youtube.com/");
                if rig.driver.page == Page::None {
                    break;
                }
                rig.reads(Some(idle()));
                rig.command(load(7));
                between(&mut rig);
            }
            rig.driver.page
        };
        assert_eq!(again(|rig| rig.now.wants.orders += 1), Page::Ready);
        assert_eq!(again(|rig| (0..=PLAYED_MS / READ_MS).for_each(|_| drop(rig.reads(Some(snapshot()))))), Page::Ready);
        // A second of music at a time is no music.
        assert_eq!(again(|rig| (0..4).for_each(|_| drop(rig.reads(Some(snapshot()))))), Page::None);
    }

    /// Every state against everything that can happen: a row for each event, a column for each state.
    #[test]
    fn the_whole_table() {
        use Page::{Asleep, Away, Called, Opening, Ready, Rising};
        const NO: Do = Do::Nothing;
        const OFF: Do = Do::Lose("ytmusic-offline");
        const ODD: Do = Do::Lose("ytmusic-changed");
        const DEAD: Do = Do::Replace("ytmusic-crashed");
        let comes = Do::Comes;
        let states = [Page::None, Opening, Away, Rising, Ready, Asleep, Called];
        let table = [
            (Happens::Wanted, [Do::Open, NO, NO, NO, Do::Tell, Do::CallAndTell, Do::Tell]),
            (Happens::Told, [NO, NO, NO, NO, Do::Tell, Do::Tell, Do::Tell]),
            (Happens::Needed, [Do::Open, NO, NO, NO, NO, Do::Now(Called), NO]),
            (Happens::Document(Of::Page), [NO, comes(Rising), comes(Rising), comes(Rising), comes(Rising), comes(Rising), comes(Rising)]),
            (Happens::Document(Of::Google), [NO, comes(Away), comes(Away), comes(Away), comes(Away), comes(Away), comes(Away)]),
            (Happens::Document(Of::Consent), [NO, Do::Asks, Do::Asks, Do::Asks, Do::Asks, Do::Asks, Do::Asks]),
            (Happens::Document(Of::Others), [NO, comes(Opening), comes(Opening), comes(Opening), Do::Leaves, Do::Leaves, Do::Leaves]),
            (Happens::Ended, [NO, DEAD, DEAD, DEAD, DEAD, DEAD, DEAD]),
            (Happens::Spoke, [NO, Do::Now(Ready), Do::Now(Ready), Do::Now(Ready), Do::Now(Ready), Do::Now(Ready), Do::Now(Ready)]),
            (Happens::Silent, [NO, OFF, ODD, ODD, DEAD, NO, Do::OpenIfWanted]),
            (Happens::Strange, [NO, Do::Replace("ytmusic-offline"), NO, Do::Replace("ytmusic-offline"), NO, NO, NO]),
            (Happens::Renewed, [NO, Do::OpenIfWanted, Do::OpenIfWanted, Do::OpenIfWanted, Do::OpenIfWanted, Do::OpenIfWanted, Do::OpenIfWanted]),
        ];
        for (happens, row) in table {
            for (page, expected) in states.into_iter().zip(row) {
                assert_eq!(what(page, happens), expected, "{happens:?} to a page that is {page:?}");
            }
        }
        // Nothing is ever said to a page with no player, and every state but these two has an end.
        assert_eq!(states.map(silence), [None, Some(NOT_OPEN), Some(NOT_OPEN), Some(NOT_OPEN), Some(UNANSWERED), None, Some(WAKES)]);
    }

    /// Every state, everything that can come, and everything the player can want: whoever waits is told in the end, and
    /// nobody who wants nothing gets a page.
    #[test]
    fn nobody_is_left_waiting_and_no_page_opens_for_nobody() {
        use Page::{Asleep, Away, Called, Opening, Ready, Rising};
        let flags = |bits: usize| -> [bool; 9] { std::array::from_fn(|n| bits >> n & 1 == 1) };
        let url = |url: &str| url.parse::<Url>().unwrap();
        let events = [
            Event::Command(load(8)),
            Event::Command(PlayerCommand::Play),
            Event::Command(PlayerCommand::Seek { position_ms: 9_000 }),
            Event::Command(PlayerCommand::Pause),
            Event::Command(PlayerCommand::Stop),
            Event::Place(Some(CLIP)),
            Event::Place(None),
            Event::Rescaled,
            Event::Document(url("https://music.youtube.com/")),
            Event::Document(url("https://accounts.google.com/ServiceLogin")),
            Event::Document(url("https://consent.youtube.com/m")),
            Event::NothingComes,
            Event::Document(url("https://ads.example/offer")),
            Event::Ended,
            Event::Renewed,
            Event::Prepare,
            Event::Awaited,
            Event::Seen,
            Event::Unheard,
            Event::Cut,
            Event::SoundGone,
            Event::Look,
            Event::Tick,
            Event::Answer { turn: 0, page: None },
            Event::Answer { turn: 0, page: Some(idle()) },
            Event::Answer { turn: 0, page: Some(snapshot()) },
        ];
        let mut tried = 0;
        for (page, event, bits) in [Page::None, Opening, Away, Rising, Ready, Asleep, Called].into_iter().flat_map(|page| events.iter().flat_map(move |event| (0..512).map(move |bits| (page, event, bits)))) {
            let [plays, loading, awaits, shown, has_song, retried, adrift, may_sleep, waited] = flags(bits);
            let mut rig = Rig::new();
            rig.now.wants = Wants { plays, loading, awaits: awaits.then_some(1), shown, ..Wants::default() };
            rig.now.waited = waited;
            let is_due = plays || loading || awaits;
            let is_order = matches!(event, Event::Command(PlayerCommand::Load { .. } | PlayerCommand::Play | PlayerCommand::Seek { .. }));
            // The player wants nothing with its mode closed. It is due something of no page, or of one that sleeps, only as
            // it says so; and it plays, or loads, what the driver was given.
            if is_due && !shown
                || is_due && matches!(page, Page::None | Asleep) && !(is_order || matches!(event, Event::Awaited))
                || matches!(event, Event::Awaited) && !awaits
                || (plays || loading) && !awaits && !has_song && !matches!(event, Event::Command(PlayerCommand::Load { .. }))
                || matches!(event, Event::Command(PlayerCommand::Load { .. } | PlayerCommand::Play)) && !is_due
                || matches!(event, Event::Command(PlayerCommand::Seek { .. })) && !shown
                || matches!(event, Event::Command(PlayerCommand::Play | PlayerCommand::Seek { .. })) && !has_song
                || matches!(event, Event::Command(PlayerCommand::Stop)) && is_due
                || matches!((page, &event), (Page::None, Event::Answer { .. })) // of a turn long gone
                // Who waits for the page itself says so first, and is told as it closes.
                || waited && matches!(page, Page::None | Asleep) && *event != Event::Prepare
                || is_due && may_sleep && matches!(page, Opening | Away | Rising)
            {
                continue;
            }
            tried += 1;
            let driver = &mut rig.driver;
            (driver.page, driver.load, driver.retried, driver.adrift, driver.may_sleep) = (page, has_song.then_some(7), retried, adrift, may_sleep);
            (driver.listens, driver.asked) = (true, matches!(event, Event::Answer { .. }).then_some(driver.load));
            let case = format!("{event:?} to {page:?}, wanting {:?}; waited for: {waited}; song: {has_song}, retried: {retried}, adrift: {adrift}, may sleep: {may_sleep}", rig.now.wants);
            let mut fx = rig.on(event.clone());
            // From here on the page says nothing: no longer than two pages that do not open, and what comes before them.
            let (mut heard, mut load_id) = (0, 8);
            for _ in 0..3 * NOT_OPEN {
                // The player gives a song that is to be asked for again at once, in its mode.
                while let Some(at) = fx[heard..].iter().position(|e| matches!(e, Effect::Reload(_))) {
                    (heard, load_id) = (heard + at + 1, load_id + 1);
                    if shown {
                        fx.extend(rig.command(load(load_id)));
                    }
                }
                if fx.iter().any(|e| matches!(e, Effect::Fail(..))) {
                    // The player waits no more. Who waits for the page itself is not told by its failure.
                    (rig.now.wants.plays, rig.now.wants.loading, rig.now.wants.awaits) = (false, false, None);
                    if !rig.now.waited {
                        break;
                    }
                }
                rig.now.waited &= !fx.iter().any(|e| matches!(e, Effect::Close | Effect::Up(_)));
                fx.extend(rig.tick());
            }
            let told = fx.iter().any(|e| matches!(e, Effect::Fail(..)));
            assert_eq!(told, is_due, "{case}: {fx:?}");
            assert!(!waited || fx.iter().any(|e| matches!(e, Effect::Close | Effect::Up(_))), "{case}: {fx:?}");
            assert!(fx.iter().filter(|e| matches!(e, Effect::Open)).count() <= 3, "{case}: {fx:?}");
            if !is_due {
                assert!(!rig.driver.listens(), "{case}: for ever");
            }
            let wanted = is_due || waited || shown && (has_song || adrift) || matches!(event, Event::Prepare);
            assert!(wanted || !fx.iter().any(|e| matches!(e, Effect::Open | Effect::Browse(_))), "{case}: {fx:?}");
        }
        assert!(tried > 5_000, "{tried}");
    }

    #[test]
    fn a_page_that_hangs_as_it_plays_is_no_sleeper() {
        let mut rig = Rig::playing();
        rig.turn();
        let mut fx = Vec::new();
        for _ in 0..UNANSWERED {
            fx.extend(rig.on(Event::Seen));
            fx.extend(rig.on(Event::Place(Some(CLIP))));
            fx.extend(rig.tick());
        }
        assert_eq!(fx, [Effect::Move(None), Effect::Reload(7), Effect::Open]);
    }
}
