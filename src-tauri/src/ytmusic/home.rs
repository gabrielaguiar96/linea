//! Linea's Home: the shelves YouTube Music gives the page, as the screen shows them. The last ones are kept on disk, so the
//! screen has them at once (`fresh: false`), and new ones are asked for as it opens. What is said of it in the log never
//! has a title.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use linea_core::player::QueueItem;
use linea_core::youtube::home::{sections, shelves, HomeShelf, Section};
use linea_core::youtube::{radio, SearchResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

use super::{Engine, Event, Order, READ_MS};
use crate::app_state::AppContext;
use crate::settings::write_atomic;

/// A [`HomeState`], only to `main`, at every change.
pub const HOME_EVENT: &str = "linea://music-home";
/// Opened again after this long, new shelves are asked for.
const STALE_MS: u64 = 30 * 60 * 1000;
/// How long the page has for its first document (with no network there is none), and then to come up whole.
const BEGINS: Duration = Duration::from_secs(12);
const COMES_UP: Duration = Duration::from_secs(40);
/// The page's first asks with an account may be left with no answer (measured): each is waited for this long, this many times.
pub(super) const ONE_ANSWER: Duration = Duration::from_secs(3);
pub(super) const ASKS: u32 = 5;
/// The next shelves are the page's own next ask, which it makes once.
const MORE_ANSWER: Duration = Duration::from_secs(10);
const MORE_AGAIN: Duration = Duration::from_secs(3);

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
    /// The last ask failed: `"network" | "changed"`. What was there stays.
    pub error: Option<&'static str>,
    /// The person signed out, and what the sites keep did not go: the account is still there.
    pub still_in: bool,
}

/// Some shelves, as the page answered.
#[derive(Debug, Clone, PartialEq)]
struct Came {
    shelves: Vec<HomeShelf>,
    /// What the answer was made of ([`Section`]).
    sections: Vec<Section>,
    signed_in: bool,
    more: bool,
}

/// What is kept on disk: the first shelves alone.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    signed_in: bool,
    shelves: Vec<HomeShelf>,
}

#[derive(Default)]
struct Inner {
    state: HomeState,
    came_ms: Option<u64>,
    /// What the Home that is there was made of, as it came.
    sections: Vec<Section>,
    /// An ask is on its way: one at a time.
    asking: bool,
    /// Whose Home it is: it goes up as the account changes, and what was asked for before then is not taken.
    turn: u64,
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
        let state = kept.map_or_else(HomeState::default, |Kept { signed_in, shelves }| HomeState { parts: vec![shelves.len()], shelves, signed_in, ..HomeState::default() });
        Self { file, inner: Mutex::new(Inner { state, ..Inner::default() }), lists: AtomicU64::new(0) }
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

    pub fn state(&self) -> HomeState {
        self.inner().state.clone()
    }

    /// What the Home is made of, in types and counts: `linea-ctl home`.
    #[cfg(feature = "control")]
    pub fn made_of(&self) -> Value {
        let Inner { state, sections, asking, .. } = &*self.inner();
        let shelves: Vec<usize> = state.shelves.iter().map(|shelf| shelf.items.len()).collect();
        serde_json::json!({ "signedIn": state.signed_in, "fresh": state.fresh, "more": state.more, "asking": asking, "error": state.error, "shelves": shelves, "parts": state.parts, "sections": sections })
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
        Some(inner.turn)
    }

    /// The account may be another: new shelves are due, and none that are on their way count.
    fn renew(&self) {
        let mut inner = self.inner();
        inner.turn += 1;
        (inner.came_ms, inner.asking) = (None, false);
    }

    /// Nobody's: what there was goes, from the disk too, and nothing on its way counts.
    fn forget(&self) {
        self.renew();
        self.unkept();
        self.inner().state = HomeState::default();
    }

    fn stays(&self) {
        self.inner().state.still_in = true;
    }

    fn wants_more(&self) -> Option<u64> {
        let mut inner = self.inner();
        let wants = !inner.asking && inner.state.fresh && inner.state.more;
        inner.asking |= wants;
        wants.then_some(inner.turn)
    }

    /// Whose page it is, to the ask of this `turn`. What is there of somebody else goes at once, from the disk too.
    fn is_of(&self, turn: u64, signed_in: bool) -> bool {
        let mut inner = self.inner();
        let another = inner.turn == turn && inner.state.signed_in != signed_in;
        if another {
            self.unkept();
            inner.state = HomeState { signed_in, still_in: inner.state.still_in, ..HomeState::default() };
        }
        another
    }

