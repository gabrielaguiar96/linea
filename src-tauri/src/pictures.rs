//! The pictures the page asks for, as `data:` URLs, and the one it is about to: the cover of the next song of Linea's player,
//! downloaded before that song begins (`linea_core::artwork::PictureAhead`). That one is in memory alone and goes to the first
//! who asks for it: nothing of YouTube's is kept on disk (`linea_core::artwork::data_url`).
use std::sync::{Mutex, MutexGuard};

use linea_core::artwork::PictureAhead;
use tokio::sync::watch;

pub struct Pictures {
    /// How many the page waits for.
    asked: watch::Sender<usize>,
    /// The one that is ready: its address, and it.
    ready: Mutex<Option<(String, String)>>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { asked: watch::Sender::new(0), ready: Mutex::default() }
    }
}

/// One the page waits for, until it is dropped.
struct Asked<'a>(&'a watch::Sender<usize>);

impl<'a> Asked<'a> {
    fn new(asked: &'a watch::Sender<usize>) -> Self {
        asked.send_modify(|asked| *asked += 1);
        Self(asked)
    }
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|asked| *asked -= 1);
    }
}

impl Pictures {
    fn ready(&self) -> MutexGuard<'_, Option<(String, String)>> {
        self.ready.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The picture at `url`, for the page: the one that is ready, if it is that, or by a download now.
    pub async fn get(&self, url: &str) -> Option<String> {
        let ready = self.ready().take_if(|(of, _)| of == url);
        if let Some((_, picture)) = ready {
            return Some(picture);
        }
        let _asked = Asked::new(&self.asked);
        fetched(url).await
    }
}

#[async_trait::async_trait]
impl PictureAhead for Pictures {
    /// Only while the page waits for none: what is on the screen comes first.
    async fn get_ready(&self, url: &str) {
        if self.ready().as_ref().is_some_and(|(of, _)| of == url) {
            return;
        }
        let _ = self.asked.subscribe().wait_for(|asked| *asked == 0).await;
        if let Some(picture) = fetched(url).await {
            *self.ready() = Some((url.to_string(), picture));
        }
    }
}

/// Only iTunes covers and YouTube's image hosts (and, in a control build, the e2e's local iTunes and
/// local YouTube Music: `crate::app_state::local_itunes`, `crate::app_state::local_innertube`).
async fn fetched(url: &str) -> Option<String> {
    let dir = linea_core::artwork::default_artwork_dir();
    #[cfg(feature = "control")]
    let fetched = linea_core::artwork::artwork_data_url_also(
        url,
        &dir,
        linea_core::artwork::LocalImages { covers: crate::app_state::local_itunes(), thumbnails: crate::app_state::local_innertube() },
    )
    .await;
    #[cfg(not(feature = "control"))]
    let fetched = linea_core::artwork::artwork_data_url(url, &dir).await;
    fetched.map_err(|error| tracing::warn!(%error, "cover not fetched")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn the_one_that_is_ready_goes_to_who_asks_for_it_once() {
        let pictures = Pictures::default();
        *pictures.ready() = Some(("https://i.ytimg.com/next".into(), "data:next".into()));
        assert_eq!(pictures.get("https://nowhere.invalid/other").await, None, "another is not it");
        assert_eq!(pictures.get("https://i.ytimg.com/next").await.as_deref(), Some("data:next"));
        assert_eq!(*pictures.ready(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn the_next_songs_waits_for_what_the_page_asked_for() {
        let pictures = Pictures::default();
        // An address no picture is taken from: it is answered at once, with nothing asked of the network.
        let next = "https://nowhere.invalid/next";
        let asked = Asked::new(&pictures.asked);
        assert!(tokio::time::timeout(Duration::from_secs(60), pictures.get_ready(next)).await.is_err());
        drop(asked);
        assert!(tokio::time::timeout(Duration::from_secs(1), pictures.get_ready(next)).await.is_ok());
    }
}
