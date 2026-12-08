//! A resource the app starts on its first use and keeps for its whole life. The speech server and
//! yt-dlp are never started with the app: the model is a first-use download, and the server holds
//! GB of RAM.

use std::future::Future;
use std::pin::Pin;

type Starting<T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send>>;
type Start<T, E> = Box<dyn Fn() -> Starting<T, E> + Send + Sync>;

/// Started by the first `get`; first calls made at the same time wait for that one start. A failed
/// start is that call's error and leaves the resource unstarted, so the next `get` starts it again.
pub(crate) struct OnDemand<T, E> {
    cell: tokio::sync::OnceCell<T>,
    start: Start<T, E>,
}

impl<T, E> OnDemand<T, E> {
    pub(crate) fn new(start: impl Fn() -> Starting<T, E> + Send + Sync + 'static) -> Self {
        Self { cell: tokio::sync::OnceCell::new(), start: Box::new(start) }
    }

    pub(crate) async fn get(&self) -> Result<&T, E> {
        self.cell.get_or_try_init(|| (self.start)()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::Arc;
    use std::time::Duration;

    /// Fails its first `failures` starts; every start is counted and takes 50 ms, long enough for
    /// calls made at the same time to overlap.
    fn counted(failures: usize) -> (OnDemand<usize, String>, Arc<AtomicUsize>) {
        let starts = Arc::new(AtomicUsize::new(0));
        let counter = starts.clone();
        let on_demand = OnDemand::new(move || -> Starting<usize, String> {
            let n = counter.fetch_add(1, SeqCst);
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if n < failures {
                    Err(format!("start {n} failed"))
                } else {
                    Ok(n)
                }
            })
        });
        (on_demand, starts)
    }

    #[tokio::test]
    async fn nothing_starts_before_the_first_use() {
        let (_on_demand, starts) = counted(0);
        tokio::task::yield_now().await;
        assert_eq!(starts.load(SeqCst), 0);
    }

    #[tokio::test]
    async fn a_started_resource_is_kept() {
        let (on_demand, starts) = counted(0);
        assert_eq!(on_demand.get().await, Ok(&0));
        assert_eq!(on_demand.get().await, Ok(&0));
        assert_eq!(starts.load(SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_start_is_tried_again_by_the_next_call_only() {
        let (on_demand, starts) = counted(1);
        assert_eq!(on_demand.get().await, Err("start 0 failed".to_string()));
        assert_eq!(starts.load(SeqCst), 1, "one call, one start: no retry inside the call");
        assert_eq!(on_demand.get().await, Ok(&1));
        assert_eq!(on_demand.get().await, Ok(&1));
        assert_eq!(starts.load(SeqCst), 2);
    }

    #[tokio::test]
    async fn first_calls_at_the_same_time_share_one_start() {
        let (on_demand, starts) = counted(0);
        let (a, b) = tokio::join!(on_demand.get(), on_demand.get());
        assert_eq!((a, b), (Ok(&0), Ok(&0)));
        assert_eq!(starts.load(SeqCst), 1);
    }
}
