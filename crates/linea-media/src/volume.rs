//! The volume of the app that plays, on the systems where the reader of what plays has none of its own (the Mac and
//! Windows): read off the way of everybody, and changed when the person asks. Which apps take one is a fixed table of each
//! system's; how it is read and written, and whether the system tells of a change or it has to be looked at, is its
//! [`Mixer`]'s.
#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use linea_core::playback::Loudness;

use crate::latest::now_ms;
use crate::wake::Wake;

/// How often an app that did not answer is asked again.
const AGAIN_MS: u64 = 1_000;

/// What an app says of its volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    At(u8),
    /// The system would ask the person first (the Mac's alone does).
    #[cfg_attr(windows, allow(dead_code))]
    Unasked,
    /// It has none for Linea: the person said no, or it has no sound open.
    Closed,
    /// It did not answer: the last one it said holds.
    Silent,
}

/// The volume may be another: to be called from any thread.
pub(crate) type Notice = Arc<dyn Fn() + Send + Sync>;

/// One system's way to the volume of an app.
pub(crate) trait Mixer: Send + Sync + 'static {
    /// The app, as the system finds it.
    type App: Clone + PartialEq + Send + 'static;
    /// What hears the system tell of a change, for as long as it is kept.
    type Ears: Default;
    /// Has `notice` called at whatever may change how loud `app` is, in the place of what `ears` heard until now. Before
    /// each reading, so that nothing goes by between the two. Whether it is heard.
    fn listen(&self, _app: &Self::App, _notice: &Notice, _ears: &mut Self::Ears) -> bool {
        true
    }
    /// How often the volume is read besides, while the window is on the screen, of an app that `plays` or is paused; `None`
    /// where the system tells of every change.
    fn every_ms(plays: bool) -> Option<u64>;
    /// How loud it is. It never asks the person anything.
    fn read(&self, app: &Self::App) -> Reading;
    /// The same, for a person who just used the volume: the one that may have the system ask them, for as long as they take.
    fn ask(&self, app: &Self::App) -> Reading {
        self.read(app)
    }
    /// Plays this loud from now on, 0 (mute) to 100. It never asks the person anything. Whether it took it.
    fn write(&self, app: &Self::App, percent: u8) -> bool;
}

/// The app whose track the clock follows, where it is one that takes a volume, and whether it plays.
pub(crate) type Who<A> = Box<dyn Fn() -> Option<(A, bool)> + Send + Sync>;

struct State<A> {
    app: Option<A>,
    known: Option<Loudness>,
    /// When it was last read; `None`: it is to be read now.
    read_at: Option<u64>,
    /// The last reading had no answer, or the system is not heard.
    silent: bool,
    /// One more at each thing the person asks: a read that began before it says how it was, and is dropped.
    asked: u64,
}

pub(crate) struct Volume<M: Mixer> {
    mixer: M,
    who: Who<M::App>,
    state: Mutex<State<M::App>>,
}

impl<M: Mixer> Volume<M> {
    pub(crate) fn new(mixer: M, who: Who<M::App>) -> Self {
        Self { mixer, who, state: Mutex::new(State { app: None, known: None, read_at: None, silent: false, asked: 0 }) }
    }

    fn lock(&self) -> MutexGuard<'_, State<M::App>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The system said something of it.
    fn noticed(&self) {
        self.lock().read_at = None;
    }

