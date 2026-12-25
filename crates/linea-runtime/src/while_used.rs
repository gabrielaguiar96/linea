//! A resource that holds hundreds of MB or GB: started by its first use, kept between uses that come close to each other,
//! and gone once nobody used it for a while, or at once when it is no longer wanted.

use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use tokio::time::Instant;

type Starting<T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send>>;
type Start<T, E> = Box<dyn Fn() -> Starting<T, E> + Send + Sync>;

struct Slot<T> {
    kept: Option<Arc<T>>,
    /// When the last use ended.
    used: Instant,
    /// How many times it was let go by [`WhileUsed::release`]: a start that one of them overtook is not kept.
    releases: u64,
}

type Shared<T> = Mutex<Slot<T>>;

fn slot<T>(shared: &Shared<T>) -> MutexGuard<'_, Slot<T>> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct WhileUsed<T, E> {
    shared: Arc<Shared<T>>,
    start: Start<T, E>,
    /// One start at a time: whoever comes meanwhile waits for it.
    starting: tokio::sync::Mutex<()>,
    idle: Duration,
}

/// The resource, in use until this is dropped.
pub struct Use<T> {
    resource: Arc<T>,
    shared: Arc<Shared<T>>,
}

impl<T> Deref for Use<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.resource
    }
}

impl<T> Drop for Use<T> {
    fn drop(&mut self) {
        slot(&self.shared).used = Instant::now();
    }
}

impl<T: Send + Sync + 'static, E> WhileUsed<T, E> {
    /// `idle`: how long after its last use it is let go.
    pub fn new(idle: Duration, start: impl Fn() -> Starting<T, E> + Send + Sync + 'static) -> Self {
        let slot = Slot { kept: None, used: Instant::now(), releases: 0 };
        Self { shared: Arc::new(Mutex::new(slot)), start: Box::new(start), starting: tokio::sync::Mutex::new(()), idle }
    }

    /// The resource if it is there; starts nothing.
    pub fn current(&self) -> Option<Use<T>> {
        slot(&self.shared).kept.clone().map(|resource| self.using(resource))
    }

    fn using(&self, resource: Arc<T>) -> Use<T> {
        Use { resource, shared: self.shared.clone() }
    }

    /// The resource, started when it is not there. A failed start is that call's error, and the next `get` starts it again; a
    /// caller that goes meanwhile takes its start with it.
    pub async fn get(&self) -> Result<Use<T>, E> {
        if let Some(there) = self.current() {
            return Ok(there);
        }
        let _starting = self.starting.lock().await;
        if let Some(there) = self.current() {
            return Ok(there);
        }
        let releases = slot(&self.shared).releases;
        let resource = Arc::new((self.start)().await?);
        let mut slot = slot(&self.shared);
        if slot.releases == releases {
            slot.kept = Some(resource.clone());
            tokio::spawn(let_go(Arc::downgrade(&self.shared), Arc::downgrade(&resource), self.idle));
        }
        drop(slot);
        Ok(self.using(resource))
    }

    /// Lets it go now: it ends here, or with the use under way. Never waits, on any thread, with a runtime or not.
    pub fn release(&self) {
        let mut slot = slot(&self.shared);
        slot.releases += 1;
        let gone = slot.kept.take();
        drop(slot);
        drop(gone);
    }
}