    fn unkept(&self) {
        if let Err(error) = std::fs::remove_file(&self.file) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(kind = ?error.kind(), "the last Home is still on disk");
            }
        }
    }

    fn came(&self, turn: u64, came: Result<Came, &'static str>, now_ms: u64) {
        let mut inner = self.inner();
        if inner.turn != turn {
            return;
        }
        inner.asking = false;
        match came {
            Ok(Came { shelves, sections, signed_in, more }) => {
                tracing::info!(shelves = shelves.len(), "a Home came");
                inner.sections = sections;
                let kept = Kept { signed_in, shelves };
                if let Err(error) = serde_json::to_vec(&kept).map_err(std::io::Error::other).and_then(|bytes| write_atomic(&self.file, &bytes)) {
                    tracing::warn!(kind = ?error.kind(), "the Home was not kept");
                }
                inner.state = HomeState { parts: vec![kept.shelves.len()], shelves: kept.shelves, signed_in, fresh: true, more, error: None, still_in: inner.state.still_in };
                inner.came_ms = Some(now_ms);
            }
            Err(error) => {
                tracing::warn!(error, "no Home came");
                inner.state.error = Some(error);
            }
        }
    }

    /// The shelves after the ones that are there. With none, the ones there stay, and may be asked for again.
    fn more_came(&self, turn: u64, came: Result<Came, &'static str>) {
        let mut inner = self.inner();
        if inner.turn != turn {
            return;
        }
        inner.asking = false;
        match came {
            Ok(Came { shelves, sections, more, .. }) => {
                tracing::info!(shelves = shelves.len(), more, "more of the Home came");
                inner.sections.extend(sections);
                inner.state.parts.push(shelves.len());
                inner.state.shelves.extend(shelves);
                inner.state.more = more;
            }
            Err(error) => tracing::warn!(error, "no more of the Home came"),
        }
    }
}

/// The Home as it is now. New shelves are on their way when they are due: [`HOME_EVENT`] says when they came.
#[tauri::command]
pub fn music_home(app: AppHandle) -> HomeState {
    asks(&app);
    app.state::<AppContext>().home.state()
}

/// The account may be another now: the Home is asked for again.
pub fn renew(app: &AppHandle) {
    app.state::<AppContext>().home.renew();
    asks(app);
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
pub(super) fn asks(app: &AppHandle) {
    let context = app.state::<AppContext>();
    let Some(engine) = context.engine.clone() else { return };
    let Some(turn) = context.home.opens(linea_core::playback::now_ms()) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let home = &app.state::<AppContext>().home;
        let came = engine.home(|signed_in| {
            if home.is_of(turn, signed_in) {
                told(&app);
            }
        });
        home.came(turn, came.await, linea_core::playback::now_ms());
        told(&app);
    });
}

/// The end of the shelves is near: the next ones come after them ([`HOME_EVENT`]).
#[tauri::command]
pub fn music_home_more(app: AppHandle) {
    let context = app.state::<AppContext>();
    let Some(engine) = context.engine.clone() else { return };
    let Some(turn) = context.home.wants_more() else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let came = engine.home_part("more()", MORE_ANSWER).await;
        let failed = came.is_err();
        app.state::<AppContext>().home.more_came(turn, came);
        // The screen asks again as soon as it is told, for as long as the end is near.
        if failed {
            tokio::time::sleep(MORE_AGAIN).await;
        }
        told(&app);
    });
}

fn told(app: &AppHandle) {
    let state = app.state::<AppContext>().home.state();
    crate::window::tray_account(app, state.signed_in);
    let _ = app.emit_to("main", HOME_EVENT, state);
}

/// The songs of an album, a playlist or a mix, by [`linea_core::youtube::home::Opens::Collection`]'s id.
pub async fn songs_of(engine: &Engine, collection_id: &str) -> Result<Vec<QueueItem>, &'static str> {
    engine.up().await.ok_or("network")?;
    let answer = engine.answer(&format!("open({})", Value::from(collection_id))).await.ok_or("network")?;
    let songs = radio::songs(&answer, None).map_err(|error| error.code())?;
    if songs.is_empty() {
        return Err("empty");
    }
    Ok(songs.into_iter().map(SearchResult::into_item).collect())
}

impl Engine {
    /// The page, opened if it is not there: whether somebody is signed in to it. `None`: it did not come up. It is asked for
    /// once: whether another opens in its place is the driver's to say, and only the next ask tries again.
    pub(super) async fn up(&self) -> Option<bool> {
        let (waits, closed) = oneshot::channel();
        let _ = self.orders.send(Order::Wait(waits));
        let account = tokio::select! {
            account = self.comes_up() => account,
            _ = closed => None,
        };
        if account.is_none() {
            self.event(Event::GivenUp);
        }
        account
    }

