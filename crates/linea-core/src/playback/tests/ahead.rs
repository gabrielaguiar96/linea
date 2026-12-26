//! The next song of Linea's player is made ready before it begins, and never beside what the one that plays needs.
use std::collections::HashMap;
use std::sync::Mutex;

use super::*;
use crate::artwork::PictureAhead;
use crate::player::{ItemSource, Queue, QueueItem, QueueOp, YouTubePlayer};
use crate::youtube::{Pair, ResultKind};

const OF_ANOTHER: &str = "of another recording";
const IN_PART: &str = "in part";

/// LRCLIB with lyrics for every title but "a miss", `takes` later: what it was asked for, and what it answered. The times of
/// [`OF_ANOTHER`] are of a longer recording, and [`IN_PART`] is what came with some of the questions unanswered.
#[derive(Default)]
struct Catalog {
    takes: Mutex<Duration>,
    asked: Mutex<Vec<LyricsTrackRequest>>,
    answered: Mutex<Vec<String>>,
}

impl Catalog {
    fn titles(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().map(|track| track.title.clone()).collect()
    }
}

#[async_trait]
impl LyricsProvider for Catalog {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        self.asked.lock().unwrap().push(track.clone());
        let takes = *self.takes.lock().unwrap();
        tokio::time::sleep(takes).await;
        self.answered.lock().unwrap().push(track.title.clone());
        if track.title == "a miss" {
            return Ok(None);
        }
        let mut document = synced_doc(&std::array::from_fn::<_, 12, _>(|i| 10_000 + 4_000 * i as u64));
        (document.source, document.track_title, document.artist) = ("lrclib".into(), track.title.clone(), track.artist.clone());
        document.catalog_id = Some(12);
        document.lines[0].text = "夜の海を歩いていた、君の声が聞こえるまで".into();
        document.length_ms = (track.title == OF_ANOTHER).then_some(198_000);
        Ok(Some(ProviderHit { document, exact: true, unanswered: track.title == IN_PART, ..Default::default() }))
    }
}

/// The pictures that were made ready.
#[derive(Default)]
struct Shelf(Mutex<Vec<String>>);

#[async_trait]
impl PictureAhead for Shelf {
    async fn get_ready(&self, url: &str) {
        self.0.lock().unwrap().push(url.into());
    }
}

/// Knows every language, and never answers in less than 3 s: what it was asked for.
#[derive(Default)]
struct Slow(Mutex<Vec<(String, i64)>>);

#[async_trait]
impl TranslationProvider for Slow {
    fn speaks(&self, _: &str, _: Target) -> bool {
        true
    }
    async fn kept(&self, _: &TranslationRequest) -> Option<HashMap<String, String>> {
        None
    }
    async fn translate(&self, request: &TranslationRequest) -> Translated {
        self.0.lock().unwrap().push((request.source.clone(), request.id));
        tokio::time::sleep(Duration::from_secs(3)).await;
        Translated::Never
    }
}

struct Playing {
    translation: Arc<Slow>,
    hub: PlaybackHub,
    player: Arc<YouTubePlayer>,
    catalog: Arc<Catalog>,
    shelf: Arc<Shelf>,
    fake: Arc<FakeSource>,
    _dir: tempfile::TempDir,
}

fn song(id: &str) -> QueueItem {
    QueueItem {
        video_id: id.into(),
        title: Some(id.into()),
        channel: Some("Olivia Rodrigo".into()),
        duration_ms: Some(120_000),
        thumbnail_url: Some(format!("https://yt3.googleusercontent.com/{id}=w544-h544-l90-rj")),
        unplayable: None,
        from: ItemSource::Innertube,
        pair: None,
    }
}

fn cover(id: &str) -> String {
    format!("https://yt3.googleusercontent.com/{id}=w1200-h1200-l90-rj")
}

