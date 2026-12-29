//! When a new version is looked for, what is done with one, and what waits for the app to end. Where versions come from is
//! a [`Source`]: the updater plugin's (`super::plugin`), or a test's.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use tempfile::{NamedTempFile, TempPath};

use super::rules::{exit_action, ExitAction, ExitReason, Os, UpdatePolicy};

/// The first look comes after the app has opened and is at rest.
pub const FIRST_CHECK: Duration = Duration::from_secs(30);
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Network,
    /// The package is not the one that was signed for this version.
    Signature,
    /// What says which version is the last one is not there, or cannot be read.
    Manifest,
    /// The package could not be kept.
    Disk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Downloading { version: String, percent: Option<u8> },
    /// The package, already checked, waits for the app to end.
    Ready { version: String },
    /// Only told ([`UpdatePolicy::NotifyOnly`]): `url` is the version's page.
    Available { version: String, notes: Option<String>, url: String },
    Failed { reason: Failure },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateState {
    /// The version that runs.
    pub current: String,
    pub policy: UpdatePolicy,
    #[serde(flatten)]
    pub status: Status,
}

#[async_trait]
pub trait Source: Send + Sync {
    /// The version published now, when it is newer than the one that runs.
    async fn check(&self) -> Result<Option<Arc<dyn Offer>>, Failure>;
}

/// A newer version.
#[async_trait]
pub trait Offer: Send + Sync {
    fn version(&self) -> String;
    fn notes(&self) -> Option<String>;
    /// Its package, with the signature checked.
    async fn download(&self, percent: &(dyn Fn(u8) + Send + Sync)) -> Result<Vec<u8>, Failure>;
    /// Whether `package`, which another run left, is this version's, by its signature.
    fn is_its_own(&self, package: &[u8]) -> bool;
    /// Puts `package` in the place of the app that runs, its signature checked again. On Windows it does not return: the
    /// installer needs the app gone, and opens it again if `restart`.
    fn install(&self, package: &[u8], restart: bool) -> Result<(), String>;
}

/// A checked package. It waits in a file, not in memory: an app of the tray stays open for days. The file goes with it, but
/// at the end of a session that installs nothing: the next run finds it there ([`left_by_another`]).
struct Pending {
    offer: Arc<dyn Offer>,
    package: TempPath,
}

struct Now {
    status: Status,
    pending: Option<Pending>,
    /// The app is ending: nothing else is kept.
    ended: bool,
}

pub struct Updates {
    current: String,
    policy: UpdatePolicy,
    /// Where a package waits.
    dir: PathBuf,
    source: Option<Box<dyn Source>>,
    /// What the person chose, read again each time.
    wanted: Box<dyn Fn() -> bool + Send + Sync>,
    told: Box<dyn Fn(&UpdateState) + Send + Sync>,
    now: Mutex<Now>,
    /// One look at a time.
    looking: tokio::sync::Mutex<()>,
}

impl Updates {
    /// With no `source` nothing is ever looked for. `told` hears each change of the state, with nothing held.
    pub fn new(
        current: String,
        policy: UpdatePolicy,
        dir: PathBuf,
        source: Option<Box<dyn Source>>,
        wanted: impl Fn() -> bool + Send + Sync + 'static,
        told: impl Fn(&UpdateState) + Send + Sync + 'static,
    ) -> Self {
        let policy = if source.is_some() { policy } else { UpdatePolicy::Off };
        if policy == UpdatePolicy::SelfUpdate && !wanted() {
            sweep(&dir);
        }
        let now = Now { status: Status::Idle, pending: None, ended: false };
        Self { current, policy, dir, source, wanted: Box::new(wanted), told: Box::new(told), now: Mutex::new(now), looking: tokio::sync::Mutex::new(()) }
    }

    pub fn state(&self) -> UpdateState {
        self.state_of(self.lock().status.clone())
    }

