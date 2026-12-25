//! How the lyrics read comes with them, follows their track, and holds as the person turns it off and on.
use super::translation::FakeTranslation;
use super::*;

pub(super) const JA: [&str; 3] = ["夜の海を歩く", "君の声が聞こえる", "明日もきっと"];

/// Lyrics in the words of `lines`, for any track but "a miss"; the first `failures` calls fail.
struct Words {
    lines: Vec<&'static str>,
    failures: usize,
    calls: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl LyricsProvider for Words {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        if track.title == "a miss" {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        if self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < self.failures {
            return Err(ProviderError::Http("connection refused".into()));
        }
        let mut document = synced_doc(&[10_000, 14_000, 18_000]);
        for (line, text) in document.lines.iter_mut().zip(&self.lines) {
            line.text = (*text).into();
        }
        document.source = "lrclib".into();
        document.track_title = track.title.clone();
        document.artist = track.artist.clone();
        Ok(Some(ProviderHit { document, exact: true, ..Default::default() }))
    }
}

pub(super) struct Stage {
    pub hub: PlaybackHub,
    pub fake: Arc<FakeSource>,
    pub sync: Arc<FakeSync>,
    pub translation: Arc<FakeTranslation>,
    _dir: tempfile::TempDir,
}

pub(super) fn stage(lines: [&'static str; 3], failures: usize) -> Stage {
    let dir = tempfile::tempdir().unwrap();
    let words = Words { lines: lines.to_vec(), failures, calls: Default::default() };
    let resolver = Resolver::new(Arc::new(words), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let (fake, sync, translation) = (Arc::new(FakeSource::default()), Arc::new(FakeSync::default()), Arc::new(FakeTranslation::default()));
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { sync: Some(sync.clone()), translation: Some(translation.clone()), ..HubOptions::default() });
    fake.set(Some(now_playing("umi", 15_000, 0, false)));
    Stage { hub, fake, sync, translation, _dir: dir }
}

pub(super) fn read_of(state: &AppState) -> Vec<&str> {
    let lines = state.lyrics.document.iter().flat_map(|document| &document.lines);
    lines.filter_map(|line| Some(state.lyrics.romanization.as_ref()?.get(&line.id)?.as_str())).collect()
}

const READ: [&str; 3] = ["yoru no umi o aruku", "kimi no koe ga kikoeru", "ashita mo kitto"];

#[tokio::test(start_paused = true)]
async fn romanization_lands_with_the_lyrics() {
    let stage = stage(JA, 0);
    // `found` gives the first state that has the lyrics.
    let state = found(&stage.hub).await;
    assert_eq!(read_of(&state), READ);
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(wire["lyrics"]["romanization"]["l0"], READ[0]);
}

#[tokio::test(start_paused = true)]
async fn lyrics_in_latin_letters_have_none() {
    let stage = stage(["one more night", "é só saudade", "na na na"], 0);
    assert_eq!(found(&stage.hub).await.lyrics.romanization, None);
}

#[tokio::test(start_paused = true)]
async fn romanization_follows_the_epoch() {
    let stage = stage(JA, 0);
    found(&stage.hub).await;
    stage.fake.set(Some(now_playing("a miss", 0, 0, true)));
    assert_eq!(stage.hub.state(0).lyrics.romanization, None, "not even before the tick");
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let miss = stage.hub.tick(0).await.lyrics;
    assert_eq!((miss.status, miss.romanization), (LyricsStatus::NotFound, None));
}

#[tokio::test(start_paused = true)]
async fn the_times_of_the_sync_keep_it() {
    let stage = stage(JA, 0);
    found(&stage.hub).await;
    let session = stage.sync.sessions()[0].clone();
    deliver(&session, SyncEvent::Times(vec![Some(11_000), Some(15_000), Some(19_000)])).await;
    let state = stage.hub.tick(0).await;
    assert_eq!(times_of(state.lyrics.document.as_ref().unwrap())[0], Some(11_000));
    assert_eq!(read_of(&state), READ);
}

#[tokio::test(start_paused = true)]
async fn try_again_brings_it_too() {
    let stage = stage(JA, 1);
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(stage.hub.tick(0).await.lyrics.status, LyricsStatus::Retrying);
    assert!(stage.hub.retry_lyrics().await);
    assert_eq!(read_of(&stage.hub.state(0)), READ);
}

#[tokio::test(start_paused = true)]
async fn it_goes_and_comes_back_with_the_person() {
    let stage = stage(JA, 0);
    found(&stage.hub).await;
    stage.hub.set_aux_prefs(AuxPrefs { romanize: false, translate: None });
    assert_eq!(stage.hub.state(0).lyrics.romanization, None, "at once");
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None);
    stage.hub.set_aux_prefs(AuxPrefs { romanize: true, translate: None });
    assert_eq!(read_of(&stage.hub.state(0)), READ, "read already: at once");
}

/// The tray and the control server call from threads with no runtime.
#[tokio::test(start_paused = true)]
async fn turned_on_in_the_middle_the_lyrics_are_read_then() {
    let stage = stage(JA, 0);
    stage.hub.set_aux_prefs(AuxPrefs { romanize: false, translate: None });
    assert_eq!(found(&stage.hub).await.lyrics.romanization, None);
    let hub = stage.hub.clone();
    std::thread::spawn(move || hub.set_aux_prefs(AuxPrefs { romanize: true, translate: None })).join().expect("no runtime is needed");
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(read_of(&stage.hub.tick(0).await), READ);
}

#[tokio::test(start_paused = true)]
async fn what_was_read_for_a_track_that_is_gone_never_lands() {
    let stage = stage(JA, 0);
    stage.hub.set_aux_prefs(AuxPrefs { romanize: false, translate: None });
    found(&stage.hub).await;
    stage.hub.set_aux_prefs(AuxPrefs { romanize: true, translate: None });
    stage.hub.tick(0).await; // asked
    stage.fake.set(Some(now_playing("a miss", 0, 0, true)));
    stage.hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(stage.hub.tick(0).await.lyrics.romanization, None);
}
