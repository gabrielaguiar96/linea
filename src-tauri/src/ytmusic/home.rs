//! Linea's Home: the shelves YouTube Music gives the page, as the screen shows them. The last ones are kept on disk, so the
//! screen has them at once (`fresh: false`), and new ones are asked for as it opens. What is said of it in the log never
//! has a title.
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use linea_core::player::QueueItem;
use linea_core::youtube::home::{sections, shelves, HomeShelf, Section};
use linea_core::disk::write_whole;
use linea_core::youtube::{radio, SearchResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, watch};
use tokio::time::MissedTickBehavior;

use super::{Engine, Order, Waits};
use crate::app_state::AppContext;

/// A [`HomeState`], only to `main`, at every change.
pub const HOME_EVENT: &str = "linea://music-home";
/// Opened again after this long, new shelves are asked for.
const STALE_MS: u64 = 30 * 60 * 1000;
/// Shelves this old give their place to new ones even on the screen (`outdated`).
const OLD_MS: u64 = 12 * 60 * 60 * 1000;
/// The most the first shelves are waited for, whatever becomes of each ask: the page came with them 1.2 to 3.4 s after it
/// opened (measured), and asks for them again by itself while there are none (`HOME_AGAIN_MS` in `page.js`): three times in
/// this wait, since with an account the first ones may get no answer.
const FIRST_SHELVES: Duration = Duration::from_secs(10);
/// One that is no use, or an ask that failed at once, is not asked for again sooner than this after the ask before.
const HOME_AGAIN: Duration = Duration::from_secs(3);
/// The next shelves are the page's own next ask, which it makes once.
const MORE_ANSWER: Duration = Duration::from_secs(10);

/// How long after the next shelves did not come for the `failures`th time in a row they may be asked for again: each ask
/// may open a page or two.
fn more_again_ms(failures: u32) -> u64 {
    (3_000 << failures.saturating_sub(1).min(5)).min(60_000)
}

/// What the screen shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeState {
    pub shelves: Vec<HomeShelf>,
    /// How many of them came at each time: what is on the screen stays where it is as more come (`rowsOf`).
    pub parts: Vec<usize>,
    pub signed_in: bool,
    /// They came since the app started; `false`: they are the last run's, or there are none.
    pub fresh: bool,
    /// There are more to ask for ([`more`]).
    pub more: bool,
    /// The last ask failed: `"network" | "changed" | "consent"` (YouTube asks for the person's consent first). What was
    /// there stays.
    pub error: Option<&'static str>,
    /// The person signed out, and what the sites keep did not go: the account is still there.
    pub still_in: bool,
    /// What shows is over [`OLD_MS`] old, and a new Home waits: a screen its person did nothing to yet shows it now.
    pub outdated: bool,
}

/// The Home as the page is told of it, by the event or as the answer to its ask: the two go by ways of their own, and one
/// that was made first may come last. The number says which is the newest.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeNews {
    seq: u64,
    #[serde(flatten)]
    state: HomeState,
}

/// Some shelves, as the page answered.
#[derive(Debug, Clone, PartialEq)]
struct Came {
    shelves: Vec<HomeShelf>,
    /// What the answer was made of ([`Section`]).
    sections: Vec<Section>,
    signed_in: bool,
    more: bool,
    /// The first of the page's Home, and not what comes after them.
    first: bool,
}

/// What is kept on disk: the first shelves alone.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    signed_in: bool,
    shelves: Vec<HomeShelf>,
    /// When they came; `None`: an older Linea kept them.
    #[serde(default)]
    came_ms: Option<u64>,
}

/// A Home on the screen, or to be.
#[derive(Debug, Clone, Default, PartialEq)]
struct Shelves {
    shelves: Vec<HomeShelf>,
    parts: Vec<usize>,
    /// How many of them another page gave, before the one that goes on with them.
    before: usize,
    came_ms: Option<u64>,
}

impl Shelves {
    fn first(shelves: Vec<HomeShelf>, came_ms: Option<u64>) -> Self {
        Self { parts: vec![shelves.len()], shelves, before: 0, came_ms }
    }

    /// The ones after them. `first`: of a page that is not the one those came from, which begins its Home again; what is
    /// there already stays where it is.
    fn add(&mut self, mut more: Vec<HomeShelf>, first: bool) {
        if first {
            self.before = self.shelves.len();
        }
        more.retain(|new| !self.shelves[..self.before].iter().any(|shelf| shelf.title == new.title));
        self.parts.push(more.len());
        self.shelves.extend(more);
    }
}