    fn state_of(&self, status: Status) -> UpdateState {
        UpdateState { current: self.current.clone(), policy: self.policy, status }
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn become_(&self, status: Status) {
        self.lock().status = status.clone();
        (self.told)(&self.state_of(status));
    }

    /// Once the person has turned it off nothing more is said ([`Updates::turned_off`]).
    fn while_wanted(&self, status: Status) {
        {
            // Asked with the state held: the word of the turning off comes after this one, and stays.
            let mut now = self.lock();
            if !(self.wanted)() {
                return;
            }
            now.status = status.clone();
        }
        (self.told)(&self.state_of(status));
    }

    /// The app's whole life.
    pub async fn keep_looking(&self) {
        if self.policy == UpdatePolicy::Off {
            return;
        }
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            self.look().await;
            tokio::time::sleep(CHECK_EVERY).await;
        }
    }

    /// Looks once, if the person wants it, and does with a new version what the policy says. What was found before stays
    /// told, and waiting, until this look has its answer: it may be the same, a newer one, or that it was withdrawn.
    pub async fn look(&self) {
        let Some(source) = self.source.as_ref().filter(|_| self.policy != UpdatePolicy::Off && (self.wanted)()) else { return };
        let _one = self.looking.lock().await;
        // It waited for another look, and may not be wanted any more.
        if !(self.wanted)() {
            return;
        }
        let found = !matches!(self.lock().status, Status::Ready { .. } | Status::Available { .. });
        let say = |status| {
            if found {
                self.while_wanted(status);
            }
        };
        say(Status::Checking);
        let offer = match source.check().await {
            Ok(Some(offer)) => offer,
            Ok(None) => {
                self.drop_for(if (self.wanted)() { Status::UpToDate } else { Status::Idle });
                return sweep(&self.dir);
            }
            Err(reason) => return say(Status::Failed { reason }),
        };
        let version = offer.version();
        if self.policy == UpdatePolicy::NotifyOnly {
            return self.unless_unwanted(Status::Available { notes: offer.notes(), url: release_page(&version), version });
        }
        if self.lock().pending.as_ref().is_some_and(|pending| pending.offer.version() == version) {
            return;
        }
        if self.lock().pending.is_none() {
            let (dir, its) = (self.dir.clone(), offer.clone());
            if let Ok(Some(package)) = tokio::task::spawn_blocking(move || left_by_another(&dir, its.as_ref())).await {
                return self.wait(Pending { offer, package });
            }
        }
        say(Status::Downloading { version: version.clone(), percent: None });
        let last = Mutex::new(None);
        let percent = |percent: u8| {
            if last.lock().unwrap_or_else(|e| e.into_inner()).replace(percent) != Some(percent) {
                say(Status::Downloading { version: version.clone(), percent: Some(percent) });
            }
        };
        let package = match offer.download(&percent).await {
            Ok(package) => self.keep(package).await,
            Err(reason) => Err(reason),
        };
        match package {
            Ok(package) => self.wait(Pending { offer, package }),
            Err(reason) => say(Status::Failed { reason }),
        }
    }

    async fn keep(&self, package: Vec<u8>) -> Result<TempPath, Failure> {
        let dir = self.dir.clone();
        let kept = tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir)?;
            let mut file = NamedTempFile::new_in(&dir)?;
            file.write_all(&package)?;
            std::io::Result::Ok(file.into_temp_path())
        });
        kept.await.map_err(std::io::Error::other).flatten().map_err(|error| {
            tracing::warn!(%error, "the new version was not kept");
            Failure::Disk
        })
    }

    /// The person may have turned it off while it was coming, or the app be on its way out.
    fn wait(&self, pending: Pending) {
        if !(self.wanted)() {
            return self.drop_for(Status::Idle);
        }
        let status = Status::Ready { version: pending.offer.version() };
        {
            let mut now = self.lock();
            if now.ended {
                return;
            }
            now.pending = Some(pending);
        }
        self.become_(status);
    }

    fn unless_unwanted(&self, status: Status) {
        self.become_(if (self.wanted)() { status } else { Status::Idle });
    }

    fn drop_for(&self, status: Status) {
        self.lock().pending = None;
        self.become_(status);
    }

    /// The person turned the search off: what waited goes with it.
    pub fn turned_off(&self) {
        if self.policy != UpdatePolicy::Off {
            self.drop_for(Status::Idle);
            sweep(&self.dir);
        }
    }

    /// The page of the version that is only told.
    pub fn page(&self) -> Option<String> {
        match &self.lock().status {
            Status::Available { url, .. } => Some(url.clone()),
            _ => None,
        }
    }

    /// The app ends for `reason`: what waits is installed, or not (`rules::exit_action`), once. `replaceable` is asked at
    /// this moment, not remembered: without it the plugin would ask for an administrator's password. On the main thread
    /// only: the plugin waits for that one.
    pub fn end(&self, os: Os, reason: ExitReason, replaceable: impl FnOnce() -> bool) {
        let pending = {
            let mut now = self.lock();
            now.ended = true;
            now.pending.take()
        };
        let restart = match exit_action(os, reason, pending.is_some()) {
            ExitAction::Install => false,
            ExitAction::InstallAndRestart => true,
            ExitAction::Keep => {
                if let Some(Err(error)) = pending.map(|pending| pending.package.keep()) {
                    tracing::warn!(error = %error.error, "the new version is downloaded again the next time");
                }
                return;
            }
            ExitAction::Nothing => return,
        };
        let Some(Pending { offer, package }) = pending.filter(|_| replaceable()) else { return };
        let read = std::fs::read(&package);
        // Before the install: on Windows nothing after it runs.
        drop(package);
        match read.map_err(|error| error.to_string()).and_then(|package| offer.install(&package, restart)) {
            Ok(()) => tracing::info!("Linea {} is installed", offer.version()),
            Err(error) => tracing::error!(%error, "Linea {} was not installed", offer.version()),
        }
    }
}

