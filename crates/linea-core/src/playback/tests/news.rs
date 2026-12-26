//! What is new is shown at once, and not at the next turn of a clock (`PlaybackHub::news`).
use super::*;
use crate::player::{ItemSource, Queue, QueueItem, QueueOp, YouTubePlayer};

/// Whether there is news within `ms`.
async fn news_within(hub: &PlaybackHub, ms: u64) -> bool {
    tokio::time::timeout(Duration::from_millis(ms), hub.news()).await.is_ok()
}

#[tokio::test(start_paused = true)]
async fn lyrics_and_a_cover_are_told_of_as_they_land() {
    let (hub, fake, _dir) = hub(vec![("the cure", 400)]);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    assert!(!news_within(&hub, 390).await, "they are still on their way");
    assert!(news_within(&hub, 20).await);
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
    assert!(!news_within(&hub, 5_000).await, "once");

    // The cover comes at the second ask, 2 s after the first: by then the lyrics have been told of.
    let (hub, fake, _dir) = hub_with_art(1);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    while news_within(&hub, 1_000).await {}
    let state = hub.state(0);
    assert_eq!((state.lyrics.status, state.artwork.status), (LyricsStatus::Found, ArtworkStatus::None));
    assert!(news_within(&hub, 1_500).await);
    assert_eq!(hub.state(0).artwork.status, ArtworkStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn another_song_of_lineas_player_is_told_of_at_once() {
    let item = |id: &str| QueueItem { video_id: id.into(), title: Some(id.into()), channel: None, duration_ms: None, thumbnail_url: None, unplayable: None, from: ItemSource::Innertube, pair: None };
    let player = Arc::new(YouTubePlayer::new(Queue { items: vec![item("one"), item("two")], ..Queue::default() }, Arc::new(|_| {}), Arc::new(|_: &Queue| {})));
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let hub = PlaybackHub::with_options(player.clone(), Arc::new(resolver), HubOptions { player: Some(player.clone()), ..HubOptions::default() });
    player.queue(QueueOp::Play { index: 0 });
    assert!(news_within(&hub, 0).await);
    player.act(PlaybackAction::Next, 0);
    assert!(news_within(&hub, 0).await);
    assert_eq!(hub.state(0).now_playing.map(|np| np.title).as_deref(), Some("two"));
    player.state();
    player.act(PlaybackAction::Next, 0);
    assert!(!news_within(&hub, 5_000).await, "there is no other song");
    player.hide();
    assert!(news_within(&hub, 0).await);
}