#[derive(Default)]
struct Inner {
    /// The last number the page was given ([`HomeNews`]).
    seq: u64,
    /// What shows, but for its shelves, which are `shown`'s.
    state: HomeState,
    shown: Shelves,
    /// A newer Home than the one that shows: it waits for the next time the screen opens ([`Home::shows_next`]), or what
    /// a person looks at would change under their eyes.
    next: Option<Shelves>,
    /// When the last Home came.
    came_ms: Option<u64>,
    /// What the Home that is there was made of, as it came.
    sections: Vec<Section>,
    /// An ask is on its way: one at a time.
    asking: bool,
    /// Whose Home it is: it goes up as the account changes, and what was asked for before then is given up
    /// ([`Home::while_of`]).
    turn: watch::Sender<u64>,
    /// How many times in a row the next shelves did not come, and when they may be asked for again.
    failures: u32,
    more_from_ms: u64,
}

impl Inner {
    fn whole(&self) -> HomeState {
        HomeState { shelves: self.shown.shelves.clone(), parts: self.shown.parts.clone(), ..self.state.clone() }
    }
}

pub struct Home {
    file: PathBuf,
    inner: Mutex<Inner>,
    /// How many lists were asked to play: only the last one does.
    lists: AtomicU64,
}

impl Home {
    /// With what `file` keeps from the last run, if that can be read.
    pub fn new(file: PathBuf) -> Self {
        let kept: Option<Kept> = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let (state, shown) = kept.map_or_else(Default::default, |Kept { signed_in, shelves, came_ms }| (HomeState { signed_in, ..HomeState::default() }, Shelves::first(shelves, came_ms)));
        Self { file, inner: Mutex::new(Inner { state, shown, ..Inner::default() }), lists: AtomicU64::new(0) }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An album, a playlist or a mix is asked to play: its number, for [`is_last`](Self::is_last).
    pub fn opens_list(&self) -> u64 {
        self.lists.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn is_last(&self, list: u64) -> bool {
        self.lists.load(Ordering::SeqCst) == list
    }

    fn news(&self) -> HomeNews {
        let mut inner = self.inner();
        inner.seq += 1;
        HomeNews { seq: inner.seq, state: inner.whole() }
    }

    pub fn state(&self) -> HomeState {
        self.inner().whole()
    }

    /// What the Home is made of, in types and counts: `linea-ctl home`.
    #[cfg(feature = "control")]
    pub fn made_of(&self) -> Value {
        let Inner { state, shown, next, sections, asking, .. } = &*self.inner();
        let shelves: Vec<usize> = shown.shelves.iter().map(|shelf| shelf.items.len()).collect();
        serde_json::json!({ "signedIn": state.signed_in, "fresh": state.fresh, "more": state.more, "asking": asking, "error": state.error, "shelves": shelves, "parts": shown.parts, "next": next.is_some(), "sections": sections })
    }

    /// The screen opens: nobody saw what showed go, so the newer one shows.
    fn shows_next(&self) {
        let mut inner = self.inner();
        if let Some(next) = inner.next.take() {
            inner.shown = next;
            inner.state.outdated = false;
        }
    }

    /// The screen opens, or its person asks again: whether new shelves are to be asked for now. What went wrong before is
    /// said until they come.
    fn opens(&self, now_ms: u64) -> Option<u64> {
        let mut inner = self.inner();
        let due = inner.state.error.is_some() || inner.came_ms.is_none_or(|came| now_ms.saturating_sub(came) >= STALE_MS);
        if inner.asking || !due {
            return None;
        }
        inner.asking = true;
        let turn = *inner.turn.borrow();
        Some(turn)
    }

    /// What comes of `asks`, of this `turn`; `None` as soon as the turn is another. The page has one place for each kind of
    /// ask: one of an old turn would take it from the new one's.
    async fn while_of<T>(&self, turn: u64, asks: impl Future<Output = T>) -> Option<T> {
        let mut turns = self.inner().turn.subscribe();
        tokio::select! {
            biased;
            _ = turns.wait_for(|now| *now != turn) => None,
            came = asks => Some(came),
        }
    }

    /// The account may be another: new shelves are due, and the asks on their way end.
    fn renew(&self) {
        let mut inner = self.inner();
        inner.turn.send_modify(|turn| *turn += 1);
        (inner.came_ms, inner.asking) = (None, false);
    }

    /// Nobody's: what there was goes, from the disk too, and nothing on its way counts.
    fn forget(&self) {
        self.renew();
        self.unkept();
        let mut inner = self.inner();
        (inner.state, inner.shown, inner.next) = Default::default();
    }

    fn stays(&self) {
        self.inner().state.still_in = true;
    }

    /// The turn, and whose Home the next shelves are for.
    fn wants_more(&self, now_ms: u64) -> Option<(u64, bool)> {
        let mut inner = self.inner();
        let wants = !inner.asking && inner.state.fresh && inner.state.more && now_ms >= inner.more_from_ms;
        inner.asking |= wants;
        let turn = *inner.turn.borrow();
        wants.then_some((turn, inner.state.signed_in))
    }

    /// Whose page it is, to the ask of this `turn`. What is there of somebody else goes at once, from the disk too.
    fn is_of(&self, turn: u64, signed_in: bool) -> bool {
        let mut inner = self.inner();
        let another = *inner.turn.borrow() == turn && inner.state.signed_in != signed_in;
        if another {
            self.unkept();
            inner.state = HomeState { signed_in, still_in: signed_in && inner.state.still_in, ..HomeState::default() };
            (inner.shown, inner.next) = Default::default();
        }
        another
    }

    /// New shelves are asked for in this `turn`. `told` at every change.
    async fn asked(&self, engine: &Engine, turn: u64, pressed: bool, told: impl Fn()) {
        let asks = engine.home(pressed, |signed_in| {
            if self.is_of(turn, signed_in) {
                told();
            }
        });
        if let Some(came) = self.while_of(turn, asks).await {
            self.came(turn, came, linea_core::playback::now_ms());
            told();
        }
    }

    fn unkept(&self) {
        if let Err(error) = std::fs::remove_file(&self.file) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(kind = ?error.kind(), "the last Home is still on disk");
            }
        }
    }