    /// Reads it when it is time to, at `now_ms`, and says how long until the next time by itself, if any.
    fn look(&self, now_ms: u64, seen: bool, notice: &Notice, ears: &mut M::Ears) -> Option<Duration> {
        let who = (self.who)();
        let mut state = self.lock();
        let app = who.as_ref().map(|(app, _)| app);
        if state.app.as_ref() != app {
            *state = State { app: app.cloned(), known: None, read_at: None, silent: false, asked: state.asked + 1 };
        }
        let Some((app, plays)) = who else {
            *ears = M::Ears::default();
            return None;
        };
        // From the last read, so that one that begins to play is not left to the pace of the paused.
        let next = |state: &State<M::App>| {
            let every = if state.silent { Some(AGAIN_MS) } else { M::every_ms(plays) };
            let read_at = state.read_at.map_or(0, |read_at| now_ms.saturating_sub(read_at));
            every.filter(|_| seen).map(|every| Duration::from_millis(every.saturating_sub(read_at)))
        };
        if state.read_at.is_some() && next(&state) != Some(Duration::ZERO) {
            return next(&state);
        }
        state.read_at = Some(now_ms);
        let asked = state.asked;
        drop(state);
        let hears = self.mixer.listen(&app, notice, ears);
        let reading = self.mixer.read(&app);
        let mut state = self.lock();
        if state.asked == asked {
            settle(&mut state, reading);
        }
        state.silent |= !hears;
        next(&state)
    }

    /// What is known of `app`: nothing, when it is not the one that was last looked at.
    pub(crate) fn of(&self, app: &M::App) -> Option<Loudness> {
        let state = self.lock();
        (state.app.as_ref() == Some(app)).then_some(state.known).flatten()
    }

    /// The app of now and what is known of it.
    fn known(&self) -> Option<(M::App, Loudness)> {
        let (app, _) = (self.who)()?;
        let known = self.of(&app)?;
        Some((app, known))
    }

    #[cfg(test)]
    fn get(&self) -> Option<Loudness> {
        self.known().map(|(_, known)| known)
    }

    /// For the person who used it ([`Mixer::ask`]): how loud it is.
    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn ask(&self) -> Option<u8> {
        let app = match self.known()? {
            (_, Loudness::At(percent)) => return Some(percent),
            (app, Loudness::Unasked) => app,
        };
        let reading = self.mixer.ask(&app);
        self.learnt(&app, reading);
        if let Reading::At(percent) = reading { Some(percent) } else { None }
    }

    /// Plays this loud from now on, where the level is known: it asks the person nothing.
    pub(crate) fn set(&self, percent: u8) -> bool {
        let percent = percent.min(100);
        let Some((app, Loudness::At(_))) = self.known() else { return false };
        self.lock().asked += 1;
        let took = self.mixer.write(&app, percent);
        if took {
            self.learnt(&app, Reading::At(percent));
        }
        took
    }

    /// What came of something the person asked of `app`, which may not be the one that plays any more.
    fn learnt(&self, app: &M::App, reading: Reading) {
        let mut state = self.lock();
        state.asked += 1;
        if state.app.as_ref() == Some(app) {
            settle(&mut state, reading);
        }
    }
}

fn settle<A>(state: &mut State<A>, reading: Reading) {
    state.silent = reading == Reading::Silent;
    state.known = match reading {
        Reading::At(percent) => Some(Loudness::At(percent.min(100))),
        Reading::Unasked => Some(Loudness::Unasked),
        Reading::Closed => None,
        Reading::Silent => state.known,
    };
}

/// A [`Volume`] and the thread that reads it, which ends with it.
pub(crate) struct Kept<M: Mixer> {
    pub(crate) volume: Arc<Volume<M>>,
    /// To be rung whenever another app may have the track, or it plays or stops.
    pub(crate) wake: Wake,
}