/// The package of `offer` that another run left in `dir`: the session ended with it waiting, or the app died. Whatever else
/// is there goes, a package cut in the middle too.
fn left_by_another(dir: &Path, offer: &dyn Offer) -> Option<TempPath> {
    let mut found = None;
    for file in std::fs::read_dir(dir).ok()?.flatten() {
        // Gone as it is let go of, unless it is the one.
        let Ok(path) = TempPath::try_from_path(file.path()) else { continue };
        if found.is_none() && std::fs::read(&path).is_ok_and(|package| offer.is_its_own(&package)) {
            found = Some(path);
        }
    }
    found
}

/// No version waits: whatever another run left goes.
fn sweep(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn release_page(version: &str) -> String {
    format!("https://github.com/gabrielaguiar96/linea/releases/tag/v{version}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Version, package, whether the app is to open again.
    type Installed = Arc<Mutex<Vec<(String, Vec<u8>, bool)>>>;

    #[derive(Clone)]
    struct Fake {
        version: &'static str,
        package: Result<&'static [u8], Failure>,
        installed: Installed,
    }

    #[async_trait]
    impl Offer for Fake {
        fn version(&self) -> String {
            self.version.into()
        }

        fn notes(&self) -> Option<String> {
            Some("notes".into())
        }

        async fn download(&self, percent: &(dyn Fn(u8) + Send + Sync)) -> Result<Vec<u8>, Failure> {
            [50, 50, 100].into_iter().for_each(percent);
            self.package.map(<[u8]>::to_vec)
        }

        fn is_its_own(&self, package: &[u8]) -> bool {
            self.package.is_ok_and(|own| own == package)
        }

        fn install(&self, package: &[u8], restart: bool) -> Result<(), String> {
            self.installed.lock().unwrap().push((self.version.into(), package.to_vec(), restart));
            Ok(())
        }
    }

    /// What each look finds, in turn; past the last one, nothing newer.
    struct Script(Mutex<VecDeque<Result<Option<Fake>, Failure>>>);

    #[async_trait]
    impl Source for Script {
        async fn check(&self) -> Result<Option<Arc<dyn Offer>>, Failure> {
            let next = self.0.lock().unwrap().pop_front().unwrap_or(Ok(None))?;
            Ok(next.map(|fake| Arc::new(fake) as Arc<dyn Offer>))
        }
    }

    struct Bench {
        updates: Updates,
        dir: tempfile::TempDir,
        wanted: Arc<AtomicBool>,
        told: Arc<Mutex<Vec<Status>>>,
        installed: Installed,
    }

    type Found<'a> = Result<Option<(&'static str, Result<&'static [u8], Failure>)>, Failure>;

    fn bench(policy: UpdatePolicy, finds: &[Found]) -> Bench {
        let installed = Arc::new(Mutex::new(Vec::new()));
        let finds = finds.iter().map(|find| find.map(|found| found.map(|(version, package)| Fake { version, package, installed: installed.clone() })));
        let source = Box::new(Script(Mutex::new(finds.collect())));
        let dir = tempfile::tempdir().unwrap();
        let wanted = Arc::new(AtomicBool::new(true));
        let told = Arc::new(Mutex::new(Vec::new()));
        let (wants, tells) = (wanted.clone(), told.clone());
        let updates = Updates::new("0.0.1".into(), policy, dir.path().join("updates"), Some(source), move || wants.load(Ordering::SeqCst), move |state| {
            tells.lock().unwrap().push(state.status.clone());
        });
        Bench { updates, dir, wanted, told, installed }
    }

    impl Bench {
        fn packages(&self) -> Vec<Vec<u8>> {
            std::fs::read_dir(self.dir.path().join("updates")).map(|files| files.map(|file| std::fs::read(file.unwrap().path()).unwrap()).collect()).unwrap_or_default()
        }

        fn status(&self) -> Status {
            self.updates.state().status
        }

        /// A file of another run's.
        fn leave(&self, name: &str, package: &[u8]) {
            std::fs::create_dir_all(self.dir.path().join("updates")).unwrap();
            std::fs::write(self.dir.path().join("updates").join(name), package).unwrap();
        }
    }

    const NEW: Found = Ok(Some(("0.0.2", Ok(b"two"))));

    fn ready(version: &str) -> Status {
        Status::Ready { version: version.into() }
    }

    #[tokio::test]
    async fn a_new_version_downloads_without_asking() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
        bench.leave("left", b"half of tw");
        bench.updates.look().await;
        let downloading = |percent| Status::Downloading { version: "0.0.2".into(), percent };
        assert_eq!(*bench.told.lock().unwrap(), [Status::Checking, downloading(None), downloading(Some(50)), downloading(Some(100)), ready("0.0.2")]);
        assert_eq!(bench.packages(), [b"two"], "what another run left of something else is gone");
        assert!(bench.installed.lock().unwrap().is_empty(), "nothing is installed while the app runs");
    }

    #[tokio::test]
    async fn a_failed_download_keeps_nothing() {
        for reason in [Failure::Network, Failure::Signature] {
            let bench = bench(UpdatePolicy::SelfUpdate, &[Ok(Some(("0.0.2", Err(reason)))), NEW]);
            bench.updates.look().await;
            assert_eq!((bench.status(), bench.packages()), (Status::Failed { reason }, vec![]));
            bench.updates.end(Os::Mac, ExitReason::Quit, || true);
            assert!(bench.installed.lock().unwrap().is_empty());
        }
        let bench = bench(UpdatePolicy::SelfUpdate, &[Err(Failure::Manifest), Ok(Some(("0.0.2", Err(Failure::Network)))), NEW]);
        for status in [Status::Failed { reason: Failure::Manifest }, Status::Failed { reason: Failure::Network }, ready("0.0.2")] {
            bench.updates.look().await;
            assert_eq!(bench.status(), status, "the next look starts over");
        }
    }

    #[tokio::test]
    async fn a_newer_version_replaces_the_pending_one() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW, NEW, Err(Failure::Network), Ok(Some(("0.0.3", Err(Failure::Network)))), Ok(Some(("0.0.3", Ok(b"three"))))]);
        bench.updates.look().await;
        let told = bench.told.lock().unwrap().len();
        for _ in 0..3 {
            bench.updates.look().await;
            assert_eq!((bench.status(), bench.packages()), (ready("0.0.2"), vec![b"two".to_vec()]), "the one that waits stays until another is whole");
        }
        assert_eq!(bench.told.lock().unwrap().len(), told, "and nothing else is said meanwhile");
        bench.updates.look().await;
        assert_eq!((bench.status(), bench.packages()), (ready("0.0.3"), vec![b"three".to_vec()]));
    }

    #[tokio::test]
    async fn a_withdrawn_version_is_not_installed() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW, Ok(None)]);
        bench.updates.look().await;
        bench.updates.look().await;
        assert_eq!((bench.status(), bench.packages()), (Status::UpToDate, vec![]));
    }

    #[tokio::test]
    async fn turning_off_discards_the_pending_update() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW, NEW]);
        bench.updates.look().await;
        bench.wanted.store(false, Ordering::SeqCst);
        bench.updates.turned_off();
        assert_eq!((bench.status(), bench.packages()), (Status::Idle, vec![]));
        bench.updates.look().await;
        assert_eq!(bench.status(), Status::Idle, "and nothing is looked for");
        bench.wanted.store(true, Ordering::SeqCst);
        bench.updates.look().await;
        assert_eq!(bench.status(), ready("0.0.2"));
    }

    #[tokio::test]
    async fn turned_off_amid_a_look_it_says_nothing_more() {
        /// The person turns it off as the version starts to come, and it fails.
        struct TurnsOff(Arc<AtomicBool>);
        #[async_trait]
        impl Offer for TurnsOff {
            fn version(&self) -> String {
                "0.0.2".into()
            }
            fn notes(&self) -> Option<String> {
                None
            }
            async fn download(&self, percent: &(dyn Fn(u8) + Send + Sync)) -> Result<Vec<u8>, Failure> {
                percent(50);
                self.0.store(false, Ordering::SeqCst);
                percent(100);
                Err(Failure::Network)
            }
            fn is_its_own(&self, _: &[u8]) -> bool {
                false
            }
            fn install(&self, _: &[u8], _: bool) -> Result<(), String> {
                unreachable!()
            }
        }
        struct Finds(Arc<AtomicBool>);
        #[async_trait]
        impl Source for Finds {
            async fn check(&self) -> Result<Option<Arc<dyn Offer>>, Failure> {
                Ok(Some(Arc::new(TurnsOff(self.0.clone()))))
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let wanted = Arc::new(AtomicBool::new(true));
        let wants = wanted.clone();
        let updates = Updates::new("0.0.1".into(), UpdatePolicy::SelfUpdate, dir.path().join("updates"), Some(Box::new(Finds(wanted.clone()))), move || wants.load(Ordering::SeqCst), |_| ());
        updates.look().await;
        assert_eq!(updates.state().status, Status::Downloading { version: "0.0.2".into(), percent: Some(50) }, "the word that is left is the turning off's");
        updates.turned_off();
        assert_eq!(updates.state().status, Status::Idle);
    }

    #[tokio::test]
    async fn a_look_that_waited_for_another_asks_again_whether_it_is_wanted() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
        let other = bench.updates.looking.lock().await;
        let look = bench.updates.look();
        tokio::pin!(look);
        assert!(tokio::time::timeout(Duration::ZERO, look.as_mut()).await.is_err());
        bench.wanted.store(false, Ordering::SeqCst);
        drop(other);
        look.await;
        assert!(bench.told.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn turned_off_while_it_comes_it_is_not_kept() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[]);
        let package = bench.updates.keep(b"two".to_vec()).await.unwrap();
        bench.wanted.store(false, Ordering::SeqCst);
        let offer = Arc::new(Fake { version: "0.0.2", package: Ok(b"two"), installed: bench.installed.clone() });
        bench.updates.wait(Pending { offer, package });
        assert_eq!((bench.status(), bench.packages()), (Status::Idle, vec![]));
    }

    #[tokio::test]
    async fn an_app_that_cannot_replace_itself_only_tells() {
        let bench = bench(UpdatePolicy::NotifyOnly, &[Ok(Some(("0.0.2", Err(Failure::Network))))]);
        assert_eq!(bench.updates.page(), None);
        bench.updates.look().await;
        let url = "https://github.com/gabrielaguiar96/linea/releases/tag/v0.0.2".to_string();
        assert_eq!(bench.status(), Status::Available { version: "0.0.2".into(), notes: Some("notes".into()), url: url.clone() }, "with no download");
        assert_eq!(bench.updates.page(), Some(url));
    }

    #[tokio::test(start_paused = true)]
    async fn it_looks_after_30_s_and_every_6_h() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[Ok(None), NEW]);
        let looks = async {
            tokio::time::sleep(FIRST_CHECK - Duration::from_secs(1)).await;
            assert_eq!(bench.status(), Status::Idle);
            tokio::time::sleep(Duration::from_secs(2)).await;
            assert_eq!(bench.status(), Status::UpToDate);
            tokio::time::sleep(CHECK_EVERY - Duration::from_secs(5)).await;
            assert_eq!(bench.status(), Status::UpToDate);
            tokio::time::sleep(Duration::from_secs(5)).await;
            while bench.status() != ready("0.0.2") {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::select! {
            () = bench.updates.keep_looking() => unreachable!(),
            () = looks => {}
        }
    }

    #[tokio::test]
    async fn off_or_with_no_source_nothing_is_looked_for() {
        let off = bench(UpdatePolicy::Off, &[NEW]);
        off.updates.keep_looking().await;
        off.updates.look().await;
        assert!(off.told.lock().unwrap().is_empty());
        let none = Updates::new("0.0.1".into(), UpdatePolicy::SelfUpdate, off.dir.path().join("updates"), None, || true, |_| ());
        none.keep_looking().await;
        assert_eq!(none.state(), UpdateState { current: "0.0.1".into(), policy: UpdatePolicy::Off, status: Status::Idle });
    }

    #[tokio::test]
    async fn the_exit_installs_once_what_waits() {
        for (reason, restart) in [(ExitReason::Quit, false), (ExitReason::RestartNow, true)] {
            let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
            bench.updates.look().await;
            bench.updates.end(Os::Linux, reason, || true);
            bench.updates.end(Os::Linux, ExitReason::SystemExit, || true);
            assert_eq!(*bench.installed.lock().unwrap(), [("0.0.2".to_string(), b"two".to_vec(), restart)]);
            assert_eq!(bench.packages(), Vec::<Vec<u8>>::new());
        }
    }

    #[tokio::test]
    async fn what_cannot_be_replaced_is_not_installed() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
        bench.updates.look().await;
        bench.updates.end(Os::Mac, ExitReason::Quit, || false);
        assert_eq!((bench.installed.lock().unwrap().len(), bench.packages()), (0, vec![]));
    }

    #[tokio::test]
    async fn a_session_that_ends_leaves_the_package_to_the_next_run() {
        for os in [Os::Linux, Os::Windows] {
            let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
            bench.updates.look().await;
            bench.updates.end(os, ExitReason::SystemExit, || true);
            assert_eq!((bench.installed.lock().unwrap().len(), bench.packages()), (0, vec![b"two".to_vec()]), "{os:?}");
        }
    }

    #[tokio::test]
    async fn what_another_run_left_is_not_downloaded_again() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
        bench.leave("half", b"tw");
        bench.leave("whole", b"two");
        bench.updates.look().await;
        assert_eq!(*bench.told.lock().unwrap(), [Status::Checking, ready("0.0.2")]);
        assert_eq!(bench.packages(), [b"two"], "the rest is gone");
        bench.updates.end(Os::Linux, ExitReason::Quit, || true);
        assert_eq!(*bench.installed.lock().unwrap(), [("0.0.2".to_string(), b"two".to_vec(), false)]);
    }

    #[tokio::test]
    async fn with_no_version_to_put_in_nothing_is_left() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[Ok(None)]);
        bench.leave("old", b"one");
        bench.updates.look().await;
        assert_eq!((bench.status(), bench.packages()), (Status::UpToDate, vec![]));
        bench.leave("old", b"one");
        bench.updates.turned_off();
        assert_eq!(bench.packages(), Vec::<Vec<u8>>::new());
    }

    #[tokio::test]
    async fn what_comes_after_the_exit_is_not_kept() {
        let bench = bench(UpdatePolicy::SelfUpdate, &[NEW]);
        bench.updates.end(Os::Mac, ExitReason::Quit, || true);
        bench.updates.look().await;
        assert_eq!(bench.packages(), Vec::<Vec<u8>>::new());
    }

    #[test]
    fn the_state_on_the_wire() {
        let state = UpdateState { current: "0.0.1".into(), policy: UpdatePolicy::SelfUpdate, status: ready("0.0.2") };
        assert_eq!(serde_json::to_string(&state).unwrap(), r#"{"current":"0.0.1","policy":"selfUpdate","status":"ready","version":"0.0.2"}"#);
        assert_eq!(serde_json::to_string(&Status::UpToDate).unwrap(), r#"{"status":"upToDate"}"#);
    }
}