    /// A new Home, for the disk and for the screen: at once where there is none, or somebody else's; what a person sees
    /// stays, and it waits (`next`).
    fn came(&self, turn: u64, came: Result<Came, &'static str>, now_ms: u64) {
        let mut inner = self.inner();
        if *inner.turn.borrow() != turn {
            return;
        }
        inner.asking = false;
        match came {
            Ok(Came { shelves, sections, signed_in, more, .. }) => {
                tracing::info!(shelves = shelves.len(), "a Home came");
                inner.sections = sections;
                let kept = Kept { signed_in, shelves, came_ms: Some(now_ms) };
                if let Err(error) = serde_json::to_vec(&kept).map_err(std::io::Error::other).and_then(|bytes| write_whole(&self.file, &bytes)) {
                    tracing::warn!(kind = ?error.kind(), "the Home was not kept");
                }
                let new = Shelves::first(kept.shelves, kept.came_ms);
                let stays = !inner.shown.shelves.is_empty() && inner.state.signed_in == signed_in;
                let outdated = stays && inner.shown.came_ms.is_none_or(|came| now_ms.saturating_sub(came) >= OLD_MS);
                if stays {
                    // What comes after the new one's first shelves goes under these, but for the ones there already.
                    inner.shown.before = inner.shown.shelves.len();
                    inner.next = Some(new);
                } else {
                    (inner.shown, inner.next) = (new, None);
                }
                inner.state = HomeState { signed_in, fresh: true, more, still_in: signed_in && inner.state.still_in, outdated, ..HomeState::default() };
                (inner.failures, inner.more_from_ms) = (0, 0);
                inner.came_ms = Some(now_ms);
            }
            Err(error) => {
                tracing::warn!(error, "no Home came");
                inner.state.error = Some(error);
            }
        }
    }

    /// The shelves after the ones that are there ([`Shelves::add`]), and after the ones that wait. With none, they may be asked for again after what is answered.
    fn more_came(&self, turn: u64, came: Result<Came, &'static str>, now_ms: u64) -> Option<Duration> {
        let mut inner = self.inner();
        if *inner.turn.borrow() != turn {
            return None;
        }
        inner.asking = false;
        match came {
            Ok(Came { shelves, sections, more, first, .. }) => {
                (inner.failures, inner.more_from_ms) = (0, 0);
                tracing::info!(shelves = shelves.len(), more, "more of the Home came");
                inner.sections.extend(sections);
                if let Some(next) = &mut inner.next {
                    next.add(shelves.clone(), first);
                }
                inner.shown.add(shelves, first);
                inner.state.more = more;
                None
            }
            Err(error) => {
                tracing::warn!(error, "no more of the Home came");
                inner.failures += 1;
                let again_ms = more_again_ms(inner.failures);
                inner.more_from_ms = now_ms + again_ms;
                Some(Duration::from_millis(again_ms))
            }
        }
    }
}