/// Lets `resource` go once it was not used for `idle`. Ends with it, however it goes.
async fn let_go<T>(shared: Weak<Shared<T>>, resource: Weak<T>, idle: Duration) {
    loop {
        // Under the lock nobody starts to use it.
        let (gone, wait) = {
            let Some(shared) = shared.upgrade() else { return };
            let mut slot = slot(&shared);
            let Some(kept) = slot.kept.as_ref().filter(|kept| std::ptr::eq(Arc::as_ptr(kept), resource.as_ptr())) else { return };
            let wait = if Arc::strong_count(kept) > 1 { idle } else { idle.saturating_sub(slot.used.elapsed()) };
            (if wait.is_zero() { slot.kept.take() } else { None }, wait)
        };
        if gone.is_some() {
            return;
        }
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    const IDLE: Duration = Duration::from_secs(300);

    /// Says when it goes.
    struct Thing(usize, Arc<AtomicUsize>);

    impl Drop for Thing {
        fn drop(&mut self) {
            self.1.fetch_add(1, SeqCst);
        }
    }

    /// The first `failures` starts fail; each takes 50 ms. The starts and the ends so far.
    fn thing(failures: usize) -> (Arc<WhileUsed<Thing, usize>>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let (starts, ends) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (started, ended) = (starts.clone(), ends.clone());
        let start = move || -> Starting<Thing, usize> {
            let (n, ended) = (started.fetch_add(1, SeqCst), ended.clone());
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if n < failures { Err(n) } else { Ok(Thing(n, ended)) }
            })
        };
        (Arc::new(WhileUsed::new(IDLE, start)), starts, ends)
    }

    async fn pass(time: Duration) {
        tokio::time::sleep(time).await;
    }

    #[tokio::test(start_paused = true)]
    async fn uses_close_to_each_other_share_one_start() {
        let (thing, starts, ends) = thing(1);
        assert!(thing.current().is_none(), "nothing before it is used");
        assert_eq!(thing.get().await.err(), Some(0));
        let (a, b) = tokio::join!(thing.get(), thing.get());
        assert_eq!((a.ok().unwrap().0, b.ok().unwrap().0), (1, 1));
        for _ in 0..5 {
            pass(IDLE - Duration::from_secs(1)).await;
            assert_eq!(thing.get().await.ok().unwrap().0, 1, "each use counts anew");
        }
        assert_eq!((starts.load(SeqCst), ends.load(SeqCst)), (2, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn it_goes_when_nobody_used_it_for_a_while_and_comes_back() {
        let (thing, _, ends) = thing(0);
        drop(thing.get().await);
        pass(IDLE - Duration::from_secs(1)).await;
        assert_eq!(ends.load(SeqCst), 0);
        pass(Duration::from_secs(2)).await;
        assert_eq!(ends.load(SeqCst), 1);
        assert_eq!(thing.get().await.ok().unwrap().0, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_use_that_lasts_is_never_idle() {
        let (thing, _, ends) = thing(0);
        let long = thing.get().await.ok().unwrap();
        pass(3 * IDLE).await;
        assert_eq!(ends.load(SeqCst), 0);
        drop(long);
        pass(IDLE - Duration::from_secs(1)).await;
        assert_eq!(ends.load(SeqCst), 0, "from the end of the use on");
        pass(Duration::from_secs(2)).await;
        assert_eq!(ends.load(SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn released_it_goes_at_once_or_with_the_use_under_way() {
        let (thing, _, ends) = thing(0);
        drop(thing.get().await);
        let other = thing.clone();
        std::thread::spawn(move || other.release()).join().expect("no runtime is needed");
        assert_eq!(ends.load(SeqCst), 1);
        let under_way = thing.get().await.ok().unwrap();
        thing.release();
        assert_eq!(ends.load(SeqCst), 1);
        drop(under_way);
        assert_eq!(ends.load(SeqCst), 2);
        assert_eq!(thing.get().await.ok().unwrap().0, 2, "wanted again, it starts again");
    }

    #[tokio::test(start_paused = true)]
    async fn a_start_that_a_release_overtook_is_not_kept() {
        let (thing, _, ends) = thing(0);
        let starting = tokio::spawn({
            let thing = thing.clone();
            async move { thing.get().await.ok().unwrap().0 }
        });
        pass(Duration::from_millis(10)).await;
        thing.release();
        assert_eq!(starting.await.unwrap(), 0);
        assert_eq!(ends.load(SeqCst), 1);
        assert!(thing.current().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn it_goes_with_its_owner() {
        let (thing, _, ends) = thing(0);
        drop(thing.get().await);
        drop(thing);
        assert_eq!(ends.load(SeqCst), 1);
    }
}