impl Playing {
    /// The first of `items` plays.
    fn first_of(items: Vec<QueueItem>) -> Self {
        let player = Arc::new(YouTubePlayer::new(Queue { items, ..Queue::default() }, Arc::new(|_| {}), Arc::new(|_: &Queue| {})));
        player.set_recording(ResultKind::Song);
        player.queue(QueueOp::Play { index: 0 });
        let dir = tempfile::tempdir().unwrap();
        let (translation, catalog, shelf, fake) = (Arc::new(Slow::default()), Arc::new(Catalog::default()), Arc::new(Shelf::default()), Arc::new(FakeSource::default()));
        let resolver = Resolver::new(catalog.clone(), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
        let options = HubOptions {
            player: Some(player.clone()),
            pictures: Some(shelf.clone()),
            translation: Some(translation.clone()),
            artwork: Some(Arc::new(FakeArtwork { failures: 0, calls: Default::default() })),
            ..HubOptions::default()
        };
        let router = Arc::new(SourceRouter::new(Some(fake.clone()), Some(player.clone()), None));
        Self { hub: PlaybackHub::with_options(router, Arc::new(resolver), options), translation, player, catalog, shelf, fake, _dir: dir }
    }

    /// As the app's ticker, for `seconds`.
    async fn ticks(&self, seconds: u64) -> AppState {
        for _ in 0..seconds * 4 {
            self.hub.tick(now_ms()).await;
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        self.hub.tick(now_ms()).await
    }

    /// The next song begins: as its lyrics come, looked at whenever there is news, and how long they took.
    async fn next(&self) -> (AppState, Duration) {
        self.player.act(PlaybackAction::Next, 0);
        let from = tokio::time::Instant::now();
        let mut state = self.hub.tick(now_ms()).await;
        while state.lyrics.status == LyricsStatus::Loading {
            self.hub.news().await;
            state = self.hub.tick(now_ms()).await;
        }
        (state, from.elapsed())
    }

    fn pictures(&self) -> Vec<String> {
        self.shelf.0.lock().unwrap().clone()
    }
}

#[tokio::test(start_paused = true)]
async fn the_next_song_has_its_lyrics_and_its_cover_before_it_begins() {
    let app = Playing::first_of(vec![song("one"), song("two"), song("three")]);
    *app.catalog.takes.lock().unwrap() = Duration::from_millis(600);
    assert_eq!(app.ticks(5).await.lyrics.status, LyricsStatus::Found);
    assert_eq!((app.catalog.titles(), app.pictures()), (vec!["one".into(), "two".into()], vec![cover("two")]), "the next one alone, once");
    let (state, took) = app.next().await;
    assert!(took < Duration::from_millis(100), "at once: {took:?}");
    assert_eq!((state.lyrics.status, state.lyrics.origin), (LyricsStatus::Found, Some(ResolutionOrigin::Cache)));
    assert_eq!(state.now_playing.unwrap().title, "two");
    app.ticks(5).await;
    assert_eq!((app.catalog.titles(), app.pictures()), (vec!["one".into(), "two".into(), "three".into()], vec![cover("two"), cover("three")]));
}

#[tokio::test(start_paused = true)]
async fn the_next_songs_translation_is_asked_for_too_and_holds_nothing_back() {
    let app = Playing::first_of(vec![song("one"), song("two")]);
    app.ticks(5).await;
    assert_eq!(app.translation.0.lock().unwrap().len(), 0, "nobody wants one");
    let app = Playing::first_of(vec![song("one"), song("two")]);
    app.hub.set_aux_prefs(AuxPrefs { romanize: true, translate: Some(Target::Pt) });
    app.ticks(2).await;
    assert_eq!(*app.translation.0.lock().unwrap(), [("lrclib".to_string(), 12), ("lrclib".to_string(), 12)], "its own, and the next one's");
    assert_eq!(app.pictures(), [cover("two")], "after all that the song needs to begin");
    let (state, took) = app.next().await;
    assert!(took < Duration::from_millis(100), "{took:?}");
    assert_eq!(state.lyrics.status, LyricsStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn it_waits_for_all_that_the_song_that_plays_needs() {
    let app = Playing::first_of(vec![song("one"), song("two")]);
    *app.catalog.takes.lock().unwrap() = Duration::from_millis(2_000);
    app.ticks(2).await;
    assert_eq!(app.catalog.titles(), ["one"]);
    app.ticks(5).await;
    assert_eq!(app.catalog.titles(), ["one", "two"]);
    // One with no lyrics needs none.
    let app = Playing::first_of(vec![song("a miss"), song("two")]);
    app.ticks(5).await;
    assert_eq!(app.catalog.titles(), ["a miss", "two"]);
}

#[tokio::test(start_paused = true)]
async fn what_is_on_its_way_stops_as_the_queue_changes() {
    let app = Playing::first_of(vec![song("one"), song("two"), song("three")]);
    app.ticks(1).await;
    *app.catalog.takes.lock().unwrap() = Duration::from_millis(2_500);
    app.ticks(1).await;
    assert_eq!(app.catalog.titles(), ["one", "two"]);
    app.player.queue(QueueOp::Remove { index: 1 });
    app.ticks(5).await;
    assert_eq!((app.catalog.titles(), app.pictures()), (vec!["one".into(), "two".into(), "three".into()], vec![cover("three")]));
    assert_eq!(*app.catalog.answered.lock().unwrap(), ["one", "three"], "nobody waited for the one that left");
    // Nothing is next: nothing is looked for.
    app.player.queue(QueueOp::Remove { index: 1 });
    app.ticks(5).await;
    assert_eq!(app.catalog.titles().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn going_from_song_to_song_looks_for_none_of_the_ones_in_between() {
    let app = Playing::first_of(["one", "two", "three", "four", "five"].map(song).to_vec());
    for _ in 0..3 {
        app.hub.tick(now_ms()).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        app.hub.tick(now_ms()).await;
        app.player.act(PlaybackAction::Next, 0);
    }
    assert_eq!(app.catalog.titles(), ["one", "two", "three"], "each as it played");
    app.ticks(5).await;
    assert_eq!(app.catalog.titles(), ["one", "two", "three", "four", "five"]);
}

/// With both recordings, what is looked for is what the song that begins is looked for with: the song's, whichever plays.
#[tokio::test(start_paused = true)]
async fn it_is_looked_for_as_it_will_be_once_it_plays() {
    let clip = QueueItem {
        video_id: "clip".into(),
        duration_ms: Some(150_000),
        thumbnail_url: Some(VIDEO_PICTURE.into()),
        pair: Some(Pair { video_id: "its-song".into(), kind: ResultKind::Song, duration_ms: Some(120_000), thumbnail_url: Some(SONG_PICTURE.into()), segments: vec![] }),
        ..song("two")
    };
    let video = QueueItem { thumbnail_url: Some(VIDEO_PICTURE.into()), ..song(NOT_IN_THE_CATALOG) };
    let app = Playing::first_of(vec![song("one"), clip, video]);
    app.ticks(5).await;
    let ahead = app.catalog.asked.lock().unwrap()[1].clone();
    assert_eq!((ahead.video_id.as_deref(), ahead.duration_ms), (Some("its-song"), Some(120_000)));
    app.player.act(PlaybackAction::Next, 0);
    app.ticks(5).await;
    // The song's own cover, and, for a video the catalog does not know, its picture.
    assert_eq!(app.pictures(), [SONG_COVER, VIDEO_PICTURE]);
    assert_eq!(app.catalog.titles(), ["one", "two", NOT_IN_THE_CATALOG], "found ready, whatever plays of it");
}

/// The rules of the song that plays are the next one's too.
#[tokio::test(start_paused = true)]
async fn ready_with_the_times_of_another_recording_it_is_read_with_no_line_lit() {
    let app = Playing::first_of(vec![song("one"), song(OF_ANOTHER)]);
    app.ticks(5).await;
    let (state, _) = app.next().await;
    assert_eq!((state.lyrics.status, state.lyrics.origin), (LyricsStatus::Found, Some(ResolutionOrigin::Cache)));
    let document = state.lyrics.document.unwrap();
    assert_eq!((document.synced, document.lines.len(), document.length_ms), (false, 12, Some(198_000)));
    assert!(document.lines.iter().all(|line| line.timestamp_ms.is_none()));
}

#[tokio::test(start_paused = true)]
async fn an_answer_in_part_is_not_kept_for_the_next_song() {
    let app = Playing::first_of(vec![song("one"), song(IN_PART)]);
    app.ticks(5).await;
    assert_eq!(app.catalog.titles(), ["one", IN_PART]);
    let (state, _) = app.next().await;
    assert_eq!((state.lyrics.status, state.lyrics.origin), (LyricsStatus::Found, Some(ResolutionOrigin::Lrclib)));
    assert_eq!(app.catalog.titles(), ["one", IN_PART, IN_PART], "a better one may be there by now");
}

#[tokio::test(start_paused = true)]
async fn a_song_that_lacks_its_artist_or_its_length_is_not_looked_for() {
    let of_no_length = Pair { video_id: "its-song".into(), kind: ResultKind::Song, duration_ms: None, thumbnail_url: None, segments: vec![] };
    for next in [
        QueueItem { channel: None, ..song("two") },
        QueueItem { duration_ms: None, ..song("two") },
        QueueItem { duration_ms: Some(0), ..song("two") },
        // A clip is looked for as its song, whose length is what counts.
        QueueItem { pair: Some(of_no_length), ..song("two") },
    ] {
        let app = Playing::first_of(vec![song("one"), next]);
        app.ticks(5).await;
        assert_eq!(app.catalog.titles(), ["one"]);
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_made_ready_while_another_player_plays() {
    let app = Playing::first_of(vec![song("one"), song("two")]);
    app.fake.set(Some(now_playing("elsewhere", 0, 0, true)));
    app.ticks(5).await;
    assert_eq!((app.catalog.titles(), app.pictures()), (vec!["elsewhere".to_string()], vec![]));
}