/// The Home as it is now. New shelves are on their way when they are due: [`HOME_EVENT`] says when they came. `opens`: the
/// screen shows it from nothing, or may change all of it: with the newest there is. `pressed`: the person asks for it, and
/// did not only open the screen.
#[tauri::command]
pub fn music_home(app: AppHandle, opens: bool, pressed: bool) -> HomeNews {
    if opens {
        app.state::<AppContext>().home.shows_next();
    }
    asks(&app, pressed);
    app.state::<AppContext>().home.news()
}

/// The account may be another now: the Home is asked for again.
pub fn renew(app: &AppHandle) {
    app.state::<AppContext>().home.renew();
    asks(app, false);
}

/// The person signs out: their Home goes at once.
pub fn forget(app: &AppHandle) {
    app.state::<AppContext>().home.forget();
    told(app);
}

/// The person signed out, and the account did not go.
pub(super) fn stays(app: &AppHandle) {
    app.state::<AppContext>().home.stays();
    told(app);
}

/// Asks for new shelves, when they are due.
pub(super) fn asks(app: &AppHandle, pressed: bool) {
    let context = app.state::<AppContext>();
    let Some(engine) = context.engine.clone() else { return };
    let Some(turn) = context.home.opens(linea_core::playback::now_ms()) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let home = &app.state::<AppContext>().home;
        home.asked(&engine, turn, pressed, || told(&app)).await;
    });
}

/// The end of the shelves is near: the next ones come after them ([`HOME_EVENT`]).
#[tauri::command]
pub fn music_home_more(app: AppHandle) {
    let context = app.state::<AppContext>();
    let Some(engine) = context.engine.clone() else { return };
    let Some((turn, signed_in)) = context.home.wants_more(linea_core::playback::now_ms()) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let home = &app.state::<AppContext>().home;
        let asks = async {
            match engine.up(false).await {
                Ok(account) if account != signed_in => None,
                Ok(_) => Some(engine.more(signed_in).await),
                Err(error) => Some(Err(error)),
            }
        };
        let came = match home.while_of(turn, asks).await {
            Some(Some(came)) => came,
            // The page came up with another account: none of what is there is theirs.
            Some(None) => return renew(&app),
            None => return,
        };
        // The screen asks again as soon as it is told, for as long as the end is near.
        if let Some(again) = home.more_came(turn, came, linea_core::playback::now_ms()) {
            tokio::time::sleep(again).await;
        }
        told(&app);
    });
}

fn told(app: &AppHandle) {
    let news = app.state::<AppContext>().home.news();
    crate::window::tray_account(app, news.state.signed_in);
    let _ = app.emit_to("main", HOME_EVENT, news);
}

/// The songs of an album, a playlist or a mix, by [`linea_core::youtube::home::Opens::Collection`]'s id.
pub async fn songs_of(engine: &Engine, collection_id: &str) -> Result<Vec<QueueItem>, &'static str> {
    engine.up(true).await?;
    let answer = engine.answer(&format!("open({})", Value::from(collection_id))).await.ok_or("network")?;
    let songs = radio::songs(&answer, None).map_err(|error| error.code())?;
    if songs.is_empty() {
        return Err("empty");
    }
    Ok(songs.into_iter().map(SearchResult::into_item).collect())
}