impl<M: Mixer> Kept<M> {
    pub(crate) fn start(mixer: M, who: Who<M::App>, wake: Wake) -> Self {
        let volume = Arc::new(Volume::new(mixer, who));
        let (reads, waits) = (volume.clone(), wake.clone());
        let spawned = std::thread::Builder::new().name("linea-media-volume".into()).spawn(move || {
            let notice: Notice = {
                let (told, wake) = (Arc::downgrade(&reads), waits.clone());
                Arc::new(move || {
                    if let Some(told) = told.upgrade() {
                        told.noticed();
                        wake.ring();
                    }
                })
            };
            let mut ears = M::Ears::default();
            while !waits.over() {
                let began = Instant::now();
                let next = reads.look(now_ms(), waits.seen(), &notice, &mut ears);
                waits.wait(began, next);
            }
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start the reader of the volume");
        }
        Self { volume, wake }
    }
}

impl<M: Mixer> Drop for Kept<M> {
    fn drop(&mut self) {
        self.wake.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Desk {
        says: Mutex<Option<Reading>>,
        /// What the person answers the system.
        answers: Mutex<Option<Reading>>,
        did: Mutex<Vec<String>>,
        /// Runs in the middle of a read.
        meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }
    impl Desk {
        fn did(&self) -> Vec<String> {
            std::mem::take(&mut self.did.lock().unwrap())
        }
        fn note(&self, what: String) {
            self.did.lock().unwrap().push(what);
        }
    }
    impl Mixer for Arc<Desk> {
        type App = &'static str;
        type Ears = ();
        fn every_ms(plays: bool) -> Option<u64> {
            Some(if plays { 1_000 } else { 5_000 })
        }
        fn read(&self, app: &&'static str) -> Reading {
            self.note(format!("read {app}"));
            let says = self.says.lock().unwrap().unwrap_or(Reading::Silent);
            let meanwhile = self.meanwhile.lock().unwrap().take();
            if let Some(happens) = meanwhile {
                happens();
            }
            says
        }
        fn ask(&self, app: &&'static str) -> Reading {
            self.note(format!("ask {app}"));
            let answer = self.answers.lock().unwrap().unwrap_or(Reading::Closed);
            *self.says.lock().unwrap() = Some(answer);
            answer
        }
        fn write(&self, app: &&'static str, percent: u8) -> bool {
            self.note(format!("write {app} {percent}"));
            *self.says.lock().unwrap() = Some(Reading::At(percent));
            true
        }
    }

    type Playing = Arc<Mutex<Option<(&'static str, bool)>>>;
    fn rig(says: Reading) -> (Arc<Desk>, Playing, Arc<Volume<Arc<Desk>>>) {
        let desk = Arc::new(Desk { says: Mutex::new(Some(says)), ..Desk::default() });
        let plays: Playing = Arc::new(Mutex::new(Some(("a", true))));
        let who = plays.clone();
        let volume = Arc::new(Volume::new(desk.clone(), Box::new(move || *who.lock().unwrap())));
        (desk, plays, volume)
    }
    fn look<M: Mixer>(volume: &Volume<M>, now: u64) -> Option<Duration> {
        let silence: Notice = Arc::new(|| {});
        volume.look(now, true, &silence, &mut M::Ears::default())
    }
    use Loudness::{At, Unasked};

    /// A system that tells of every change: who listens to it, and to which app.
    #[derive(Clone, Default)]
    struct Told {
        desk: Arc<Desk>,
        notice: Arc<Mutex<Option<(&'static str, Notice)>>>,
        deaf: Arc<Mutex<bool>>,
    }
    impl Mixer for Told {
        type App = &'static str;
        type Ears = Option<&'static str>;
        fn read(&self, app: &&'static str) -> Reading {
            Mixer::read(&self.desk, app)
        }
        fn write(&self, app: &&'static str, percent: u8) -> bool {
            Mixer::write(&self.desk, app, percent)
        }
        fn listen(&self, app: &&'static str, notice: &Notice, ears: &mut Option<&'static str>) -> bool {
            *ears = Some(app);
            *self.notice.lock().unwrap() = Some((app, notice.clone()));
            !*self.deaf.lock().unwrap()
        }
        fn every_ms(_plays: bool) -> Option<u64> {
            None
        }
    }

    #[test]
    fn where_the_system_tells_of_a_change_it_is_read_then_alone() {
        let told = Told::default();
        *told.desk.says.lock().unwrap() = Some(Reading::At(40));
        let plays: Playing = Arc::new(Mutex::new(Some(("a", true))));
        let who = plays.clone();
        let volume = Volume::new(told.clone(), Box::new(move || *who.lock().unwrap()));
        let (silence, mut ears): (Notice, _) = (Arc::new(|| {}), None);
        let mut look = |now, seen| volume.look(now, seen, &silence, &mut ears);
        assert_eq!([look(0, true), look(1_000, true), look(60_000, false)], [None; 3]);
        assert_eq!((told.desk.did(), volume.get()), (vec!["read a".to_string()], Some(At(40))));
        // Turned in the player itself, seen or not.
        *told.desk.says.lock().unwrap() = Some(Reading::At(15));
        volume.noticed();
        assert_eq!((look(60_100, false), volume.get()), (None, Some(At(15))));
        // One that does not answer, or a system that is not heard, is asked again.
        *told.desk.says.lock().unwrap() = Some(Reading::Silent);
        volume.noticed();
        assert_eq!((look(61_000, true), look(61_400, true)), (Some(Duration::from_millis(AGAIN_MS)), Some(Duration::from_millis(600))));
        (*told.desk.says.lock().unwrap(), *told.deaf.lock().unwrap()) = (Some(Reading::At(20)), true);
        assert_eq!((look(62_000, true), volume.get()), (Some(Duration::from_millis(AGAIN_MS)), Some(At(20))));
        *told.deaf.lock().unwrap() = false;
        assert_eq!(look(63_000, true), None);
        // Another app is heard as soon as it has the track, and nobody once none has.
        *plays.lock().unwrap() = Some(("b", true));
        look(63_100, true);
        assert_eq!(told.notice.lock().unwrap().as_ref().unwrap().0, "b");
        *plays.lock().unwrap() = None;
        look(63_200, true);
        assert_eq!(ears, None);
    }

    #[test]
    fn a_volume_nobody_sees_is_not_looked_at_and_is_as_the_window_comes_back() {
        let (desk, plays, volume) = rig(Reading::At(40));
        let kept = Kept { volume: volume.clone(), wake: Wake::default() };
        let silence: Notice = Arc::new(|| {});
        let look = |now, seen| volume.look(now, seen, &silence, &mut ());
        assert_eq!(look(0, true), Some(Duration::from_millis(1_000)));
        assert_eq!((look(60_000, false), desk.did().len()), (None, 1));
        assert_eq!((look(60_100, true), desk.did().len()), (Some(Duration::from_millis(1_000)), 1));
        *plays.lock().unwrap() = Some(("a", false));
        assert_eq!(look(60_200, true), Some(Duration::from_millis(4_900)), "paused, and slower");
        drop(kept);
    }

    /// The thread itself: what the system says is read at once, and with nothing said nothing is.
    #[test]
    fn the_thread_reads_as_it_is_told_to() {
        let told = Told::default();
        *told.desk.says.lock().unwrap() = Some(Reading::At(40));
        let kept = Kept::start(told.clone(), Box::new(|| Some(("a", true))), Wake::default());
        let until = |level| (0..100).any(|_| kept.volume.get() == Some(At(level)) || { std::thread::sleep(Duration::from_millis(20)); false });
        assert!(until(40));
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(told.desk.did().len(), 1, "nothing was said");
        *told.desk.says.lock().unwrap() = Some(Reading::At(70));
        let notice = told.notice.lock().unwrap().clone().unwrap().1;
        notice();
        assert!(until(70));
        drop(kept);
        notice(); // from a system that still has it to say
    }

    #[test]
    fn it_is_read_at_once_then_each_second_and_slower_while_paused() {
        let (desk, plays, volume) = rig(Reading::At(40));
        assert_eq!(volume.get(), None);
        for now in [0, 250, 750, 1_000, 1_250, 2_000] {
            look(&volume, now);
        }
        assert_eq!((volume.get(), desk.did().len()), (Some(At(40)), 3));
        *plays.lock().unwrap() = Some(("a", false));
        for now in [3_000, 4_000, 7_750, 8_000] {
            look(&volume, now);
        }
        assert_eq!(desk.did().len(), 1);
        // It plays again: a second after the last one, not five.
        *plays.lock().unwrap() = Some(("a", true));
        look(&volume, 8_750);
        assert_eq!(desk.did().len(), 1);
        // Another one: at once, and nothing of the last is said of it.
        *desk.says.lock().unwrap() = Some(Reading::Silent);
        *plays.lock().unwrap() = Some(("b", true));
        assert_eq!((volume.get(), volume.of(&"a"), volume.of(&"b")), (None, Some(At(40)), None));
        look(&volume, 8_800);
        assert_eq!((desk.did(), volume.get()), (vec!["read b".to_string()], None));
        *plays.lock().unwrap() = None;
        look(&volume, 9_500);
        assert_eq!((desk.did().len(), volume.get()), (0, None));
    }

    #[test]
    fn an_app_that_does_not_answer_keeps_its_last_and_one_with_no_sound_has_none() {
        let (desk, _, volume) = rig(Reading::At(40));
        look(&volume, 0);
        *desk.says.lock().unwrap() = Some(Reading::Silent);
        look(&volume, 1_000);
        assert_eq!(volume.get(), Some(At(40)));
        *desk.says.lock().unwrap() = Some(Reading::Closed);
        look(&volume, 2_000);
        assert_eq!((volume.get(), volume.set(10), volume.ask()), (None, false, None));
    }

    #[test]
    fn the_person_is_asked_only_as_they_use_it_and_once() {
        let (desk, _, volume) = rig(Reading::Unasked);
        for now in [0, 1_000, 2_000] {
            look(&volume, now);
        }
        assert_eq!(volume.get(), Some(Unasked));
        assert!(!volume.set(30), "nor is it changed before that");
        assert!(desk.did().iter().all(|did| did == "read a"), "nothing was asked by itself");
        *desk.answers.lock().unwrap() = Some(Reading::At(62));
        assert_eq!((volume.ask(), volume.get(), volume.ask()), (Some(62), Some(At(62)), Some(62)));
        assert!(volume.set(30) && volume.set(130));
        assert_eq!((desk.did(), volume.get()), (vec!["ask a".to_string(), "write a 30".to_string(), "write a 100".to_string()], Some(At(100))));
    }

    #[test]
    fn a_no_is_a_player_with_no_volume_until_the_person_changes_it_in_the_settings() {
        let (desk, _, volume) = rig(Reading::Unasked);
        look(&volume, 0);
        assert_eq!((volume.ask(), volume.get()), (None, None));
        assert_eq!((volume.set(30), volume.ask()), (false, None), "and is not asked again");
        assert_eq!(desk.did(), ["read a", "ask a"]);
        look(&volume, 1_000);
        assert_eq!(volume.get(), None);
        *desk.says.lock().unwrap() = Some(Reading::At(55));
        look(&volume, 2_000);
        assert_eq!(volume.get(), Some(At(55)));
    }

    #[test]
    fn a_read_that_began_before_what_the_person_asked_is_dropped() {
        let (desk, plays, volume) = rig(Reading::At(40));
        look(&volume, 0);
        let asks = volume.clone();
        *desk.meanwhile.lock().unwrap() = Some(Box::new(move || assert!(asks.set(90))));
        look(&volume, 1_000);
        assert_eq!(volume.get(), Some(At(90)));
        // Nor is what the app before it said told of the one that plays now.
        let (other, looks) = (plays.clone(), volume.clone());
        *desk.meanwhile.lock().unwrap() = Some(Box::new(move || {
            *other.lock().unwrap() = Some(("b", true));
            look(&looks, 2_000);
        }));
        *desk.says.lock().unwrap() = Some(Reading::At(15));
        look(&volume, 2_000);
        assert_eq!(volume.get(), Some(At(15)));
        assert_eq!(desk.did().last().unwrap(), "read b");
    }
}