    /// Waits for the page for as long as it may take.
    async fn comes_up(&self) -> Option<bool> {
        let from = Instant::now();
        let mut begun = false;
        while from.elapsed() < if begun { COMES_UP } else { BEGINS } {
            let page = tokio::time::timeout(ONE_ANSWER, self.ask(&super::of_the_page("snapshot()"))).await.ok().flatten();
            begun |= page.as_ref().is_some_and(Value::is_object);
            if let Some(page) = page.filter(|page| page["ready"] == true) {
                return page["signedIn"].as_bool();
            }
            tokio::time::sleep(Duration::from_millis(READ_MS)).await;
        }
        None
    }

    /// The first shelves. `is_of` is told whose page it is before anything is asked of it.
    async fn home(&self, is_of: impl Fn(bool)) -> Result<Came, &'static str> {
        let account = self.up().await.ok_or("network")?;
        is_of(account);
        // What the page came with is there without an ask, but it is only as new as the page.
        let mut last = "network";
        for ask in 0..ASKS {
            let again = ask > 0 || self.gave_home.swap(true, Ordering::SeqCst);
            match self.home_part(&format!("home({again})"), ONE_ANSWER).await {
                // A Home of nobody's is not the person's, however well it came.
                Ok(came) if came.signed_in == account && !came.shelves.is_empty() => return Ok(came),
                Ok(_) => last = "changed",
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    async fn home_part(&self, call: &str, limit: Duration) -> Result<Came, &'static str> {
        let part = self.answered(call, limit).await.ok_or("network")?;
        let answer = &part["answer"];
        let shelves = shelves(answer).map_err(|error| error.code())?;
        Ok(Came { shelves, sections: sections(answer), signed_in: part["signedIn"] == true, more: part["more"] == true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linea_core::youtube::home::{HomeItem, Opens};

    fn shelf(title: &str) -> HomeShelf {
        let item = HomeItem { opens: Opens::Collection { id: "PLlinea".into() }, title: "Mix".into(), detail: String::new(), thumbnail_url: None };
        HomeShelf { title: title.into(), items: vec![item] }
    }
    fn came(titles: &[&str], signed_in: bool, more: bool) -> Result<Came, &'static str> {
        Ok(Came { shelves: titles.iter().map(|title| shelf(title)).collect(), sections: Vec::new(), signed_in, more })
    }
    fn titles(home: &Home) -> Vec<String> {
        home.state().shelves.into_iter().map(|shelf| shelf.title).collect()
    }

    #[test]
    fn signed_out_nothing_of_the_persons_is_left_nor_comes_late() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("home.json");
        let home = Home::new(file.clone());
        let turn = home.opens(0).unwrap();
        home.came(turn, came(&["theirs"], true, true), 0);
        let more = home.wants_more().unwrap();
        home.forget();
        assert_eq!((home.state(), file.exists()), (HomeState::default(), false));
        home.more_came(more, came(&["theirs too"], true, false));
        home.came(turn, came(&["theirs"], true, true), 1);
        assert_eq!((home.state(), file.exists()), (HomeState::default(), false));
        assert!(home.opens(1).is_some(), "a Home of nobody's is due at once");
        // It did not go: that is said until the person signs out again, whatever Home comes.
        home.stays();
        home.came(1, came(&["theirs"], true, true), 2);
        assert_eq!((home.state().still_in, home.state().signed_in), (true, true));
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
        assert!(home.wants_more().is_some());
        assert!(home.wants_more().is_none());
        home.more_came(0, came(&["two"], false, false));
        assert_eq!((titles(&home), home.state().fresh, home.wants_more().is_some()), (vec!["one".into(), "two".into()], true, false));
        assert_eq!(home.state().parts, [1, 1]);

        let home = Home::new(file);
        assert_eq!((titles(&home), home.state().fresh, home.wants_more().is_some()), (vec!["one".into()], false, false), "only the first shelves are kept");
        assert!(home.opens(0).is_some());
        home.came(0, came(&["new"], false, false), 5);
        assert_eq!((titles(&home), home.state().fresh), (vec!["new".into()], true));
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
        assert!(home.wants_more().is_some());
        home.more_came(0, Err("network"));
        assert_eq!((titles(&home), home.state().error), (vec!["two".into()], None));
        assert!(home.wants_more().is_some(), "they may be asked for again");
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
        let more = home.wants_more().unwrap();
        home.renew();
        home.more_came(more, came(&["theirs"], true, false));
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