impl Engine {
    /// The page, opened if it is not there: whether somebody is signed in to it. `"network"`: it did not come up. It is asked
    /// for once: how long it may take, and whether another opens in its place, is the driver's to say, and only the next ask
    /// tries again. `pressed`: by the person, to whom the question of consent is put then; it is waited for with them, and
    /// `"consent"` is that they left it with no answer, or that nobody pressed anything.
    pub(super) async fn up(&self, pressed: bool) -> Result<bool, &'static str> {
        let (tells, up) = oneshot::channel();
        self.orders.send(Order::Wait(Waits { pressed, tells })).map_err(|_| "network")?;
        up.await.unwrap_or(Err("network"))
    }

    /// The first shelves. `is_of` is told whose page it is before anything is asked of it.
    async fn home(&self, pressed: bool, is_of: impl Fn(bool)) -> Result<Came, &'static str> {
        let account = self.up(pressed).await?;
        is_of(account);
        self.first(account).await
    }

    /// The shelves after the ones Linea has, or the first of a page that gave none yet.
    async fn more(&self, account: bool) -> Result<Came, &'static str> {
        if self.gave_home.load(Ordering::SeqCst) {
            self.home_part("more()", MORE_ANSWER).await
        } else {
            self.first(account).await
        }
    }

    async fn first(&self, account: bool) -> Result<Came, &'static str> {
        // The first the page has will do, but once given it is only as new as the page.
        let (mut unusable, mut last) = (false, "network");
        let mut asks = tokio::time::interval(HOME_AGAIN);
        asks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let comes = async {
            loop {
                asks.tick().await;
                let again = unusable || self.gave_home.load(Ordering::SeqCst);
                match self.home_part(&format!("home({again})"), FIRST_SHELVES).await {
                    // A Home of nobody's is not the person's, however well it came.
                    Ok(came) if came.signed_in == account && !came.shelves.is_empty() => return came,
                    // The page would give the same one: only a newer one may be another.
                    Ok(_) | Err("changed") => (last, unusable) = ("changed", true),
                    Err(error) => last = error,
                }
            }
        };
        let came = tokio::time::timeout(FIRST_SHELVES, comes).await.map_err(|_| last)?;
        self.gave_home.store(true, Ordering::SeqCst);
        Ok(Came { first: true, ..came })
    }

    async fn home_part(&self, call: &str, limit: Duration) -> Result<Came, &'static str> {
        let part = self.answered(call, limit).await.ok_or("network")?;
        let answer = &part["answer"];
        let shelves = shelves(answer).map_err(|error| error.code())?;
        Ok(Came { shelves, sections: sections(answer), signed_in: part["signedIn"] == true, more: part["more"] == true, first: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::youtube::home::{HomeItem, Opens};

    /// An engine whose page, somebody's, answers each ask for the Home with the next of `answers`: after how long, and of
    /// whom, with how many shelves; `None`: never. As the real one, it knows only of the last ask. With it, what was asked for.
    fn page_that(answers: Vec<Option<(u64, bool, usize)>>) -> (Engine, std::sync::Arc<Mutex<Vec<String>>>) {
        let (orders, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let engine = Engine { orders, video_seen: Default::default(), covered: Default::default(), gave_home: Default::default(), describes: Default::default(), rates: Default::default() };
        let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
        let asks = asked.clone();
        tokio::spawn(async move {
            let mut answers = answers.into_iter();
            let mut now = None;
            while let Some(order) = inbox.recv().await {
                let (what, tells) = match order {
                    Order::Ask(what, tells) => (what, tells),
                    Order::Wait(waits) => {
                        let _ = waits.tells.send(Ok(true));
                        continue;
                    }
                    _ => continue,
                };
                let last = asks.lock().unwrap().len();
                let said = if what.contains(".answers(") {
                    match now {
                        _ if !what.contains(&format!(".answers({last})")) => serde_json::json!({ "state": "failed" }),
                        Some((at, signed_in, shelves)) if tokio::time::Instant::now() >= at => home_of(signed_in, shelves),
                        _ => serde_json::json!({ "state": "waiting" }),
                    }
                } else {
                    asks.lock().unwrap().push(if what.contains("home(true)") { "a newer one" } else { "any" }.into());
                    now = answers.next().flatten().map(|(ms, signed_in, shelves)| (tokio::time::Instant::now() + Duration::from_millis(ms), signed_in, shelves));
                    Value::from(last + 1)
                };
                let _ = tells.send(Value::from(said.to_string()).to_string());
            }
        });
        (engine, asked)
    }

    fn home_of(signed_in: bool, shelves: usize) -> Value {
        let title = |text: &str| serde_json::json!({ "runs": [{ "text": text }] });
        let card = serde_json::json!({ "musicTwoRowItemRenderer": { "title": title("Mix"), "subtitle": title("Linea"), "navigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "RDlineamix" } } } });
        let shelf = serde_json::json!({ "musicCarouselShelfRenderer": { "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": title("Mixes") } }, "contents": [card] } });
        let contents = vec![shelf; shelves];
        serde_json::json!({ "state": "done", "signedIn": signed_in, "more": true, "answer": { "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": { "sectionListRenderer": { "contents": contents } } } }] } } } })
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_home_has_one_wait_and_one_that_comes_late_in_it_counts() {
        let (engine, asked) = page_that(vec![Some((7_000, true, 2))]);
        let came = engine.first(true).await.unwrap();
        assert_eq!((came.first, came.shelves.len(), asked.lock().unwrap().clone()), (true, 2, vec!["any".to_string()]));
        // From then on only a newer one will do.
        let (from, _) = (tokio::time::Instant::now(), engine.first(true).await.unwrap_err());
        assert_eq!(asked.lock().unwrap().last().unwrap(), "a newer one");
        assert_eq!(from.elapsed(), FIRST_SHELVES, "nothing is waited for past it");
    }

    #[tokio::test(start_paused = true)]
    async fn a_home_of_another_or_with_no_shelves_is_not_the_persons_and_a_newer_one_is_asked_for() {
        let (engine, asked) = page_that(vec![Some((0, false, 2)), Some((0, true, 0)), Some((0, true, 1))]);
        let from = tokio::time::Instant::now();
        assert_eq!(engine.first(true).await.unwrap().shelves.len(), 1);
        assert_eq!(asked.lock().unwrap().clone(), ["any", "a newer one", "a newer one"]);
        assert!(from.elapsed() >= 2 * HOME_AGAIN, "YouTube Music is not asked in a hurry");
        // Nothing but those: what is said of it is not that the network failed.
        let (engine, _) = page_that(vec![Some((0, false, 2)); 9]);
        assert_eq!(engine.first(true).await.unwrap_err(), "changed");
        assert!(!engine.gave_home.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn an_ask_of_an_old_turn_ends_and_leaves_the_page_to_the_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        let (engine, asked) = page_that(vec![None, Some((5_000, true, 2))]);
        let old = home.opens(0).unwrap();
        let ended = std::cell::Cell::new(None);
        let from = tokio::time::Instant::now();
        let old = async {
            home.asked(&engine, old, false, || {}).await;
            ended.set(Some(from.elapsed()));
        };
        let new = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            home.renew();
            home.asked(&engine, home.opens(1).unwrap(), false, || {}).await;
        };
        tokio::join!(old, new);
        assert_eq!((home.state().shelves.len(), home.state().error), (2, None));
        assert!(ended.get().unwrap() < Duration::from_secs(2), "{ended:?}");
        assert_eq!(asked.lock().unwrap().len(), 2);
    }

    /// Past every time these tests give.
    const NOW: u64 = 100 * STALE_MS;

    fn shelf(title: &str) -> HomeShelf {
        let item = HomeItem { opens: Opens::Collection { id: "PLlinea".into() }, title: "Mix".into(), detail: String::new(), thumbnail_url: None };
        HomeShelf { title: title.into(), items: vec![item] }
    }
    fn came(titles: &[&str], signed_in: bool, more: bool) -> Result<Came, &'static str> {
        Ok(Came { shelves: titles.iter().map(|title| shelf(title)).collect(), sections: Vec::new(), signed_in, more, first: false })
    }
    fn titles(home: &Home) -> Vec<String> {
        home.state().shelves.into_iter().map(|shelf| shelf.title).collect()
    }

    /// Whatever happens between two of them: the page goes by the number alone.
    #[test]
    fn each_news_of_the_home_has_the_next_number() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        let turn = home.opens(0).unwrap();
        let mut seen = vec![home.news()];
        home.came(turn, Err("consent"), 1);
        seen.push(home.news());
        home.forget();
        seen.push(home.news());
        assert_eq!(seen.iter().map(|news| (news.seq, news.state.error)).collect::<Vec<_>>(), [(1, None), (2, Some("consent")), (3, None)]);
        let json = serde_json::to_value(&seen[1]).unwrap();
        assert_eq!((&json["seq"], &json["error"], &json["signedIn"]), (&2.into(), &"consent".into(), &false.into()));
    }

    #[test]
    fn signed_out_nothing_of_the_persons_is_left_nor_comes_late() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        let home = Home::new(file.clone());
        let turn = home.opens(0).unwrap();
        home.came(turn, came(&["theirs"], true, true), 0);
        let (more, _) = home.wants_more(0).unwrap();
        home.forget();
        assert_eq!((home.state(), file.exists()), (HomeState::default(), false));
        home.more_came(more, came(&["theirs too"], true, false), NOW);
        home.came(turn, came(&["theirs"], true, true), 1);
        assert_eq!((home.state(), file.exists()), (HomeState::default(), false));
        assert!(home.opens(1).is_some(), "a Home of nobody's is due at once");
        // It did not go: that is said until the person signs out again, whatever Home comes.
        home.stays();
        home.came(1, came(&["theirs"], true, true), 2);
        assert_eq!((home.state().still_in, home.state().signed_in), (true, true));
        // With nobody signed in there is no account that stayed.
        let turn = home.opens(3 * STALE_MS).unwrap();
        assert!(home.is_of(turn, false));
        assert!(!home.state().still_in);
        home.stays();
        home.came(turn, came(&["anybody's"], false, true), 3 * STALE_MS);
        assert_eq!((home.state().still_in, home.state().signed_in), (false, false));
        home.stays();
        home.forget();
        assert!(!home.state().still_in);
    }

    #[test]
    fn the_last_home_is_there_at_once_and_the_new_one_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        let home = Home::new(file.clone());
        assert_eq!(home.state(), HomeState::default());
        assert!(home.opens(0).is_some());
        assert!(home.opens(0).is_none(), "one ask at a time");
        home.came(0, came(&["one"], false, true), 0);
        assert!(home.wants_more(NOW).is_some());
        assert!(home.wants_more(NOW).is_none());
        home.more_came(0, came(&["two"], false, false), NOW);
        assert_eq!((titles(&home), home.state().fresh, home.wants_more(NOW).is_some()), (vec!["one".into(), "two".into()], true, false));
        assert_eq!(home.state().parts, [1, 1]);

        let home = Home::new(file);
        assert_eq!((titles(&home), home.state().fresh, home.wants_more(NOW).is_some()), (vec!["one".into()], false, false), "only the first shelves are kept");
        assert!(home.opens(0).is_some());
        home.came(0, came(&["new"], false, false), 5);
        assert_eq!((titles(&home), home.state().fresh), (vec!["one".into()], true), "what is on the screen stays");
        home.shows_next();
        assert_eq!((titles(&home), home.state().fresh), (vec!["new".into()], true));
    }

    #[test]
    fn what_is_on_the_screen_stays_and_what_comes_after_goes_under_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        Home::new(file.clone()).came(0, came(&["one", "two"], true, true), 1_000);
        let home = Home::new(file.clone());
        let turn = home.opens(2_000).unwrap();
        assert!(!home.is_of(turn, true));
        home.came(turn, came(&["two", "new"], true, true), 2_000);
        assert_eq!((titles(&home), home.state().outdated), (vec!["one".into(), "two".into()], false));
        home.wants_more(NOW).unwrap();
        home.more_came(turn, came(&["one", "last"], true, false), NOW);
        assert_eq!((titles(&home), home.state().parts), (vec!["one".into(), "two".into(), "last".into()], vec![2, 1]));
        // The next run has the new one, and so has the screen the next time it opens, with what came after.
        assert_eq!(titles(&Home::new(file)), ["two", "new"]);
        home.shows_next();
        assert_eq!((titles(&home), home.state().parts), (vec!["two".into(), "new".into(), "one".into(), "last".into()], vec![2, 2]));
        home.shows_next();
        assert_eq!(home.state().parts, [2, 2]);
        // Signed out, nothing of theirs waits.
        home.came(turn, came(&["theirs"], true, true), 3_000);
        home.forget();
        home.shows_next();
        assert_eq!(home.state(), HomeState::default());
    }

    #[test]
    fn what_is_half_a_day_old_says_so_once_there_is_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        let outdated = |now_ms: u64| {
            let home = Home::new(file.clone());
            assert!(!home.state().outdated, "nothing to change it for");
            home.came(0, came(&["new"], false, true), now_ms);
            let is = home.state().outdated;
            home.shows_next();
            assert!(!home.state().outdated);
            is
        };
        std::fs::write(&file, r#"{"signedIn":false,"shelves":[{"title":"one","items":[]}]}"#).unwrap();
        assert!(outdated(5_000), "nobody knows how old");
        assert!(!outdated(5_000 + OLD_MS - 1));
        assert!(outdated(5_000 + 2 * OLD_MS));
    }

    #[test]
    fn new_ones_are_asked_for_when_the_last_are_old_or_never_came() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        assert!(home.opens(1_000).is_some());
        home.came(0, came(&["one"], false, true), 1_000);
        assert!(home.opens(1_000 + STALE_MS - 1).is_none());
        assert!(home.opens(1_000 + STALE_MS).is_some());
        home.came(0, Err("network"), 1_000 + STALE_MS);
        assert_eq!((titles(&home), home.state().error), (vec!["one".into()], Some("network")), "what was there stays");
        assert!(home.opens(1_000 + STALE_MS).is_some());
        home.came(0, came(&["two"], false, true), 2 * STALE_MS);
        home.shows_next();
        assert!(home.wants_more(NOW).is_some());
        home.more_came(0, Err("network"), NOW);
        assert_eq!((titles(&home), home.state().error), (vec!["two".into()], None));
        assert!(home.wants_more(NOW + more_again_ms(1) - 1).is_none(), "not at once");
        assert!(home.wants_more(NOW + more_again_ms(1)).is_some(), "they may be asked for again");
    }

    #[test]
    fn the_next_shelves_that_do_not_come_are_asked_for_less_and_less_often() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        let turn = home.opens(0).unwrap();
        home.came(turn, came(&["one"], false, true), 0);
        let mut now_ms = 0;
        let mut again = || {
            home.wants_more(now_ms).unwrap();
            let again_ms = home.more_came(turn, Err("network"), now_ms).unwrap().as_millis() as u64;
            assert!(home.wants_more(now_ms + again_ms - 1).is_none());
            now_ms += again_ms;
            again_ms
        };
        assert_eq!([(); 7].map(|()| again()), [3_000, 6_000, 12_000, 24_000, 48_000, 60_000, 60_000]);
        home.wants_more(now_ms).unwrap();
        assert_eq!(home.more_came(turn, came(&["two"], false, true), now_ms), None);
        home.wants_more(now_ms).unwrap();
        assert_eq!(home.more_came(turn, Err("network"), now_ms), Some(Duration::from_secs(3)), "counted from nothing");
        // New shelves are asked for as ever, and what comes after them too.
        assert!(home.opens(STALE_MS).is_some());
        home.came(turn, came(&["one"], false, true), STALE_MS);
        assert!(home.wants_more(now_ms).is_some());
    }

    /// The page that gave the shelves is gone, and the one there now begins its Home again.
    #[test]
    fn what_another_page_gives_again_stays_where_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        let turn = home.opens(0).unwrap();
        home.came(turn, came(&["one", "two"], false, true), 0);
        for (gives, first, more) in [(&["two", "one", "new"] as &[&str], true, true), (&["one"], false, true), (&["last", "new"], false, false)] {
            home.wants_more(NOW).unwrap();
            home.more_came(turn, came(gives, false, more).map(|came| Came { first, ..came }), NOW);
        }
        assert_eq!(titles(&home), ["one", "two", "new", "last", "new"], "two of the same page are two");
        assert_eq!((home.state().parts, home.state().more), (vec![2, 1, 0, 2], false));
    }

    #[test]
    fn what_is_of_somebody_else_goes_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        home.came(0, came(&["one"], true, true), 0);
        assert!(!home.is_of(0, true));
        assert!(home.is_of(0, false));
        assert_eq!(home.state(), HomeState::default());
        assert_eq!(Home::new(home.file.clone()).state(), HomeState::default(), "from the disk too");
    }

    #[test]
    fn what_was_asked_for_before_the_account_changed_is_not_taken() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::new(dir.path().join("home.json"));
        let before = home.opens(0).unwrap();
        home.renew();
        let after = home.opens(0).expect("due at once");
        home.came(before, came(&["theirs"], true, true), 0);
        assert!(!home.is_of(before, true));
        assert_eq!(home.state(), HomeState::default());
        assert_eq!(home.opens(0), None, "the one after it is still on its way");
        home.came(after, came(&["one"], false, true), 0);
        let (more, _) = home.wants_more(0).unwrap();
        home.renew();
        home.more_came(more, came(&["theirs"], true, false), NOW);
        assert_eq!((titles(&home), Home::new(home.file.clone()).state().signed_in), (vec!["one".into()], false));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_no_home() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        std::fs::write(&file, "{").unwrap();
        assert_eq!(Home::new(file).state(), HomeState::default());
    }
}
