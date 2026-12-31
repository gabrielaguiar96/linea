mod ahead;
mod news;
mod romanization;
mod told;

use super::hub::ARTIST_WAIT;
use super::*;
use crate::lyrics::provider::{LyricsProvider, ProviderError, ProviderHit};
use crate::lyrics::{LyricsCache, ResolutionOrigin, Resolver};
use crate::types::{LyricDocument, LyricLine, LyricsTrackRequest};
use async_trait::async_trait;
use std::sync::Arc;
use std::time::Duration;

fn line(i: usize, ts: Option<u64>) -> LyricLine {
    LyricLine { id: format!("l{i}"), text: format!("line {i}"), timestamp_ms: ts, is_instrumental: false, words: vec![] }
}

fn synced_doc(times: &[u64]) -> LyricDocument {
    LyricDocument {
        synced: true,
        lines: times.iter().enumerate().map(|(i, t)| line(i, Some(*t))).collect(),
        ..Default::default()
    }
}

fn now_playing(title: &str, position_ms: u64, at_ms: u64, playing: bool) -> NowPlaying {
    NowPlaying {
        source: "fake".into(),
        title: title.into(),
        artist: "Olivia Rodrigo".into(),
        album: None,
        duration_ms: Some(214_000),
        position_ms,
        position_at_ms: at_ms,
        playing,
        video_id: None,
        rate_permille: None,
    }
}

#[test]
fn active_line_before_first_line_is_none() {
    assert_eq!(active_line_index(&synced_doc(&[10_000, 14_000]), 9_999), None);
}

#[test]
fn active_line_between_lines_is_the_last_started() {
    assert_eq!(active_line_index(&synced_doc(&[10_000, 14_000, 18_000]), 15_000), Some(1));
}

#[test]
fn active_line_after_last_line_is_last() {
    assert_eq!(active_line_index(&synced_doc(&[10_000, 14_000]), 200_000), Some(1));
}

#[test]
fn active_line_honours_calibration_offset() {
    // The track time of a line is `timestamp + offset` (the old core's `position - offset`, which
    // the ported UI modules also use): an offset of +500 starts the 10 s line at 10.5 s.
    let mut doc = synced_doc(&[10_000, 20_000]);
    doc.calibration_offset_ms = 500;
    assert_eq!(active_line_index(&doc, 10_499), None);
    assert_eq!(active_line_index(&doc, 10_500), Some(0));
    doc.calibration_offset_ms = -500;
    assert_eq!(active_line_index(&doc, 9_500), Some(0));
}

#[test]
fn active_line_unsynced_document_is_none() {
    let mut doc = synced_doc(&[10_000]);
    doc.synced = false;
    assert_eq!(active_line_index(&doc, 50_000), None);
}

#[test]
fn active_line_handles_out_of_order_timestamps() {
    let doc = synced_doc(&[10_000, 30_000, 20_000]);
    assert_eq!(active_line_index(&doc, 9_000), None);
    assert_eq!(active_line_index(&doc, 25_000), Some(2), "the 20 s line has started, the 30 s one has not");
    assert_eq!(active_line_index(&doc, 35_000), Some(1), "the latest start wins");
}

#[test]
fn position_advances_with_the_clock_when_playing() {
    assert_eq!(now_playing("the cure", 60_000, 1_000, true).position_now(3_500), 62_500);
}

#[test]
fn position_does_not_advance_when_paused() {
    assert_eq!(now_playing("the cure", 60_000, 1_000, false).position_now(9_000), 60_000);
}

#[test]
fn position_clamps_to_duration() {
    assert_eq!(now_playing("the cure", 213_000, 0, true).position_now(10_000), 214_000);
}

#[test]
fn track_key_ignores_youtube_noise() {
    let clean = now_playing("the cure", 0, 0, true);
    let mut noisy = clean.clone();
    noisy.title = "Olivia Rodrigo - the cure (Official Video)".into();
    noisy.artist = "OliviaRodrigoVEVO".into();
    assert_eq!(clean.track_key(), noisy.track_key());
}

#[test]
fn track_key_tells_two_videos_of_the_same_song_apart() {
    let without = now_playing("the cure", 0, 0, true);
    let identity = crate::identity::document_identity("the cure", "Olivia Rodrigo");
    assert_eq!(without.track_key(), identity, "without an id, the key of the song alone");
    let (mut clip, mut studio) = (without.clone(), without.clone());
    clip.video_id = Some("OA2YUsJyQI0".into());
    studio.video_id = Some("gqfCRqKDXrA".into());
    assert_ne!(clip.track_key(), studio.track_key(), "same title and channel, two videos");
    assert_eq!(clip.track_key(), format!("{identity}#OA2YUsJyQI0"));
}

#[test]
fn to_request_carries_the_video_id() {
    let mut np = now_playing("the cure", 0, 0, true);
    assert_eq!(np.to_request().video_id, None);
    np.video_id = Some("OA2YUsJyQI0".into());
    assert_eq!(np.to_request().video_id.as_deref(), Some("OA2YUsJyQI0"));
}

#[test]
fn the_video_id_is_optional_in_json() {
    let wire = r#"{"source":"fake","title":"t","artist":"a","positionMs":0,"positionAtMs":0,"playing":true}"#;
    assert_eq!(serde_json::from_str::<NowPlaying>(wire).unwrap().video_id, None);
    let mut np = now_playing("the cure", 0, 0, true);
    np.video_id = Some("OA2YUsJyQI0".into());
    assert_eq!(serde_json::to_value(&np).unwrap()["videoId"], "OA2YUsJyQI0");
}

#[test]
fn fake_source_seek_and_pause() {
    let fake = FakeSource::default();
    assert!(fake.current().is_none());
    fake.set(Some(now_playing("the cure", 60_000, 1_000, true)));
    fake.act(PlaybackAction::Pause, 3_000);
    let paused = fake.current().unwrap();
    assert!(!paused.playing);
    assert_eq!(paused.position_now(10_000), 62_000);
    fake.act(PlaybackAction::Seek(5_000), 10_000);
    assert_eq!(fake.current().unwrap().position_now(20_000), 5_000);
    fake.act(PlaybackAction::Play, 20_000);
    assert_eq!(fake.current().unwrap().position_now(21_000), 6_000);
}

#[test]
fn fake_source_act_reports_whether_a_track_was_there() {
    let fake = FakeSource::default();
    assert!(!fake.act(PlaybackAction::Pause, 0), "nothing playing: nothing to pause");
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert!(fake.act(PlaybackAction::Pause, 0));
}

/// Answers per title, after an optional delay, so tests can stage slow and fast tracks.
struct ScriptedProvider {
    delays_ms: Vec<(&'static str, u64)>,
}

#[async_trait]
impl LyricsProvider for ScriptedProvider {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        let Some((_, delay)) = self.delays_ms.iter().find(|(t, _)| *t == track.title) else {
            return Ok(None);
        };
        tokio::time::sleep(Duration::from_millis(*delay)).await;
        let mut doc = synced_doc(&[10_000, 14_000, 18_000]);
        doc.source = "lrclib".into();
        doc.track_title = track.title.clone();
        doc.artist = track.artist.clone();
        Ok(Some(ProviderHit { document: doc, exact: true, ..Default::default() }))
    }
}

struct Empty;
#[async_trait]
impl LyricsProvider for Empty {
    fn name(&self) -> &'static str {
        "netease"
    }
    async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        Ok(None)
    }
}

fn hub(delays_ms: Vec<(&'static str, u64)>) -> (PlaybackHub, Arc<FakeSource>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(ScriptedProvider { delays_ms }), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions::default()), fake, dir)
}

#[tokio::test(start_paused = true)]
async fn no_source_means_idle() {
    let (hub, _fake, _dir) = hub(vec![]);
    let state = hub.tick(0).await;
    assert_eq!(state.lyrics.status, LyricsStatus::Idle);
    assert!(state.now_playing.is_none());
    assert_eq!(state.active_line, None);
}

#[tokio::test(start_paused = true)]
async fn track_change_sets_loading_then_found() {
    let (hub, fake, _dir) = hub(vec![("the cure", 200)]);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Loading);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let state = hub.tick(0).await;
    assert_eq!(state.lyrics.status, LyricsStatus::Found);
    assert_eq!(state.lyrics.origin, Some(ResolutionOrigin::Lrclib));
    assert_eq!(state.position_ms, Some(15_000));
    assert_eq!(state.active_line, Some(1));
}

#[tokio::test(start_paused = true)]
async fn unknown_track_ends_not_found() {
    let (hub, fake, _dir) = hub(vec![]);
    fake.set(Some(now_playing("zzqx linea sem letra", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let state = hub.tick(0).await;
    assert_eq!(state.lyrics.status, LyricsStatus::NotFound);
    assert!(state.lyrics.document.is_none());
}

/// A song of a card that names no artist: the player says who sings it once it is there. Until then nobody says that it
/// has no lyrics.
#[tokio::test(start_paused = true)]
async fn a_track_with_no_artist_yet_waits_for_it() {
    let (hub, fake, _dir) = hub(vec![("the cure", 200)]);
    let nameless = NowPlaying { source: "linea:youtube".into(), artist: String::new(), ..now_playing("the cure", 0, 0, true) };
    fake.set(Some(nameless.clone()));
    hub.tick(0).await;
    tokio::time::sleep(ARTIST_WAIT - Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Loading);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Found);
    // One that never says it has none.
    fake.set(Some(nameless.clone()));
    hub.tick(0).await;
    tokio::time::sleep(ARTIST_WAIT + Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::NotFound);
    // Any other player says the artist with the title, or never: a radio, a film.
    fake.set(Some(NowPlaying { source: "another".into(), title: "a film".into(), ..nameless }));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::NotFound);
}

#[tokio::test(start_paused = true)]
async fn stale_resolution_is_dropped_after_track_change() {
    let (hub, fake, _dir) = hub(vec![("slow song", 1_000), ("fast song", 10)]);
    fake.set(Some(now_playing("slow song", 0, 0, true)));
    hub.tick(0).await;
    fake.set(Some(now_playing("fast song", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(2_000)).await;
    let state = hub.tick(0).await;
    let doc = state.lyrics.document.expect("fast song resolved");
    assert_eq!(doc.track_title, "fast song");
    assert_eq!(state.now_playing.unwrap().title, "fast song");
}

#[test]
fn app_state_serializes_in_camel_case() {
    let state = AppState { now_playing: None, position_ms: Some(1), volume: None, lyrics: LyricsState::idle(), active_line: Some(0), artwork: ArtworkState::idle(), player: None, browser: None };
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(wire["positionMs"], 1);
    assert_eq!(wire["activeLine"], 0);
    assert_eq!(wire["lyrics"]["status"], "idle");
    assert!(wire["lyrics"]["sync"].is_null(), "no sync session");
    assert_eq!(wire["artwork"]["status"], "idle");
}

/// LRCLIB that fails (network) for its first `failures` calls on `title`, then finds the lyrics.
/// Other titles are a clean miss. `calls` counts every call, whatever the title.
struct FlakyProvider {
    title: &'static str,
    failures: usize,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

#[async_trait]
impl LyricsProvider for FlakyProvider {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if track.title != self.title {
            return Ok(None);
        }
        if call < self.failures {
            return Err(ProviderError::Http("connection refused".into()));
        }
        let mut doc = synced_doc(&[10_000, 14_000, 18_000]);
        doc.source = "lrclib".into();
        doc.track_title = track.title.clone();
        doc.artist = track.artist.clone();
        Ok(Some(ProviderHit { document: doc, exact: true, ..Default::default() }))
    }
}

fn flaky_hub(title: &'static str, failures: usize) -> (PlaybackHub, Arc<FakeSource>, Arc<std::sync::atomic::AtomicUsize>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let lrclib = FlakyProvider { title, failures, calls: calls.clone() };
    let resolver = Resolver::new(Arc::new(lrclib), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions::default()), fake, calls, dir)
}

#[tokio::test(start_paused = true)]
async fn provider_failure_retries_in_background_until_found() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", 2);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Retrying, "a network failure is not a miss");
    tokio::time::sleep(Duration::from_secs(10)).await;
    let state = hub.tick(0).await;
    assert_eq!(state.lyrics.status, LyricsStatus::Found);
    assert_eq!(state.active_line, Some(1));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn retry_lyrics_resolves_now_and_ends_the_loop() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", 1);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Retrying);
    // "Try again", before the loop's own retry (2 s): resolved now, through the loop's path.
    assert!(hub.retry_lyrics().await, "found by the button");
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
    // The loop wakes up, sees the lyrics found and ends: no second lookup, now or later.
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Found);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "the failure, then the button's lookup");
}

#[tokio::test(start_paused = true)]
async fn retry_lyrics_does_nothing_unless_retrying() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", 0);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Found);
    assert!(!hub.retry_lyrics().await);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "no lookup for lyrics already found");
}

#[tokio::test(start_paused = true)]
async fn a_failed_resolution_never_overwrites_found_lyrics() {
    let (hub, fake, _calls, _dir) = flaky_hub("the cure", 0);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let found = hub.tick(0).await.lyrics;
    assert_eq!(found.status, LyricsStatus::Found);
    // A late result (the loop's or the button's) of a lookup that failed and found nothing.
    let failed = crate::lyrics::Resolution { document: None, origin: ResolutionOrigin::NotFound, elapsed_ms: 0, provider_failed: true };
    assert!(!hub.apply_resolution(hub.epoch(), failed, None), "nothing to try again");
    assert_eq!(hub.state(0).lyrics, found, "the found lyrics stay as they were");
}

#[tokio::test(start_paused = true)]
async fn clean_miss_is_not_retried() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", 0);
    fake.set(Some(now_playing("zzqx linea sem letra", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::NotFound);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "one lookup, no retry");
}

#[tokio::test(start_paused = true)]
async fn retries_stop_when_the_track_changes() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", usize::MAX);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    fake.set(Some(now_playing("zzqx linea sem letra", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "one lookup per track, no retry for a track that is gone");
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::NotFound);
}

#[test]
fn retry_delay_backs_off_and_caps() {
    let secs: Vec<u64> = (0..7).map(|attempt| super::hub::retry_delay(attempt).as_secs()).collect();
    assert_eq!(secs, vec![2, 4, 8, 16, 30, 30, 30]);
}

#[tokio::test(start_paused = true)]
async fn retries_stop_when_the_hub_is_dropped() {
    let (hub, fake, calls, _dir) = flaky_hub("the cure", usize::MAX);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(hub);
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1, "nobody left to show the lyrics to");
}

/// NetEase over its budget: the resolution waits for it, whatever LRCLIB found.
struct NeverAnswers;
#[async_trait]
impl LyricsProvider for NeverAnswers {
    fn name(&self) -> &'static str {
        "netease"
    }
    async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn lyrics_are_foreseen_before_they_come_and_only_for_their_track() {
    let dir = tempfile::tempdir().unwrap();
    let lrclib = ScriptedProvider { delays_ms: vec![("the cure", 100)] };
    let resolver = Resolver::new(Arc::new(lrclib), Arc::new(NeverAnswers), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions::default());
    assert!(hub.tick(0).await.lyrics.foreseen(), "nothing playing has no lyrics to wait for");
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert!(!hub.tick(0).await.lyrics.foreseen());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let coming = hub.tick(0).await.lyrics;
    assert_eq!(coming.status, LyricsStatus::Loading);
    assert!(coming.foreseen(), "LRCLIB has them");
    fake.set(Some(now_playing("a song nobody wrote down", 0, 0, true)));
    let looking = hub.tick(0).await.lyrics;
    assert!(!looking.foreseen(), "the previous track's say nothing of this one");
    tokio::time::sleep(Duration::from_secs(3)).await;
    // The word comes with the state it is of: one read before the answer never says that it is known.
    assert!(!looking.foreseen());
    let none = hub.tick(0).await.lyrics;
    assert_ne!(none.status, LyricsStatus::Loading);
    assert!(none.foreseen(), "known not to come now");
}

/// A system source for the router tests: a fixed track, and the actions it received.
#[derive(Default)]
struct RecordingSource {
    track: std::sync::Mutex<Option<NowPlaying>>,
    acted: std::sync::Mutex<Vec<PlaybackAction>>,
    /// It has not read its players yet.
    silent: bool,
}

impl NowPlayingSource for RecordingSource {
    fn name(&self) -> &'static str {
        "system"
    }
    fn current(&self) -> Option<NowPlaying> {
        self.track.lock().unwrap().clone()
    }
    fn answered(&self) -> bool {
        !self.silent
    }
    fn act(&self, action: PlaybackAction, _now_ms: u64) -> bool {
        self.acted.lock().unwrap().push(action);
        self.track.lock().unwrap().is_some()
    }
}

fn system_playing(title: &str) -> Arc<RecordingSource> {
    let system = Arc::new(RecordingSource::default());
    let mut np = now_playing(title, 0, 0, true);
    np.source = "mpris:test".into();
    *system.track.lock().unwrap() = Some(np);
    system
}

#[test]
fn router_prefers_the_fake_while_it_has_a_track() {
    let fake = Arc::new(FakeSource::default());
    let system = system_playing("drivers license");
    let router = SourceRouter::new(Some(fake.clone()), None, Some(system));
    assert_eq!(router.current().unwrap().title, "drivers license");
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert_eq!(router.current().unwrap().title, "the cure");
    fake.set(None);
    assert_eq!(router.current().unwrap().source, "mpris:test");
}

#[test]
fn the_volume_is_the_one_of_whoever_has_the_clock() {
    use crate::player::{Queue, YouTubePlayer};
    use Loudness::At;
    let fake = Arc::new(FakeSource::default());
    let item = serde_json::from_value(serde_json::json!({ "videoId": "a", "title": "A", "from": "innertube" })).unwrap();
    let queue = Queue { items: vec![item], current: Some(0), volume: 30, ..Queue::default() };
    let player = Arc::new(YouTubePlayer::new(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {})));
    let system = system_playing("drivers license");
    let router = SourceRouter::new(Some(fake.clone()), Some(player.clone()), Some(system.clone()));
    assert_eq!((router.volume(), router.set_volume(50)), (None, false), "the system's player takes none");
    player.show();
    *system.track.lock().unwrap() = None;
    assert_eq!((router.volume(), router.set_volume(50), player.volume()), (Some(At(30)), true, Some(At(50))));
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert_eq!((router.volume(), router.set_volume(80)), (None, false));
    fake.plays_at(FakeVolume::At(10));
    assert_eq!((router.ask_volume(), router.set_volume(80), router.volume(), player.volume()), (Some(10), true, Some(At(80)), Some(At(50))));
}

/// A player that has a volume, and plays only the first times it is looked at.
struct PlaysFor {
    track: NowPlaying,
    looks: std::sync::Mutex<u32>,
    volume: u8,
}

impl NowPlayingSource for PlaysFor {
    fn name(&self) -> &'static str {
        "plays for"
    }
    fn current(&self) -> Option<NowPlaying> {
        let mut left = self.looks.lock().unwrap();
        let playing = *left > 0;
        *left = left.saturating_sub(1);
        Some(NowPlaying { playing, ..self.track.clone() })
    }
    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        (self.current(), Some(Loudness::At(self.volume)))
    }
}

/// Linea's player pauses and the system's plays: between two questions, the clock is another's.
#[tokio::test]
async fn a_state_never_has_the_track_of_one_player_and_the_volume_of_another() {
    let plays_for = |title: &str, looks: u32, volume| Arc::new(PlaysFor { track: now_playing(title, 0, 0, true), looks: looks.into(), volume });
    let router = SourceRouter::new(None, Some(plays_for("the cure", 1, 30)), Some(plays_for("drivers license", 9, 80)));
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let hub = PlaybackHub::with_options(Arc::new(router), Arc::new(resolver), HubOptions::default());
    let said = |state: AppState| (state.now_playing.unwrap().title, state.volume);
    assert_eq!(said(hub.state(0)), ("the cure".to_string(), Some(Loudness::At(30))));
    assert_eq!(said(hub.state(0)), ("drivers license".to_string(), Some(Loudness::At(80))));
}

#[test]
fn a_volume_nobody_was_asked_about_is_known_only_once_the_person_uses_it() {
    let fake = Arc::new(FakeSource::default());
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    let router = SourceRouter::new(Some(fake.clone()), None, None);
    let unasked = |allows| fake.plays_at(FakeVolume::Unasked { at: 40, allows });
    unasked(true);
    assert_eq!((router.volume(), serde_json::json!(router.volume())), (Some(Loudness::Unasked), serde_json::json!("unasked")));
    assert_eq!((router.ask_volume(), router.volume(), serde_json::json!(router.volume())), (Some(40), Some(Loudness::At(40)), serde_json::json!(40)));
    assert_eq!((router.set_volume(70), router.volume()), (true, Some(Loudness::At(70))));
    // They said no: the player is one that takes none.
    unasked(false);
    assert_eq!((router.set_volume(70), router.volume()), (false, Some(Loudness::Unasked)), "a change is no question");
    assert_eq!((router.ask_volume(), router.volume(), router.set_volume(70)), (None, None, false));
}

#[test]
fn the_router_has_answered_once_the_system_did() {
    let fake = Arc::new(FakeSource::default());
    let silent = Arc::new(RecordingSource { silent: true, ..Default::default() });
    let router = SourceRouter::new(Some(fake.clone()), None, Some(silent));
    assert!(!router.answered(), "no track, but nobody asked the system yet");
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert!(router.answered(), "the fake owns the clock whatever the system says");
    assert!(SourceRouter::new(None, None, Some(Arc::new(RecordingSource::default()))).answered());
    assert!(SourceRouter::new(None, None, None).answered(), "no system source to wait for");
}

#[test]
fn router_acts_on_the_source_that_owns_the_clock() {
    let fake = Arc::new(FakeSource::default());
    let system = system_playing("drivers license");
    let router = SourceRouter::new(Some(fake.clone()), None, Some(system.clone()));
    assert!(router.act(PlaybackAction::Pause, 0));
    assert_eq!(*system.acted.lock().unwrap(), vec![PlaybackAction::Pause]);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert!(router.act(PlaybackAction::Pause, 0));
    assert!(!fake.current().unwrap().playing, "the fake owns the clock now");
    assert_eq!(system.acted.lock().unwrap().len(), 1, "the system player is left alone");
}

#[test]
fn pausing_the_system_player_asks_only_a_playing_one() {
    let system = system_playing("drivers license");
    let router = SourceRouter::new(None, None, Some(system.clone()));
    assert_eq!(router.pause_system(0), Some(true));
    assert_eq!(*system.acted.lock().unwrap(), vec![PlaybackAction::Pause]);

    // Paused already: nothing is asked.
    system.track.lock().unwrap().as_mut().unwrap().playing = false;
    assert_eq!(router.pause_system(0), None);
    assert_eq!(system.acted.lock().unwrap().len(), 1);

    // Nothing playing, or no system source at all.
    *system.track.lock().unwrap() = None;
    assert_eq!(router.pause_system(0), None);
    assert_eq!(SourceRouter::new(None, None, None).pause_system(0), None);
}

#[test]
fn pausing_the_system_player_leaves_the_fake_and_the_player_alone() {
    // The fake owns the clock: the system player is still the one paused, and the fake keeps playing.
    let fake = Arc::new(FakeSource::default());
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    let system = system_playing("drivers license");
    let router = SourceRouter::new(Some(fake.clone()), None, Some(system.clone()));
    assert_eq!(router.pause_system(0), Some(true));
    assert!(fake.current().unwrap().playing);
    assert_eq!(*system.acted.lock().unwrap(), vec![PlaybackAction::Pause]);
}

/// A player that refuses every action.
struct Refusing(NowPlaying);

impl NowPlayingSource for Refusing {
    fn name(&self) -> &'static str {
        "system"
    }
    fn current(&self) -> Option<NowPlaying> {
        Some(self.0.clone())
    }
}

#[test]
fn a_system_player_that_refuses_the_pause_is_reported() {
    let router = SourceRouter::new(None, None, Some(Arc::new(Refusing(now_playing("drivers license", 0, 0, true)))));
    assert_eq!(router.pause_system(0), Some(false));
}

#[test]
fn router_without_sources_is_empty() {
    let router = SourceRouter::new(None, None, None);
    assert!(router.current().is_none());
    assert!(!router.act(PlaybackAction::Play, 0));
}

#[test]
fn fake_source_cannot_skip() {
    let fake = FakeSource::default();
    fake.set(Some(now_playing("the cure", 60_000, 0, true)));
    assert!(!fake.act(PlaybackAction::Next, 1_000));
    assert!(!fake.act(PlaybackAction::Previous, 1_000));
    assert_eq!(fake.current().unwrap().position_now(1_000), 61_000, "the clock is untouched");
}

#[tokio::test(start_paused = true)]
async fn state_never_pairs_a_track_with_the_previous_lyrics() {
    let (hub, fake, _dir) = hub(vec![("the cure", 10), ("vampire", 10)]);
    fake.set(Some(now_playing("the cure", 15_000, 0, false)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Found);
    // The track changes between two ticks: until the next tick, the lyrics are not this track's.
    fake.set(Some(now_playing("vampire", 0, 0, false)));
    let state = hub.state(0);
    assert_eq!(state.now_playing.unwrap().title, "vampire");
    assert_eq!(state.lyrics.status, LyricsStatus::Loading);
    assert!(state.lyrics.document.is_none());
    assert_eq!(state.active_line, None);
    fake.set(None);
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Idle, "nothing playing: no lyrics");
}

/// Covers by title; fails (network) for its first `failures` calls.
struct FakeArtwork {
    failures: usize,
    calls: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl crate::artwork::ArtworkProvider for FakeArtwork {
    async fn cover(&self, title: &str, _artist: &str) -> Result<Option<String>, ProviderError> {
        let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if call < self.failures {
            return Err(ProviderError::Http("connection refused".into()));
        }
        Ok((title != "zzqx linea sem letra").then(|| format!("https://is1-ssl.mzstatic.com/{title}.jpg")))
    }
}

fn hub_with_art(failures: usize) -> (PlaybackHub, Arc<FakeSource>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(ScriptedProvider { delays_ms: vec![("the cure", 10), ("vampire", 10)] }), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let art = Arc::new(FakeArtwork { failures, calls: Default::default() });
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { artwork: Some(art), ..Default::default() }), fake, dir)
}

#[tokio::test(start_paused = true)]
async fn artwork_is_found_for_the_track() {
    let (hub, fake, _dir) = hub_with_art(0);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Loading);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let art = hub.tick(0).await.artwork;
    assert_eq!(art.status, ArtworkStatus::Found);
    assert_eq!(art.url.as_deref(), Some("https://is1-ssl.mzstatic.com/the cure.jpg"));
}

#[tokio::test(start_paused = true)]
async fn artwork_none_when_the_catalog_has_no_cover() {
    let (hub, fake, _dir) = hub_with_art(0);
    fake.set(Some(now_playing("zzqx linea sem letra", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let art = hub.tick(0).await.artwork;
    assert_eq!((art.status, art.url), (ArtworkStatus::None, None));
}

#[tokio::test(start_paused = true)]
async fn artwork_never_pairs_with_another_track() {
    let (hub, fake, _dir) = hub_with_art(0);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Found);
    fake.set(Some(now_playing("vampire", 0, 0, true)));
    let art = hub.state(0).artwork;
    assert_eq!((art.status, art.url), (ArtworkStatus::Loading, None), "not the previous track's cover");
}

#[tokio::test(start_paused = true)]
async fn artwork_failure_retries_until_found() {
    let (hub, fake, _dir) = hub_with_art(2);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::None, "shows the no-cover design while retrying");
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Found);
}

const SONG_PICTURE: &str = "https://yt3.googleusercontent.com/song=w544-h544-l90-rj";
const SONG_COVER: &str = "https://yt3.googleusercontent.com/song=w1200-h1200-l90-rj";
const VIDEO_PICTURE: &str = "https://i.ytimg.com/vi/video/hq720.jpg?sqp=x";

/// The hub of an app whose player's queue has the song `song`, the clip `clip` of that song, and the videos `video` and
/// `bare`, one with a picture.
fn hub_with_player(failures: usize) -> (PlaybackHub, Arc<FakeSource>, Arc<FakeArtwork>, tempfile::TempDir) {
    use crate::player::{ItemSource, Queue, QueueItem, YouTubePlayer};
    use crate::youtube::{Pair, ResultKind};
    let dir = tempfile::tempdir().unwrap();
    let item = |id: &str, picture: Option<&str>| QueueItem { video_id: id.into(), title: None, channel: None, duration_ms: None, thumbnail_url: picture.map(str::to_string), unplayable: None, from: ItemSource::Innertube, pair: None };
    let song = Pair { video_id: "its-song".into(), kind: ResultKind::Song, duration_ms: None, thumbnail_url: Some(SONG_PICTURE.into()), segments: vec![] };
    let clip = QueueItem { pair: Some(song), ..item("clip", Some(VIDEO_PICTURE)) };
    let items = vec![item("song", Some(SONG_PICTURE)), clip, item("video", Some(VIDEO_PICTURE)), item("bare", None)];
    let player = YouTubePlayer::new(Queue { items, ..Queue::default() }, Arc::new(|_| {}), Arc::new(|_: &Queue| {}));
    let resolver = Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let art = Arc::new(FakeArtwork { failures, calls: Default::default() });
    let options = HubOptions { artwork: Some(art.clone()), player: Some(Arc::new(player)), ..HubOptions::default() };
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), options), fake, art, dir)
}

fn from_player(id: &str, title: &str) -> Option<NowPlaying> {
    Some(NowPlaying { source: "linea:youtube".into(), video_id: Some(id.into()), ..now_playing(title, 0, 0, true) })
}

const NOT_IN_THE_CATALOG: &str = "zzqx linea sem letra";

#[tokio::test(start_paused = true)]
async fn a_song_of_lineas_player_and_its_clip_have_its_own_cover_at_once_and_the_catalog_is_not_asked() {
    let (hub, fake, art, _dir) = hub_with_player(0);
    let own = ArtworkState { status: ArtworkStatus::Found, url: Some(SONG_COVER.into()) };
    for id in ["song", "clip"] {
        fake.set(from_player(id, "the cure"));
        assert_eq!(hub.tick(0).await.artwork, own, "{id}");
        tokio::time::sleep(Duration::from_secs(10)).await;
        assert_eq!(hub.tick(0).await.artwork, own, "{id}");
    }
    assert_eq!(art.calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    // The same video in another player is that player's track.
    fake.set(Some(NowPlaying { source: "mediaremote:com.google.Chrome".into(), ..from_player("song", "vampire").unwrap() }));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.url.as_deref(), Some("https://is1-ssl.mzstatic.com/vampire.jpg"));
}

#[tokio::test(start_paused = true)]
async fn a_video_of_lineas_player_has_the_catalogs_cover_or_its_own_picture() {
    let (hub, fake, _art, _dir) = hub_with_player(0);
    for (id, title, cover) in [("video", "the cure", Some("https://is1-ssl.mzstatic.com/the cure.jpg")), ("video", NOT_IN_THE_CATALOG, Some(VIDEO_PICTURE)), ("bare", NOT_IN_THE_CATALOG, None)] {
        fake.set(from_player(id, title));
        assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Loading, "the catalog is asked first");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(hub.tick(0).await.artwork.url.as_deref(), cover, "{id} {title}");
    }
    // A lookup that failed says nothing of the catalog: it is tried again.
    let (hub, fake, _art, _dir) = hub_with_player(1);
    fake.set(from_player("video", NOT_IN_THE_CATALOG));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::None);
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(hub.tick(0).await.artwork.url.as_deref(), Some(VIDEO_PICTURE));
}

#[tokio::test(start_paused = true)]
async fn a_cover_goes_with_its_track_to_and_from_a_song_with_its_own() {
    let (hub, fake, _art, _dir) = hub_with_player(0);
    let url = |state: AppState| state.artwork.url;
    fake.set(from_player("video", "the cure"));
    hub.tick(0).await;
    // The song begins while the video's cover is on its way, which lands nowhere.
    fake.set(from_player("song", "vampire"));
    assert_eq!(url(hub.state(0)).as_deref(), Some(SONG_COVER), "before the tick too");
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(url(hub.tick(0).await).as_deref(), Some(SONG_COVER));
    fake.set(from_player("bare", NOT_IN_THE_CATALOG));
    assert_eq!(url(hub.state(0)), None);
    assert_eq!(url(hub.tick(0).await), None);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(url(hub.tick(0).await), None);
}

#[tokio::test(start_paused = true)]
async fn hub_without_artwork_provider_stays_idle() {
    let (hub, fake, _dir) = hub(vec![("the cure", 10)]);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Idle);
}

// --- audio sync ---

/// LRCLIB with the same lyrics for every title but "zzqx ...": lines at `times` (all without a
/// time when `synced` is false), with a calibration offset of +1 s, found after 10 ms.
struct LyricsAt {
    times: Vec<u64>,
    synced: bool,
}

#[async_trait]
impl LyricsProvider for LyricsAt {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        if track.title.starts_with("zzqx") {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        let mut doc = synced_doc(&self.times);
        if !self.synced {
            doc.synced = false;
            doc.lines.iter_mut().for_each(|line| line.timestamp_ms = None);
        }
        doc.calibration_offset_ms = 1_000;
        doc.source = "lrclib".into();
        doc.track_title = track.title.clone();
        doc.artist = track.artist.clone();
        Ok(Some(ProviderHit { document: doc, exact: true, ..Default::default() }))
    }
}

/// One session the fake provider started: what it was asked, and the sender the test plays it with.
#[derive(Clone)]
struct FakeSession {
    request: SyncRequestCore,
    playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    tx: tokio::sync::mpsc::Sender<SyncEvent>,
}

/// Records every session it starts and sends nothing itself.
#[derive(Default)]
struct FakeSync {
    sessions: std::sync::Mutex<Vec<FakeSession>>,
}

impl SyncProvider for FakeSync {
    fn start(&self, request: SyncRequestCore, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> tokio::sync::mpsc::Receiver<SyncEvent> {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        self.sessions.lock().unwrap().push(FakeSession { request, playhead, tx });
        rx
    }
}

impl FakeSync {
    fn sessions(&self) -> Vec<FakeSession> {
        self.sessions.lock().unwrap().clone()
    }

    /// The session `index` is over: nobody sends any more.
    fn end(&self, index: usize) {
        self.sessions.lock().unwrap()[index].tx = tokio::sync::mpsc::channel(1).0;
    }
}

fn sync_hub(times: &[u64], synced: bool) -> (PlaybackHub, Arc<FakeSource>, Arc<FakeSync>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let lrclib = LyricsAt { times: times.to_vec(), synced };
    let resolver = Resolver::new(Arc::new(lrclib), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let sync = Arc::new(FakeSync::default());
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { sync: Some(sync.clone()), ..Default::default() }), fake, sync, dir)
}

const LRC: [u64; 3] = [60_000, 66_000, 72_000];

/// Ticks until the lyrics are found; fails after 3 s (virtual).
async fn found(hub: &PlaybackHub) -> AppState {
    let wait = async {
        loop {
            let state = hub.tick(0).await;
            if state.lyrics.status == LyricsStatus::Found {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(3), wait).await.expect("lyrics found in under 3 s")
}

/// Sends `event` as the session would and lets the hub apply it.
async fn deliver(session: &FakeSession, event: SyncEvent) {
    session.tx.send(event).await.expect("the session is still followed");
    tokio::time::sleep(Duration::from_millis(10)).await;
}

fn times_of(doc: &LyricDocument) -> Vec<Option<u64>> {
    doc.lines.iter().map(|line| line.timestamp_ms).collect()
}

#[tokio::test(start_paused = true)]
async fn sync_starts_when_lyrics_are_found() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    let mut np = now_playing("the cure", 63_000, 0, false);
    np.source = "mediaremote:com.google.Chrome".into();
    fake.set(Some(np));
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Loading);
    assert!(sync.sessions().is_empty(), "no session before the lyrics are found");
    let state = found(&hub).await;
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    let request = &sessions[0].request;
    assert_eq!(request.source, "mediaremote:com.google.Chrome", "the source id, unchanged");
    assert_eq!((request.title.as_str(), request.artist.as_str(), request.duration_ms), ("the cure", "Olivia Rodrigo", 214_000));
    assert_eq!(request.video_id, None, "a source without an id");
    assert_eq!(request.lines, state.lyrics.document.unwrap().lines, "the found lyrics' lines");
    assert_eq!(state.lyrics.sync, None, "no status before the session sends one");
    hub.tick(0).await;
    assert_eq!(sync.sessions().len(), 1, "one session per track");
}

#[tokio::test(start_paused = true)]
async fn the_sync_request_carries_the_video_id() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    let mut np = now_playing("the cure", 63_000, 0, false);
    np.video_id = Some("OA2YUsJyQI0".into());
    fake.set(Some(np));
    found(&hub).await;
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].request.video_id.as_deref(), Some("OA2YUsJyQI0"), "the live track's id");
}

#[tokio::test(start_paused = true)]
async fn no_sync_without_lyrics() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("zzqx linea sem letra", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let state = hub.tick(0).await;
    assert_eq!(state.lyrics.status, LyricsStatus::NotFound);
    assert!(sync.sessions().is_empty());
    assert_eq!(state.lyrics.sync, None);
}

fn without_duration(title: &str) -> NowPlaying {
    let mut np = now_playing(title, 63_000, 0, false);
    np.duration_ms = None;
    np
}

#[tokio::test(start_paused = true)]
async fn the_duration_is_read_when_the_lyrics_land() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(without_duration("the cure")));
    hub.tick(0).await;
    // The player reports the duration after the title, before the lyrics land and with no tick between.
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].request.duration_ms, 214_000);
}

#[tokio::test(start_paused = true)]
async fn a_duration_that_arrives_after_the_lyrics_starts_the_session() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(without_duration("the cure")));
    let state = found(&hub).await;
    assert!(sync.sessions().is_empty(), "the equivalent upload needs the duration: the session waits");
    assert_eq!(state.lyrics.sync, None);
    hub.tick(0).await;
    assert!(sync.sessions().is_empty());
    let mut np = without_duration("the cure");
    np.duration_ms = Some(297_000);
    fake.set(Some(np));
    hub.tick(0).await;
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1, "started by the first tick that has the duration");
    assert_eq!((sessions[0].request.title.as_str(), sessions[0].request.duration_ms), ("the cure", 297_000));
    assert_eq!(sessions[0].request.lines, hub.state(0).lyrics.document.unwrap().lines);
    hub.tick(0).await;
    assert_eq!(sync.sessions().len(), 1, "one session per track");
    deliver(&sessions[0], SyncEvent::Status(SyncStatus::Transcribing)).await;
    assert_eq!(hub.state(0).lyrics.sync, Some(SyncStatus::Transcribing), "and followed");
}

/// The source never reports a duration: no session can start (no upload is the equivalent without
/// one), and after `DURATION_WAIT_MS` on the tick's clock the hub says the sync is unavailable, so
/// the lyrics say why they have no timing. A duration that comes after that still starts the session.
#[tokio::test(start_paused = true)]
async fn a_duration_that_never_arrives_makes_the_sync_unavailable() {
    use super::hub::DURATION_WAIT_MS;
    let (hub, fake, sync, _dir) = sync_hub(&LRC, false);
    fake.set(Some(without_duration("the cure")));
    // `found` ticks at 0: the tick that saw the lyrics land started the wait.
    found(&hub).await;
    assert_eq!(hub.tick(DURATION_WAIT_MS - 1).await.lyrics.sync, None, "still within the wait");
    let unavailable = Some(SyncStatus::Unavailable { reason: "no-duration".into() });
    assert_eq!(hub.tick(DURATION_WAIT_MS).await.lyrics.sync, unavailable);
    for at in 1..20 {
        assert_eq!(hub.tick(DURATION_WAIT_MS + at * 250).await.lyrics.sync, unavailable, "said once, and kept");
    }
    assert!(sync.sessions().is_empty());
    // The duration comes late: the session starts, and its statuses replace the hub's.
    let mut np = without_duration("the cure");
    np.duration_ms = Some(214_000);
    fake.set(Some(np));
    assert_eq!(hub.tick(DURATION_WAIT_MS + 6_000).await.lyrics.sync, None);
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    deliver(&sessions[0], SyncEvent::Status(SyncStatus::FindingAudio)).await;
    assert_eq!(hub.state(0).lyrics.sync, Some(SyncStatus::FindingAudio));
}

/// A duration that arrives within the wait starts the session and nothing says "no duration".
#[tokio::test(start_paused = true)]
async fn a_duration_within_the_wait_starts_the_session() {
    use super::hub::DURATION_WAIT_MS;
    let (hub, fake, sync, _dir) = sync_hub(&LRC, false);
    fake.set(Some(without_duration("the cure")));
    found(&hub).await;
    assert_eq!(hub.tick(1_000).await.lyrics.sync, None);
    let mut np = without_duration("the cure");
    np.duration_ms = Some(214_000);
    fake.set(Some(np));
    assert_eq!(hub.tick(DURATION_WAIT_MS - 1).await.lyrics.sync, None);
    assert_eq!(sync.sessions().len(), 1);
    assert_eq!(hub.tick(DURATION_WAIT_MS * 3).await.lyrics.sync, None, "a running session's status is its own");
}

#[tokio::test(start_paused = true)]
async fn a_pending_session_goes_with_its_track() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(without_duration("the cure")));
    found(&hub).await;
    fake.set(Some(without_duration("vampire")));
    found(&hub).await;
    let mut np = without_duration("vampire");
    np.duration_ms = Some(219_000);
    fake.set(Some(np));
    hub.tick(0).await;
    let titles: Vec<String> = sync.sessions().iter().map(|s| s.request.title.clone()).collect();
    assert_eq!(titles, vec!["vampire".to_string()], "never a session for the track that is gone");
}

#[tokio::test(start_paused = true)]
async fn a_pending_sync_never_starts_for_the_next_track() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(without_duration("the cure")));
    found(&hub).await;
    // The next track has a duration, and its lyrics are not found yet: the first track's pending
    // lines must not start a session for it.
    fake.set(Some(now_playing("vampire", 0, 0, false)));
    hub.tick(0).await;
    hub.tick(0).await;
    assert!(sync.sessions().is_empty(), "no session before this track's own lyrics");
    found(&hub).await;
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].request.title, "vampire");
}

#[tokio::test(start_paused = true)]
async fn times_rewrite_the_shown_lyrics() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    let before = found(&hub).await;
    assert_eq!(before.active_line, Some(0), "LRCLIB's timing: the 60 s line");
    // The audio says every line comes 3 s earlier than LRCLIB put it.
    let session = sync.sessions()[0].clone();
    deliver(&session, SyncEvent::Times(vec![Some(57_000), Some(63_000), Some(69_000)])).await;
    let state = hub.state(0);
    assert_eq!(state.active_line, Some(1), "at 63 s, the line LRCLIB put at 66 s");
    let doc = state.lyrics.document.unwrap();
    assert_eq!(times_of(&doc), vec![Some(57_000), Some(63_000), Some(69_000)]);
    assert_eq!(doc.calibration_offset_ms, 0, "the audio's times need no offset");
    assert_eq!(doc.timing_quality, crate::types::LyricTimingQuality::Calibrated);
    assert!(doc.synced);
    assert_eq!(state.lyrics.status, LyricsStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn every_times_is_applied_to_the_found_lyrics() {
    let (hub, fake, sync, _dir) = sync_hub(&[0, 0, 0, 0], false);
    fake.set(Some(now_playing("the cure", 1_500, 0, false)));
    assert!(!found(&hub).await.lyrics.document.unwrap().synced);
    let session = sync.sessions()[0].clone();
    // The session sends times for lyrics without timing only once they can be shown synced.
    deliver(&session, SyncEvent::Times(vec![Some(1_000), None, Some(3_000), None])).await;
    deliver(&session, SyncEvent::Status(SyncStatus::Corrected)).await;
    let state = hub.state(0);
    let doc = state.lyrics.document.unwrap();
    assert!(doc.synced, "corrected lyrics are shown synced");
    assert_eq!(doc.timing_quality, crate::types::LyricTimingQuality::Calibrated);
    assert_eq!(times_of(&doc), vec![Some(1_000), None, Some(3_000), None]);
    assert_eq!(state.active_line, Some(0), "at 1.5 s, the line heard at 1 s");
    // Each `Times` is the whole answer, applied to the found lyrics, not to the last rewrite.
    deliver(&session, SyncEvent::Times(vec![None, Some(2_000), Some(3_000), None])).await;
    let doc = hub.state(0).lyrics.document.unwrap();
    assert!(doc.synced);
    assert_eq!(times_of(&doc), vec![None, Some(2_000), Some(3_000), None]);
}

#[test]
fn the_core_applies_times_without_a_threshold_of_its_own() {
    // How many lines must have a time before lyrics without timing are corrected is the session's
    // rule (linea-sync): every `Times` it sends shows the lyrics synced.
    let mut unsynced = synced_doc(&[0, 0, 0, 0]);
    unsynced.synced = false;
    unsynced.lines.iter_mut().for_each(|line| line.timestamp_ms = None);
    let shown = super::sync::with_times(&unsynced, &[Some(1_000), None, None, None]).unwrap();
    assert!(shown.synced);
    assert_eq!(shown.timing_quality, crate::types::LyricTimingQuality::Calibrated);
}

#[tokio::test(start_paused = true)]
async fn a_zero_duration_is_no_duration() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    let mut np = without_duration("the cure");
    np.duration_ms = Some(0);
    fake.set(Some(np.clone()));
    found(&hub).await;
    hub.tick(0).await;
    assert!(sync.sessions().is_empty(), "a player that reports 0 has not read the duration yet");
    np.duration_ms = Some(297_000);
    fake.set(Some(np));
    hub.tick(0).await;
    let sessions = sync.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].request.duration_ms, 297_000);
}

#[tokio::test(start_paused = true)]
async fn sync_never_rewrites_another_tracks_lyrics() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    let first = sync.sessions()[0].clone();
    let gone = hub.recording();
    fake.set(Some(now_playing("vampire", 63_000, 0, false)));
    found(&hub).await;
    // Two layers keep a late answer of the first track's session out:
    // - its channel: the change already closed it, so a send there never arrives;
    let late = first.tx.send(SyncEvent::Times(vec![Some(1_000), Some(2_000), Some(3_000)])).await;
    assert!(late.is_err(), "the receiver went with the track");
    // - the epoch: an update already taken from the channel when the track changed lands with the
    //   old epoch, and is refused.
    assert!(!hub.deliver_sync(gone, SyncEvent::Status(SyncStatus::Corrected)));
    assert!(!hub.deliver_sync(gone, SyncEvent::Times(vec![Some(1_000), Some(2_000), Some(3_000)])));
    let state = hub.tick(0).await;
    let doc = state.lyrics.document.unwrap();
    assert_eq!(doc.track_title, "vampire");
    assert_eq!(times_of(&doc), LRC.map(Some).to_vec(), "the new track's lyrics are intact");
    assert_eq!(doc.calibration_offset_ms, 1_000);
    assert_eq!(state.lyrics.sync, None);
}

/// A song and its clip have one title and one artist, and each its own times.
#[tokio::test(start_paused = true)]
async fn the_correction_of_a_song_is_not_its_clips_nor_the_other_way_round() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    let recording = |id: &str| {
        let mut np = now_playing("the cure", 63_000, 0, false);
        np.video_id = Some(id.into());
        fake.set(Some(np));
    };
    let shown = |state: AppState| times_of(&state.lyrics.document.unwrap());
    let heard = |first: u64| vec![Some(first), Some(first + 6_000), Some(first + 12_000)];
    recording("gqfCRqKDXrA");
    found(&hub).await;
    let song = sync.sessions()[0].clone();
    deliver(&song, SyncEvent::Times(heard(57_000))).await;
    deliver(&song, SyncEvent::Status(SyncStatus::Corrected)).await;
    assert_eq!(shown(hub.state(0)), heard(57_000));

    recording("OA2YUsJyQI0");
    let state = found(&hub).await;
    assert_eq!((state.lyrics.sync.clone(), shown(state)), (None, LRC.map(Some).to_vec()), "the clip's lyrics as they were found");
    assert!(song.tx.send(SyncEvent::Times(heard(1_000))).await.is_err(), "the song's session went with it");
    let clip = sync.sessions()[1].clone();
    assert_eq!(clip.request.video_id.as_deref(), Some("OA2YUsJyQI0"));
    assert_eq!(times_of(&LyricDocument { lines: clip.request.lines.clone(), ..synced_doc(&LRC) }), LRC.map(Some).to_vec(), "timed from what was found");
    deliver(&clip, SyncEvent::Times(heard(69_000))).await;
    assert_eq!(shown(hub.state(0)), heard(69_000));

    recording("gqfCRqKDXrA");
    let state = found(&hub).await;
    assert_eq!((state.lyrics.sync.clone(), shown(state)), (None, LRC.map(Some).to_vec()));
    assert_eq!(sync.sessions()[2].request.video_id.as_deref(), Some("gqfCRqKDXrA"));
}

#[tokio::test(start_paused = true)]
async fn every_sync_update_needs_its_tracks_epoch() {
    let (hub, fake, _sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    let gone = hub.recording();
    fake.set(Some(now_playing("vampire", 63_000, 0, false)));
    found(&hub).await;
    assert!(!hub.deliver_sync(gone, SyncEvent::Times(vec![Some(1_000), Some(2_000), Some(3_000)])));
    assert!(!hub.deliver_sync(gone, SyncEvent::Status(SyncStatus::Corrected)));
    let state = hub.state(0);
    assert_eq!(times_of(&state.lyrics.document.unwrap()), LRC.map(Some).to_vec());
    assert_eq!(state.lyrics.sync, None);
    assert!(hub.deliver_sync(hub.recording(), SyncEvent::Status(SyncStatus::Transcribing)));
    assert_eq!(hub.state(0).lyrics.sync, Some(SyncStatus::Transcribing));
}

#[tokio::test(start_paused = true)]
async fn track_change_drops_the_sync_receiver() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    deliver(&sync.sessions()[0], SyncEvent::Status(SyncStatus::Transcribing)).await;
    let session = sync.sessions()[0].clone();
    fake.set(Some(now_playing("vampire", 0, 0, false)));
    assert_eq!(hub.tick(0).await.lyrics.sync, None, "the new track has no sync yet");
    // Nothing more is sent: the receiver goes with the track, not with the next update.
    tokio::time::timeout(Duration::from_secs(1), session.tx.closed()).await.expect("the old track's session was stopped");
}

#[tokio::test(start_paused = true)]
async fn dropping_the_hub_stops_the_session() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    let session = sync.sessions()[0].clone();
    drop(hub);
    tokio::time::timeout(Duration::from_secs(1), session.tx.closed()).await.expect("the session was stopped");
}

#[tokio::test(start_paused = true)]
async fn sync_status_is_in_the_state_json() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    let wire = || serde_json::to_value(hub.state(0)).unwrap()["lyrics"]["sync"].clone();
    assert_eq!(wire(), serde_json::Value::Null, "no status yet");
    let session = sync.sessions()[0].clone();
    let cases = [
        (SyncStatus::FindingAudio, serde_json::json!({"status": "finding-audio"})),
        (SyncStatus::DownloadingAudio, serde_json::json!({"status": "downloading-audio"})),
        (SyncStatus::Preparing { percent: 40 }, serde_json::json!({"status": "preparing", "percent": 40})),
        (SyncStatus::Transcribing, serde_json::json!({"status": "transcribing"})),
        (SyncStatus::Corrected, serde_json::json!({"status": "corrected"})),
        (SyncStatus::Unavailable { reason: "no-equivalent".into() }, serde_json::json!({"status": "unavailable", "reason": "no-equivalent"})),
    ];
    for (status, json) in cases {
        deliver(&session, SyncEvent::Status(status)).await;
        assert_eq!(wire(), json);
    }
}

#[tokio::test(start_paused = true)]
async fn lyrics_never_wait_for_sync() {
    // The provider never answers: the lyrics are found in under 3 s all the same.
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    let state = found(&hub).await;
    assert_eq!(state.active_line, Some(0));
    assert_eq!(sync.sessions().len(), 1, "the session was started, and is not awaited");
}

#[tokio::test(start_paused = true)]
async fn the_session_reads_the_position_of_the_playing_track() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    let playhead = sync.sessions()[0].playhead.clone();
    assert_eq!(playhead(), Some(63_000));
    fake.act(PlaybackAction::Seek(90_000), 0);
    assert_eq!(playhead(), Some(90_000));
    fake.set(None);
    assert_eq!(playhead(), None, "nothing plays");
    // A playing track moves with the wall clock the app ticks with (`now_ms`).
    fake.set(Some(now_playing("the cure", 63_000, now_ms(), true)));
    let read = playhead().expect("a track plays");
    assert!((63_000..63_000 + 2_000).contains(&read), "{read}");
    drop(hub);
    assert_eq!(playhead(), None, "the hub is gone: the session does not keep it alive");
}

#[test]
fn the_words_move_with_their_line() {
    let word = |text: &str, start_ms: u64| crate::types::WordTimestamp { text: text.into(), start_ms, end_ms: start_ms + 400 };
    // A karaoke LRC: the lines carry word times on LRCLIB's timeline.
    let mut original = synced_doc(&LRC);
    original.lines[0].words = vec![word("all", 60_000), word("the", 60_500)];
    original.lines[1].words = vec![word("my", 66_000)];
    original.lines[2].words = vec![word("head", 72_000)];
    let shown = super::sync::with_times(&original, &[Some(57_000), None, Some(72_000)]).unwrap();
    assert_eq!(shown.lines[0].words, vec![word("all", 57_000), word("the", 57_500)], "moved by the line's own change");
    assert!(shown.lines[1].words.is_empty(), "a line without a time has no word times");
    assert_eq!(shown.lines[2].words, original.lines[2].words, "a line that did not move keeps its words");
    // An unsynced line that gets a time has no word times to move.
    let mut unsynced = synced_doc(&[0]);
    unsynced.lines[0].timestamp_ms = None;
    unsynced.lines[0].words = vec![word("all", 0)];
    assert!(super::sync::with_times(&unsynced, &[Some(5_000)]).unwrap().lines[0].words.is_empty());
}

/// A source with a fixed track from `source`, playing or paused, recording what it was asked.
fn fixed(source: &str, playing: bool) -> Arc<RecordingSource> {
    let fixed = Arc::new(RecordingSource::default());
    let mut np = now_playing(source, 0, 0, playing);
    np.source = source.into();
    *fixed.track.lock().unwrap() = Some(np);
    fixed
}

fn owner(router: &SourceRouter) -> String {
    router.current().unwrap().source
}

#[test]
fn player_playing_owns_the_clock() {
    let player = fixed("linea:youtube", true);
    let spotify = fixed("mpris:spotify", true);
    let router = SourceRouter::new(None, Some(player.clone()), Some(spotify.clone()));
    assert_eq!(owner(&router), "linea:youtube");
    assert!(router.act(PlaybackAction::Pause, 0));
    assert_eq!(*player.acted.lock().unwrap(), vec![PlaybackAction::Pause]);
    assert!(spotify.acted.lock().unwrap().is_empty());
}

#[test]
fn another_player_playing_takes_over_a_paused_player() {
    let player = fixed("linea:youtube", false);
    let spotify = fixed("mpris:spotify", true);
    let router = SourceRouter::new(None, Some(player.clone()), Some(spotify.clone()));
    assert_eq!(owner(&router), "mpris:spotify");
    assert!(router.act(PlaybackAction::Pause, 0));
    assert_eq!(spotify.acted.lock().unwrap().len(), 1);
    assert!(player.acted.lock().unwrap().is_empty());
}

#[test]
fn paused_player_keeps_the_clock_over_a_paused_system() {
    let player = fixed("linea:youtube", false);
    let spotify = fixed("mpris:spotify", false);
    let router = SourceRouter::new(None, Some(player.clone()), Some(spotify.clone()));
    assert_eq!(owner(&router), "linea:youtube");
    *player.track.lock().unwrap() = None;
    assert_eq!(owner(&router), "mpris:spotify", "a player without a track is no candidate");
    *spotify.track.lock().unwrap() = None;
    assert!(router.current().is_none());
    assert!(!router.act(PlaybackAction::Play, 0), "nothing to play");
    assert!(player.acted.lock().unwrap().is_empty());
}

#[test]
fn fake_still_owns_the_clock() {
    let fake = Arc::new(FakeSource::default());
    let player = fixed("linea:youtube", true);
    let spotify = fixed("mpris:spotify", true);
    let router = SourceRouter::new(Some(fake.clone()), Some(player.clone()), Some(spotify));
    fake.set(Some(now_playing("the cure", 0, 0, false)));
    assert_eq!(owner(&router), "fake", "even paused, over a playing player");
    assert_eq!(router.name(), "fake");
    assert!(router.act(PlaybackAction::Play, 0));
    assert!(player.acted.lock().unwrap().is_empty());
    fake.set(None);
    assert_eq!(owner(&router), "linea:youtube");
}

#[test]
fn player_state_is_in_the_state_json() {
    use crate::player::{Queue, QueueItem, QueueOp, ItemSource, YouTubePlayer};
    let dir = tempfile::tempdir().unwrap();
    let resolver = Arc::new(Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf())));
    let item = QueueItem {
        video_id: "a".into(),
        title: Some("Shape of You".into()),
        channel: Some("Ed Sheeran".into()),
        duration_ms: Some(234_000),
        thumbnail_url: None,
        unplayable: None,
        pair: None,
        from: ItemSource::Innertube,
    };
    let queue = Queue { items: vec![item], current: Some(0), ..Queue::default() };
    let player = Arc::new(YouTubePlayer::new(queue, Arc::new(|_| {}), Arc::new(|_: &Queue| {})));
    let fake = Arc::new(FakeSource::default());
    let with_player = PlaybackHub::with_options(fake.clone(), resolver.clone(), HubOptions { player: Some(player.clone()), ..HubOptions::default() });
    let wire = serde_json::to_value(with_player.state(0)).unwrap();
    assert_eq!(wire["player"]["queue"][0]["videoId"], "a");
    assert_eq!(wire["player"]["current"], 0);
    assert_eq!(wire["player"]["status"]["status"], "idle");
    assert_eq!(wire["player"]["shown"], false);
    assert_eq!(wire["player"]["visible"], false);
    assert_eq!(wire["player"]["frameReady"], false);
    assert_eq!(wire["player"]["loadingPlays"], false);
    // A play waiting for the frame: the page reads it as `loadingPlays` (the transport shows ⏸).
    player.queue(QueueOp::Play { index: 0 });
    let wire = serde_json::to_value(with_player.state(0)).unwrap();
    assert_eq!(wire["player"]["status"]["status"], "loading");
    assert_eq!(wire["player"]["loadingPlays"], true);
    let without = PlaybackHub::with_options(fake, resolver, HubOptions::default());
    assert!(serde_json::to_value(without.state(0)).unwrap()["player"].is_null());
}

/// The source reading nothing is a change at once: a player briefly blank is the reader's to hold
/// (`linea-media`), never the hub's. The session stops; the track coming back is a new detection.
#[tokio::test(start_paused = true)]
async fn a_track_missing_from_the_source_is_gone_at_once() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    let np = now_playing("the cure", 63_000, 0, false);
    fake.set(Some(np.clone()));
    found(&hub).await;
    assert_eq!(sync.sessions().len(), 1);
    fake.set(None);
    let missing = hub.tick(1_000).await;
    assert_eq!((missing.now_playing, missing.lyrics.status), (None, LyricsStatus::Idle));
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(sync.sessions()[0].tx.is_closed(), "the session stopped with its track");
    fake.set(Some(np));
    assert_eq!(hub.tick(1_250).await.lyrics.status, LyricsStatus::Loading, "detected again");
    found(&hub).await;
    assert_eq!(sync.sessions().len(), 2);
}

/// Another track while the followed one is missing is a change at once.
#[tokio::test(start_paused = true)]
async fn another_track_while_one_is_missing_changes_at_once() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(now_playing("the cure", 63_000, 0, false)));
    found(&hub).await;
    fake.set(None);
    hub.tick(1_000).await;
    fake.set(Some(now_playing("vampire", 0, 0, false)));
    assert_eq!(hub.tick(1_250).await.lyrics.status, LyricsStatus::Loading);
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(sync.sessions()[0].tx.is_closed(), "the first track's session stopped");
    found(&hub).await;
    let titles: Vec<String> = sync.sessions().iter().map(|s| s.request.title.clone()).collect();
    assert_eq!(titles, ["the cure", "vampire"]);
}

// --- a song in its two recordings ---

/// Lyrics for any song, which take 10 ms, and what each was asked with; and the length of the recording their times are of.
#[derive(Default)]
struct Asked(std::sync::Mutex<Vec<LyricsTrackRequest>>, Option<u64>);

#[async_trait]
impl LyricsProvider for Asked {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        self.0.lock().unwrap().push(track.clone());
        let hit = LyricsAt { times: LRC.to_vec(), synced: true }.fetch(track).await?;
        Ok(hit.map(|hit| ProviderHit { document: LyricDocument { length_ms: self.1, ..hit.document }, ..hit }))
    }
}

/// Linea's player on the song `song` of 167 s, whose clip `clip` is of 185 s, at `LRC`'s 63 s: the hub's source too.
struct Duet {
    hub: PlaybackHub,
    player: Arc<crate::player::YouTubePlayer>,
    sync: Arc<FakeSync>,
    asked: Arc<Asked>,
    _dir: tempfile::TempDir,
}

/// LRC's times with their offset: when the lines are, as found.
const FOUND: [u64; 3] = [61_000, 67_000, 73_000];
/// The clip's own opening.
const OPENING: u64 = 18_000;

fn moved(times: [u64; 3], by: i64) -> Vec<Option<u64>> {
    times.map(|ms| Some(ms.saturating_add_signed(by))).to_vec()
}

impl Duet {
    fn new(title: &str, map: bool, clip_ms: u64) -> Self {
        Self::with_captions(title, map, clip_ms, None)
    }

    fn with_captions(title: &str, map: bool, clip_ms: u64, captions: Option<Arc<dyn CaptionTimes>>) -> Self {
        Self::with_times_of(title, map, clip_ms, captions, None, Some(167_000))
    }

    /// The times found are of a recording of `length_ms`, and the song is of `song_ms`.
    fn with_times_of(title: &str, map: bool, clip_ms: u64, captions: Option<Arc<dyn CaptionTimes>>, length_ms: Option<u64>, song_ms: Option<u64>) -> Self {
        use crate::player::{ItemSource, Queue, QueueItem, QueueOp, YouTubePlayer};
        use crate::youtube::{Pair, ResultKind, Segment};
        let segments = if map { vec![Segment { own_ms: 0, pair_ms: OPENING, length_ms: 167_000 }] } else { vec![] };
        let pair = Pair { video_id: "clip".into(), kind: ResultKind::Video, duration_ms: Some(clip_ms), thumbnail_url: Some(VIDEO_PICTURE.into()), segments };
        let song = QueueItem {
            video_id: "song".into(),
            title: Some(title.into()),
            channel: Some("Olivia Rodrigo".into()),
            duration_ms: song_ms,
            thumbnail_url: Some(SONG_PICTURE.into()),
            unplayable: None,
            from: ItemSource::Innertube,
            pair: Some(pair),
        };
        let player = Arc::new(YouTubePlayer::new(Queue { items: vec![song], ..Queue::default() }, Arc::new(|_| {}), Arc::new(|_: &Queue| {})));
        player.set_recording(ResultKind::Song);
        player.queue(QueueOp::Play { index: 0 });
        player.frame_ready(player.state().session);
        let dir = tempfile::tempdir().unwrap();
        let (sync, asked) = (Arc::new(FakeSync::default()), Arc::new(Asked(Default::default(), length_ms)));
        let resolver = Resolver::new(asked.clone(), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
        let options = HubOptions { sync: Some(sync.clone()), captions, player: Some(player.clone()), artwork: Some(Arc::new(FakeArtwork { failures: 0, calls: Default::default() })), ..HubOptions::default() };
        let duet = Self { hub: PlaybackHub::with_options(player.clone(), Arc::new(resolver), options), player, sync, asked, _dir: dir };
        duet.at(63_000);
        duet
    }

    /// Paused there, so that no clock moves it.
    fn at(&self, position_ms: u64) {
        self.player.act(PlaybackAction::Pause, 0);
        self.player.act(PlaybackAction::Seek(position_ms), 0);
    }

    fn turn(&self, to: crate::youtube::ResultKind) -> AppState {
        self.player.set_recording(to);
        self.hub.state(now_ms())
    }

    fn asked(&self) -> usize {
        self.asked.0.lock().unwrap().len()
    }

    /// The video of each session, and whether it is over.
    fn sessions(&self) -> Vec<(String, bool)> {
        self.sync.sessions().iter().map(|one| (one.request.video_id.clone().unwrap(), one.tx.is_closed())).collect()
    }

    /// What plays was heard whole, with its lines at `times`.
    async fn hears(&self, session: usize, times: Vec<Option<u64>>) {
        let one = self.sync.sessions()[session].clone();
        deliver(&one, SyncEvent::Times(times)).await;
        deliver(&one, SyncEvent::Status(SyncStatus::Corrected)).await;
        drop(one);
        self.sync.end(session);
        tokio::time::sleep(Duration::from_millis(10)).await;
        self.hub.tick(now_ms()).await;
    }
}

fn shown_times(state: &AppState) -> Vec<Option<u64>> {
    times_of(state.lyrics.document.as_ref().expect("the lyrics never go"))
}

#[tokio::test(start_paused = true)]
async fn a_song_and_its_clip_have_one_text_and_the_times_go_with_the_map() {
    use crate::youtube::ResultKind::{Song, Video};
    let duet = Duet::new("the cure", true, 185_000);
    let song = found(&duet.hub).await;
    assert_eq!((song.active_line, song.artwork.url.as_deref()), (Some(0), Some(SONG_COVER)));
    // Before anything is heard, the found times: the clip has them after its opening.
    let clip = duet.turn(Video);
    assert_eq!((clip.lyrics.status, shown_times(&clip), clip.active_line), (LyricsStatus::Found, moved(FOUND, 18_000), Some(0)));
    assert_eq!((clip.artwork, clip.now_playing.map(|np| np.title)), (song.artwork, Some("the cure".into())));
    let song = duet.turn(Song);
    assert_eq!((shown_times(&song), song.active_line), (LRC.map(Some).to_vec(), Some(0)), "as found, offset and all");
    // Heard in the song, 1 s before what was found: the clip has that too.
    duet.hub.tick(now_ms()).await;
    let last = duet.sync.sessions().len() - 1;
    duet.hears(last, moved(FOUND, -1_000)).await;
    let clip = duet.turn(Video);
    assert_eq!((shown_times(&clip), clip.lyrics.sync), (moved(FOUND, 17_000), None));
    // The clip's own session puts it right, and each keeps what was heard in it.
    duet.hub.tick(now_ms()).await;
    let last = duet.sync.sessions().len() - 1;
    assert_eq!(times_of(&LyricDocument { lines: duet.sync.sessions()[last].request.lines.clone(), ..Default::default() }), moved(FOUND, 18_000), "timed from the clip's");
    duet.hears(last, moved(FOUND, 17_300)).await;
    let song = duet.turn(Song);
    assert_eq!((shown_times(&song), song.lyrics.sync), (moved(FOUND, -1_000), Some(SyncStatus::Corrected)));
    let clip = duet.turn(Video);
    assert_eq!((shown_times(&clip), clip.lyrics.sync), (moved(FOUND, 17_300), Some(SyncStatus::Corrected)));
    let sessions = duet.sessions();
    duet.hub.tick(now_ms()).await;
    assert_eq!(duet.sessions(), sessions, "both were heard whole: nothing more to hear, and no session of the other for a pair with a map");
    assert_eq!(duet.asked(), 1, "and the lyrics were looked for once");
}

#[tokio::test(start_paused = true)]
async fn a_turn_stops_the_session_and_going_back_goes_on_with_what_it_heard() {
    use crate::youtube::ResultKind::{Song, Video};
    let duet = Duet::new("the cure", true, 185_000);
    found(&duet.hub).await;
    let first = duet.sync.sessions()[0].clone();
    deliver(&first, SyncEvent::Times(moved(FOUND, -1_000))).await;
    deliver(&first, SyncEvent::Status(SyncStatus::Corrected)).await;
    let gone = duet.hub.recording();
    duet.turn(Video);
    duet.hub.tick(now_ms()).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(duet.sessions(), [("song".to_string(), true), ("clip".to_string(), false)]);
    assert!(!duet.hub.deliver_sync(gone, SyncEvent::Times(moved(FOUND, 0))), "a late word of the song's is not the clip's");
    duet.turn(Song);
    duet.hub.tick(now_ms()).await;
    let again = duet.sync.sessions()[2].clone();
    deliver(&again, SyncEvent::Status(SyncStatus::FindingAudio)).await;
    let state = duet.hub.state(now_ms());
    assert_eq!((shown_times(&state), state.lyrics.sync), (moved(FOUND, -1_000), Some(SyncStatus::Corrected)), "corrected lyrics stay so");
}

#[tokio::test(start_paused = true)]
async fn a_turn_while_the_lyrics_are_on_their_way_loses_nothing() {
    use crate::youtube::ResultKind::Video;
    let duet = Duet::new("the cure", true, 185_000);
    assert_eq!(duet.hub.tick(now_ms()).await.lyrics.status, LyricsStatus::Loading);
    assert_eq!(duet.turn(Video).lyrics.status, LyricsStatus::Loading);
    let state = found(&duet.hub).await;
    assert_eq!((shown_times(&state), duet.asked()), (moved(FOUND, 18_000), 1));
    assert_eq!(duet.sessions(), [("clip".to_string(), false)]);
}

#[tokio::test(start_paused = true)]
async fn a_clip_that_plays_first_has_its_songs_lyrics() {
    use crate::youtube::ResultKind::{Song, Video};
    let duet = Duet::new("the cure", true, 185_000);
    duet.player.set_recording(Video);
    let clip = found(&duet.hub).await;
    assert_eq!(shown_times(&clip), moved(FOUND, 18_000));
    let asked = duet.asked.0.lock().unwrap()[0].clone();
    assert_eq!((asked.video_id.as_deref(), asked.duration_ms), (Some("song"), Some(167_000)));
    assert_eq!((shown_times(&duet.turn(Song)), duet.asked()), (LRC.map(Some).to_vec(), 1));
}

#[tokio::test(start_paused = true)]
async fn a_song_with_no_lyrics_has_none_in_its_clip_either_and_nobody_is_asked_again() {
    use crate::youtube::ResultKind::Video;
    let duet = Duet::new(NOT_IN_THE_CATALOG, true, 185_000);
    duet.hub.tick(now_ms()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(duet.hub.tick(now_ms()).await.lyrics.status, LyricsStatus::NotFound);
    duet.turn(Video);
    assert_eq!(duet.hub.tick(now_ms()).await.lyrics.status, LyricsStatus::NotFound);
    assert_eq!(duet.asked(), 1);
}

/// "Anaheim Star" (the owner, 2026-12-24): 167 s and 185 s, and YouTube Music says nothing of how they go together.
#[tokio::test(start_paused = true)]
async fn with_no_map_the_first_turn_goes_by_the_lines_heard_in_both() {
    use crate::youtube::ResultKind::{Song, Video};
    let duet = Duet::new("the cure", false, 185_000);
    found(&duet.hub).await;
    duet.hub.tick(now_ms()).await;
    let first = duet.sync.sessions()[0].clone();
    deliver(&first, SyncEvent::Times(moved(FOUND, 0))).await;
    duet.hub.tick(now_ms()).await;
    assert_eq!(duet.sessions(), [("song".to_string(), false)], "not beside the one that plays");
    drop(first);
    duet.hears(0, moved(FOUND, 0)).await;
    assert_eq!(duet.sessions()[1..], [("clip".to_string(), false)]);
    let other = duet.sync.sessions()[1].clone();
    assert_eq!((other.request.duration_ms, (other.playhead)()), (185_000, None));
    drop(other);
    duet.hears(1, moved(FOUND, 12_000)).await;
    assert_eq!(shown_times(&duet.hub.state(now_ms())), moved(FOUND, 0), "nothing of it shows");
    let clip = duet.turn(Video);
    assert_eq!((clip.position_ms, shown_times(&clip), clip.active_line), (Some(75_000), moved(FOUND, 12_000), Some(0)));
    let song = duet.turn(Song);
    assert_eq!((song.position_ms, song.active_line), (Some(63_000), Some(0)));
    duet.hub.tick(now_ms()).await;
    assert_eq!(duet.sessions().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn with_no_map_a_turn_before_the_other_was_heard_is_at_the_same_time_and_stays_there() {
    use crate::youtube::ResultKind::Video;
    let duet = Duet::new("the cure", false, 185_000);
    found(&duet.hub).await;
    duet.hub.tick(now_ms()).await;
    duet.hears(0, moved(FOUND, 0)).await;
    let clip = duet.turn(Video);
    assert_eq!((clip.position_ms, shown_times(&clip)), (Some(63_000), LRC.map(Some).to_vec()), "and the times as found");
    duet.hub.tick(now_ms()).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(duet.sessions()[1..], [("clip".to_string(), true), ("clip".to_string(), false)], "what plays has its own session");
    duet.hears(2, moved(FOUND, 12_000)).await;
    assert_eq!(duet.hub.state(now_ms()).position_ms, Some(63_000), "no jump after");
}

#[tokio::test(start_paused = true)]
async fn two_recordings_as_long_need_nothing_heard_beforehand() {
    let duet = Duet::new("the cure", false, 167_400);
    found(&duet.hub).await;
    duet.hub.tick(now_ms()).await;
    duet.hears(0, moved(FOUND, 0)).await;
    assert_eq!(duet.sessions().len(), 1);
}

/// The other recording has another text (a live one, a remix): its session ends without times, as it does for any song.
#[tokio::test(start_paused = true)]
async fn a_clip_that_sings_something_else_keeps_the_songs_text_with_what_times_there_are() {
    use crate::youtube::ResultKind::Video;
    let duet = Duet::new("the cure", true, 185_000);
    found(&duet.hub).await;
    duet.turn(Video);
    duet.hub.tick(now_ms()).await;
    let session = duet.sync.sessions()[1].clone();
    let no_match = SyncStatus::Unavailable { reason: "no-match".into() };
    deliver(&session, SyncEvent::Status(no_match.clone())).await;
    let state = duet.hub.state(now_ms());
    assert_eq!((shown_times(&state), state.lyrics.sync), (moved(FOUND, 18_000), Some(no_match)));
}

// The browser's extension tells the video's id of a track that is already followed (`crate::browser`).

fn in_browser(id: Option<&str>) -> NowPlaying {
    NowPlaying { source: "mpris:chromium".into(), video_id: id.map(String::from), ..now_playing("the cure", 63_000, 0, false) }
}
const CLIP: &str = "OA2YUsJyQI0";
fn shown_id(state: &AppState) -> Option<&str> {
    state.now_playing.as_ref()?.video_id.as_deref()
}

#[tokio::test(start_paused = true)]
async fn enrichment_is_not_a_track_change() {
    let (hub, fake, _dir) = hub_with_art(0);
    fake.set(Some(in_browser(None)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = hub.tick(0).await;
    assert_ne!(before.artwork.status, ArtworkStatus::Loading);
    fake.set(Some(in_browser(Some(CLIP))));
    let after = hub.tick(0).await;
    assert_eq!(shown_id(&after), Some(CLIP));
    assert_eq!((after.lyrics, after.artwork), (before.lyrics, before.artwork));
}

#[tokio::test(start_paused = true)]
async fn state_never_flashes_loading_on_enrichment() {
    let (hub, fake, _sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    let lyrics = found(&hub).await.lyrics;
    // Read between two ticks, as the UI may.
    fake.set(Some(in_browser(Some(CLIP))));
    let state = hub.state(0);
    assert_eq!((shown_id(&state), &state.lyrics), (Some(CLIP), &lyrics));
    hub.tick(0).await;
    fake.set(Some(in_browser(None)));
    let state = hub.state(0);
    assert_eq!((shown_id(&state), state.lyrics.status), (Some(CLIP), LyricsStatus::Found), "the report grew old: the id stays");
}

#[tokio::test(start_paused = true)]
async fn the_same_video_under_another_title_is_the_same_track() {
    let (hub, fake, _sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(Some(CLIP))));
    let lyrics = found(&hub).await.lyrics;
    let renamed = |id| NowPlaying { title: "la cura".into(), ..in_browser(id) };
    for np in [renamed(Some(CLIP)), renamed(None)] {
        fake.set(Some(np));
        let state = hub.tick(0).await;
        assert_eq!((shown_id(&state), &state.lyrics), (Some(CLIP), &lyrics));
    }
}

#[tokio::test(start_paused = true)]
async fn losing_the_id_keeps_the_lyrics() {
    let (hub, fake, _sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(Some(CLIP))));
    let lyrics = found(&hub).await.lyrics;
    fake.set(Some(in_browser(None)));
    let state = hub.tick(0).await;
    assert_eq!((shown_id(&state), &state.lyrics), (Some(CLIP), &lyrics));
}

#[tokio::test(start_paused = true)]
async fn a_pending_sync_starts_after_the_id_arrives() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    hub.tick(0).await;
    // The id comes before the lyrics land, and no tick has seen it.
    fake.set(Some(in_browser(Some(CLIP))));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let asked: Vec<_> = sync.sessions().into_iter().map(|s| s.request.video_id).collect();
    assert_eq!(asked, [Some(CLIP.to_string())]);
    hub.tick(0).await;
    assert_eq!(sync.sessions().len(), 1, "the session has the id already");
}

#[tokio::test(start_paused = true)]
async fn the_same_song_in_another_player_is_another_track() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(NowPlaying { source: "linea:youtube".into(), ..in_browser(Some(CLIP)) }));
    found(&hub).await;
    fake.set(Some(NowPlaying { source: "mpris:spotify".into(), ..in_browser(None) }));
    let state = hub.tick(0).await;
    assert_eq!((shown_id(&state), state.lyrics.status), (None, LyricsStatus::Loading));
    found(&hub).await;
    assert_eq!(sync.sessions().last().unwrap().request.video_id, None);
}

#[tokio::test(start_paused = true)]
async fn the_id_restarts_a_sync_that_has_not_corrected() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    found(&hub).await;
    let first = sync.sessions().remove(0);
    deliver(&first, SyncEvent::Status(SyncStatus::Transcribing)).await;
    fake.set(Some(in_browser(Some(CLIP))));
    let state = hub.tick(0).await;
    assert_eq!((state.lyrics.status, state.lyrics.sync), (LyricsStatus::Found, None));
    let asked: Vec<_> = sync.sessions().into_iter().map(|s| s.request.video_id).collect();
    assert_eq!(asked, [None, Some(CLIP.to_string())]);
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(first.tx.is_closed(), "the session without the id is over");
}

#[tokio::test(start_paused = true)]
async fn the_id_leaves_a_corrected_sync_alone() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    found(&hub).await;
    let session = sync.sessions().remove(0);
    deliver(&session, SyncEvent::Times(vec![Some(61_000), Some(67_000), Some(73_000)])).await;
    deliver(&session, SyncEvent::Status(SyncStatus::Corrected)).await;
    let before = hub.state(0).lyrics;
    fake.set(Some(in_browser(Some(CLIP))));
    assert_eq!(hub.tick(0).await.lyrics, before);
    assert_eq!(sync.sessions().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_late_update_of_the_session_before_the_id_is_dropped() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    let shown = found(&hub).await.lyrics.document;
    let first = sync.sessions().remove(0);
    // Sent, and not applied yet, when the id comes.
    first.tx.send(SyncEvent::Times(vec![Some(1), Some(2), Some(3)])).await.unwrap();
    fake.set(Some(in_browser(Some(CLIP))));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(hub.state(0).lyrics.document, shown);
}

#[tokio::test(start_paused = true)]
async fn a_flapping_id_restarts_the_sync_at_most_once() {
    let (hub, fake, sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(None)));
    found(&hub).await;
    for id in [Some(CLIP), None, Some(CLIP), None, Some(CLIP)] {
        fake.set(Some(in_browser(id)));
        assert_eq!(shown_id(&hub.tick(0).await), Some(CLIP));
    }
    assert_eq!(sync.sessions().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn two_ids_are_two_tracks() {
    let (hub, fake, _sync, _dir) = sync_hub(&LRC, true);
    fake.set(Some(in_browser(Some(CLIP))));
    found(&hub).await;
    fake.set(Some(in_browser(Some("gqfCRqKDXrA"))));
    let state = hub.tick(0).await;
    assert_eq!((shown_id(&state), state.lyrics.status), (Some("gqfCRqKDXrA"), LyricsStatus::Loading));
}

/// Has the lyrics only for who asks with the video's id, at once; without it, a miss after `miss_ms`.
struct ByVideo {
    miss_ms: u64,
}

#[async_trait]
impl LyricsProvider for ByVideo {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        if track.video_id.is_none() {
            tokio::time::sleep(Duration::from_millis(self.miss_ms)).await;
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let document = LyricDocument { source: "lrclib".into(), track_title: track.title.clone(), artist: track.artist.clone(), ..synced_doc(&LRC) };
        Ok(Some(ProviderHit { document, exact: true, duration_ms: None, unanswered: false, instrumental: false, others: Vec::new() }))
    }
}

fn by_video(miss_ms: u64) -> (PlaybackHub, Arc<FakeSource>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(ByVideo { miss_ms }), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    (PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions::default()), fake, dir)
}

#[tokio::test(start_paused = true)]
async fn the_id_restarts_a_loading_resolution() {
    let (hub, fake, _dir) = by_video(1_000);
    fake.set(Some(in_browser(None)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    fake.set(Some(in_browser(Some(CLIP))));
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::Loading);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn a_miss_without_the_id_does_not_answer_for_the_one_with_it() {
    let (hub, fake, _dir) = by_video(50);
    fake.set(Some(in_browser(None)));
    hub.tick(0).await;
    fake.set(Some(in_browser(Some(CLIP))));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(70)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Loading);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn a_not_found_track_retries_with_the_id() {
    let (hub, fake, _dir) = by_video(10);
    fake.set(Some(in_browser(None)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::NotFound);
    fake.set(Some(in_browser(Some(CLIP))));
    assert_eq!(hub.tick(0).await.lyrics.status, LyricsStatus::NotFound, "nothing flashes while it is asked again");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(hub.state(0).lyrics.status, LyricsStatus::Found);
}

#[tokio::test(start_paused = true)]
async fn the_state_carries_the_browser_cell() {
    use crate::browser::{AttachBlocked, BridgeStatus, BrowserCell};
    let dir = tempfile::tempdir().unwrap();
    let resolver = || Arc::new(Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf())));
    let cell = BrowserCell::default();
    let options = HubOptions { browser: Some(cell.clone()), ..HubOptions::default() };
    let hub = PlaybackHub::with_options(Arc::new(FakeSource::default()), resolver(), options);
    cell.set_bridge(BridgeStatus::On);
    cell.set_attach(false, Some(AttachBlocked::Unfocused), true);
    assert_eq!(hub.tick(0).await.browser, Some(cell.state(0)));
    assert_eq!(cell.state(0).attach_blocked, Some(AttachBlocked::Unfocused));
    assert_eq!(PlaybackHub::with_options(Arc::new(FakeSource::default()), resolver(), HubOptions::default()).state(0).browser, None, "no extension in this app");
}

// YouTube Music's lyrics, which have no times, while LRCLIB fails: "it failed" is not "it has none".

#[derive(Clone, Copy, PartialEq)]
enum Says {
    Fails,
    None,
    Plain,
    Timed,
    /// With the times of a recording of this length.
    TimedOf(u64),
}

/// LRCLIB that says each of these in turn, and the last one from then on.
struct InTurn {
    says: Vec<Says>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

#[async_trait]
impl LyricsProvider for InTurn {
    fn name(&self) -> &'static str {
        "lrclib"
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let says = self.says[call.min(self.says.len() - 1)];
        let mut document = LyricDocument { source: "lrclib".into(), track_title: track.title.clone(), artist: track.artist.clone(), ..synced_doc(&LRC) };
        match says {
            Says::Fails => return Err(ProviderError::Http("connection refused".into())),
            Says::None => return Ok(None),
            Says::Plain => untimed(&mut document),
            Says::Timed => {}
            Says::TimedOf(length_ms) => document.length_ms = Some(length_ms),
        }
        Ok(Some(ProviderHit { document, exact: true, duration_ms: None, unanswered: false, instrumental: false, others: Vec::new() }))
    }
}

fn untimed(document: &mut LyricDocument) {
    document.synced = false;
    document.lines.iter_mut().for_each(|line| line.timestamp_ms = None);
}

/// YouTube Music's: two lines, with no times.
struct Ytm;

#[async_trait]
impl LyricsProvider for Ytm {
    fn name(&self) -> &'static str {
        "ytm"
    }
    async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        let mut document = LyricDocument { source: "ytm".into(), ..synced_doc(&LRC[..2]) };
        untimed(&mut document);
        Ok(Some(ProviderHit { document, exact: true, duration_ms: None, unanswered: false, instrumental: false, others: Vec::new() }))
    }
}

/// The video plays, and LRCLIB `says` these: the state once lyrics are shown.
async fn standing_in(says: &[Says]) -> (PlaybackHub, AppState, Arc<FakeSync>, impl Fn() -> usize, tempfile::TempDir) {
    captioned(says, None).await
}

async fn captioned(says: &[Says], captions: Option<Arc<Written>>) -> (PlaybackHub, AppState, Arc<FakeSync>, impl Fn() -> usize, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let lrclib = InTurn { says: says.to_vec(), calls: calls.clone() };
    let resolver = Resolver::with_ytm(Arc::new(lrclib), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()), Some(Arc::new(Ytm)));
    let fake = Arc::new(FakeSource::default());
    let sync = Arc::new(FakeSync::default());
    let options = HubOptions { sync: Some(sync.clone()), captions: captions.map(|captions| captions as _), ..HubOptions::default() };
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), options);
    fake.set(Some(in_browser(Some(CLIP))));
    let state = found(&hub).await;
    (hub, state, sync, move || calls.load(std::sync::atomic::Ordering::SeqCst), dir)
}

fn origin(state: &AppState) -> (LyricsStatus, Option<ResolutionOrigin>, bool) {
    (state.lyrics.status, state.lyrics.origin, state.lyrics.document.as_ref().is_some_and(|document| document.synced))
}
const FROM_YTM: (LyricsStatus, Option<ResolutionOrigin>, bool) = (LyricsStatus::Found, Some(ResolutionOrigin::Ytm), false);

#[tokio::test(start_paused = true)]
async fn youtube_musics_lyrics_give_way_to_timed_ones_once_lrclib_answers() {
    let (hub, state, sync, calls, _dir) = standing_in(&[Says::Fails, Says::Fails, Says::Timed]).await;
    assert_eq!((origin(&state), calls()), (FROM_YTM, 1), "shown at once");
    let mut seen = vec![];
    for _ in 0..200 {
        seen.push(origin(&hub.tick(0).await));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seen.dedup();
    assert_eq!(seen, [FROM_YTM, (LyricsStatus::Found, Some(ResolutionOrigin::Lrclib), true)], "and nothing in between");
    let sessions = sync.sessions();
    assert_eq!(sessions.iter().map(|s| s.request.lines.len()).collect::<Vec<_>>(), [2, 3], "each text is synced as it is");
    assert!(sessions[0].tx.is_closed(), "the first text's session is over");
    deliver(&sessions[1], SyncEvent::Times(vec![Some(1_000), Some(2_000), Some(3_000)])).await;
    assert_eq!(shown_times(&hub.state(0)), [Some(1_000), Some(2_000), Some(3_000)]);
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!(calls(), 3, "nothing better to ask for");
}

#[tokio::test(start_paused = true)]
async fn only_a_real_none_ends_the_retries_while_youtube_musics_stand_in() {
    let (hub, _, sync, calls, _dir) = standing_in(&[Says::Fails, Says::Fails, Says::Fails, Says::None, Says::Timed]).await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!((origin(&hub.tick(0).await), calls(), sync.sessions().len()), (FROM_YTM, 4, 1));
    let (hub, _, _sync, calls, _dir) = standing_in(&[Says::Fails]).await;
    tokio::time::sleep(Duration::from_secs(100)).await;
    assert_eq!((origin(&hub.tick(0).await), calls()), (FROM_YTM, 7), "2, 4, 8, 16, 30 and 30 s");
}

#[tokio::test(start_paused = true)]
async fn lyrics_with_no_times_either_never_replace_youtube_musics() {
    let (hub, _, sync, calls, _dir) = standing_in(&[Says::Fails, Says::Plain]).await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    assert_eq!((origin(&hub.tick(0).await), calls(), sync.sessions().len()), (FROM_YTM, 2, 1));
}

#[tokio::test(start_paused = true)]
async fn youtube_musics_lyrics_timed_by_the_audio_are_never_replaced() {
    let (hub, _, sync, calls, _dir) = standing_in(&[Says::Fails, Says::Fails, Says::Timed]).await;
    deliver(&sync.sessions()[0], SyncEvent::Times(vec![Some(1_000), Some(2_000)])).await;
    tokio::time::sleep(Duration::from_secs(120)).await;
    let state = hub.tick(0).await;
    assert_eq!(origin(&state), (LyricsStatus::Found, Some(ResolutionOrigin::Ytm), true));
    assert_eq!((shown_times(&state), calls(), sync.sessions().len()), (vec![Some(1_000), Some(2_000)], 1, 1));
}

// LRCLIB's lyrics with the times of another recording: the text is on the screen while NetEase is asked for its times.

/// One song's lyrics, as long as `.1`, after `.2` ms.
struct SongAfter(&'static str, u64, u64);

const SONG: [&str; 3] = ["walking down the long road at night with nobody near", "to hear me call your name again and again", "this is the cure for all that I was"];

#[async_trait]
impl LyricsProvider for SongAfter {
    fn name(&self) -> &'static str {
        self.0
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        tokio::time::sleep(Duration::from_millis(self.2)).await;
        let mut document = LyricDocument { source: self.0.into(), track_title: track.title.clone(), artist: track.artist.clone(), length_ms: Some(self.1), ..synced_doc(&LRC) };
        document.lines.iter_mut().zip(SONG).for_each(|(line, text)| line.text = if self.0 == "netease" { text.to_uppercase() } else { text.into() });
        Ok(Some(ProviderHit { document, exact: true, ..Default::default() }))
    }
}

#[tokio::test(start_paused = true)]
async fn the_text_is_shown_while_its_times_are_asked_for() {
    let playing_ms = now_playing("the cure", 0, 0, true).duration_ms.unwrap();
    let text = (LyricsStatus::Found, Some(ResolutionOrigin::Lrclib), false);
    for (netease_ms, expected) in [(playing_ms, vec![text, (LyricsStatus::Found, Some(ResolutionOrigin::NetEase), true)]), (playing_ms + 40_000, vec![text])] {
        let dir = tempfile::tempdir().unwrap();
        let (lrclib, netease) = (SongAfter("lrclib", playing_ms - 30_000, 300), SongAfter("netease", netease_ms, 2_000));
        let resolver = Resolver::new(Arc::new(lrclib), Arc::new(netease), LyricsCache::open(dir.path().to_path_buf()));
        let (fake, sync) = (Arc::new(FakeSource::default()), Arc::new(FakeSync::default()));
        let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { sync: Some(sync.clone()), ..HubOptions::default() });
        fake.set(Some(now_playing("the cure", 60_000, 0, false)));
        let seen = ticked(&hub, 4_000).await;
        assert_eq!(seen.iter().position(|state| state.lyrics.status == LyricsStatus::Found), Some(7), "after 300 ms, at the next tick");
        let mut shown: Vec<_> = seen.iter().map(origin).filter(|shown| shown.0 != LyricsStatus::Loading).collect();
        shown.dedup();
        assert_eq!(shown, expected, "and nothing in between");
        // One session for each text, and none again for the one that was there already.
        assert_eq!(sync.sessions().len(), expected.len());
        assert!(hub.may_look_ahead(), "nothing more is waited for");
    }
}

// The captions somebody wrote for the video: times for the found lyrics, until the audio's.

/// The captions of the video `id`, read in 500 ms: a line every 6 s from `from`. And what was asked: each video, with when
/// its lines were shown.
struct Written {
    id: &'static str,
    from: u64,
    asked: std::sync::Mutex<Vec<(String, Vec<Option<u64>>)>>,
}

impl Written {
    fn of(id: &'static str, from: u64) -> Arc<Self> {
        Arc::new(Self { id, from, asked: Default::default() })
    }

    fn asked(&self) -> Vec<(String, Vec<Option<u64>>)> {
        self.asked.lock().unwrap().clone()
    }
}

#[async_trait]
impl CaptionTimes for Written {
    async fn times(&self, video_id: &str, lines: Vec<LyricLine>) -> Option<Vec<Option<u64>>> {
        self.asked.lock().unwrap().push((video_id.into(), lines.iter().map(|line| line.timestamp_ms).collect()));
        tokio::time::sleep(Duration::from_millis(500)).await;
        (video_id == self.id).then(|| (0..lines.len() as u64).map(|i| Some(self.from + i * 6_000)).collect())
    }
}

/// Every state in the next `ms`, a tick each 50.
async fn ticked(hub: &PlaybackHub, ms: u64) -> Vec<AppState> {
    let mut seen = vec![];
    for _ in 0..ms / 50 {
        seen.push(hub.tick(0).await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seen
}

#[tokio::test(start_paused = true)]
async fn the_captions_time_the_lyrics_at_once_and_the_audio_has_the_last_word() {
    let captions = Written::of(CLIP, 60_000);
    let (hub, found, sync, _calls, _dir) = captioned(&[Says::None], Some(captions.clone())).await;
    let epoch = hub.epoch();
    assert_eq!(origin(&found), FROM_YTM);
    let seen = ticked(&hub, 1_000).await;
    assert!(seen.iter().all(|state| state.lyrics.status == LyricsStatus::Found && state.lyrics.sync.is_none()), "nothing says so");
    let timed = seen.last().unwrap();
    assert_eq!((shown_times(timed), timed.active_line, timed.lyrics.origin), (vec![Some(60_000), Some(66_000)], Some(0), Some(ResolutionOrigin::Ytm)));
    let texts = |state: &AppState| state.lyrics.document.as_ref().unwrap().lines.iter().map(|line| (line.id.clone(), line.text.clone())).collect::<Vec<_>>();
    assert_eq!(texts(timed), texts(&found), "the text is the lyrics' own");
    // The audio goes on by itself, with the lyrics as they were found, and rules line by line.
    let sessions = sync.sessions();
    assert_eq!((sessions.len(), sessions[0].request.lines[0].timestamp_ms, sessions[0].tx.is_closed()), (1, None, false));
    deliver(&sessions[0], SyncEvent::Times(vec![None, Some(65_600)])).await;
    assert_eq!(shown_times(&hub.state(0)), [Some(60_000), Some(65_600)], "a line nobody heard yet keeps the caption's");
    deliver(&sessions[0], SyncEvent::Times(vec![Some(60_300), Some(65_600)])).await;
    assert_eq!(shown_times(&hub.state(0)), [Some(60_300), Some(65_600)]);
    assert_eq!((hub.epoch(), captions.asked()), (epoch, vec![(CLIP.to_string(), vec![None, None])]), "asked once");
}

#[tokio::test(start_paused = true)]
async fn captions_that_come_after_the_audio_move_nothing() {
    let captions = Written::of(CLIP, 60_000);
    let (hub, _, sync, _calls, _dir) = captioned(&[Says::Timed], Some(captions.clone())).await;
    hub.tick(0).await;
    deliver(&sync.sessions()[0], SyncEvent::Times(vec![Some(50_000), Some(56_000), Some(62_000)])).await;
    ticked(&hub, 1_000).await;
    assert_eq!((shown_times(&hub.state(0)), captions.asked().len()), (vec![Some(50_000), Some(56_000), Some(62_000)], 1));
}

#[test]
fn a_line_nobody_heard_stays_between_the_ones_that_were() {
    use super::sync::filled;
    let written = [Some(1_000), Some(9_000), Some(3_000), None, Some(4_000)];
    assert_eq!(filled(vec![None, None, Some(2_500), None, None], &written), [Some(1_000), Some(2_500), Some(2_500), None, Some(4_000)]);
    assert_eq!(filled(vec![Some(5_000), None, Some(4_000), None, None], &written), [Some(5_000), Some(5_000), Some(4_000), None, Some(4_000)]);
}

#[tokio::test(start_paused = true)]
async fn captions_never_end_the_retries_and_are_read_again_for_the_lyrics_that_come() {
    let captions = Written::of(CLIP, 40_000);
    let (hub, _, sync, calls, _dir) = captioned(&[Says::Fails, Says::TimedOf(in_browser(None).duration_ms.unwrap())], Some(captions.clone())).await;
    let seen = ticked(&hub, 1_500).await;
    assert_eq!((origin(seen.last().unwrap()), calls()), ((LyricsStatus::Found, Some(ResolutionOrigin::Ytm), true), 1));
    let seen = ticked(&hub, 3_000).await;
    let last = seen.last().unwrap();
    assert_eq!((last.lyrics.origin, shown_times(last)), (Some(ResolutionOrigin::Lrclib), vec![Some(40_000), Some(46_000), Some(52_000)]));
    assert_eq!(captions.asked().into_iter().map(|(_, lines)| lines).collect::<Vec<_>>(), [vec![None, None], LRC.map(Some).to_vec()]);
    assert_eq!(sync.sessions().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn captions_of_the_lyrics_before_are_dropped() {
    // LRCLIB is back 2 s later, and these take longer to read.
    struct Slow;
    #[async_trait]
    impl CaptionTimes for Slow {
        async fn times(&self, _: &str, lines: Vec<LyricLine>) -> Option<Vec<Option<u64>>> {
            tokio::time::sleep(Duration::from_secs(if lines[0].timestamp_ms.is_none() { 3 } else { 60 })).await;
            Some(vec![Some(1); lines.len()])
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let lrclib = InTurn { says: vec![Says::Fails, Says::Timed], calls: Default::default() };
    let resolver = Resolver::with_ytm(Arc::new(lrclib), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()), Some(Arc::new(Ytm)));
    let fake = Arc::new(FakeSource::default());
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { captions: Some(Arc::new(Slow)), ..HubOptions::default() });
    fake.set(Some(in_browser(Some(CLIP))));
    let seen = ticked(&hub, 10_000).await;
    assert_eq!(shown_times(seen.last().unwrap()), LRC.map(Some));
}

#[tokio::test(start_paused = true)]
async fn an_id_that_comes_after_the_lyrics_still_asks_for_captions_and_once() {
    let dir = tempfile::tempdir().unwrap();
    let captions = Written::of(CLIP, 40_000);
    let resolver = Resolver::new(Arc::new(LyricsAt { times: LRC.to_vec(), synced: true }), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { captions: Some(captions.clone()), ..HubOptions::default() });
    fake.set(Some(in_browser(None)));
    ticked(&hub, 1_000).await;
    assert_eq!(captions.asked(), [], "nobody knows whose");
    for id in [Some(CLIP), None, Some(CLIP)] {
        fake.set(Some(in_browser(id)));
        ticked(&hub, 1_000).await;
    }
    assert_eq!(captions.asked(), [(CLIP.to_string(), moved(FOUND, 0))], "with the lines where they are shown");
    assert_eq!(shown_times(&hub.state(0)), [Some(40_000), Some(46_000), Some(52_000)]);
}

#[tokio::test(start_paused = true)]
async fn what_the_audio_said_before_the_id_came_stands() {
    let dir = tempfile::tempdir().unwrap();
    let captions = Written::of(CLIP, 40_000);
    let resolver = Resolver::new(Arc::new(LyricsAt { times: LRC.to_vec(), synced: true }), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let (fake, sync) = (Arc::new(FakeSource::default()), Arc::new(FakeSync::default()));
    let options = HubOptions { sync: Some(sync.clone()), captions: Some(captions.clone()), ..HubOptions::default() };
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), options);
    fake.set(Some(in_browser(None)));
    found(&hub).await;
    deliver(&sync.sessions()[0], SyncEvent::Times(moved(FOUND, 100))).await;
    fake.set(Some(in_browser(Some(CLIP))));
    ticked(&hub, 1_000).await;
    assert_eq!((shown_times(&hub.state(0)), captions.asked()), (moved(FOUND, 100), vec![]));
}

#[tokio::test(start_paused = true)]
async fn with_no_lyrics_nobody_asks_for_captions() {
    let dir = tempfile::tempdir().unwrap();
    let captions = Written::of(CLIP, 40_000);
    let resolver = Resolver::new(Arc::new(Empty), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { captions: Some(captions.clone()), ..HubOptions::default() });
    fake.set(Some(in_browser(Some(CLIP))));
    assert_eq!(ticked(&hub, 1_000).await.last().unwrap().lyrics.status, LyricsStatus::NotFound);
    assert_eq!(captions.asked(), []);
}

#[tokio::test(start_paused = true)]
async fn the_captions_of_a_clip_stay_with_it_and_a_song_has_none() {
    use crate::youtube::ResultKind::{Song, Video};
    let captions = Written::of("clip", 80_000);
    let duet = Duet::with_captions("the cure", false, 185_000, Some(captions.clone()));
    found(&duet.hub).await;
    ticked(&duet.hub, 1_000).await;
    assert_eq!(captions.asked(), [], "its picture is no video");
    duet.turn(Video);
    ticked(&duet.hub, 1_000).await;
    let written = vec![Some(80_000), Some(86_000), Some(92_000)];
    assert_eq!(shown_times(&duet.hub.state(now_ms())), written);
    assert_eq!(shown_times(&duet.turn(Song)), LRC.map(Some), "as found: nothing says how the two go together");
    assert_eq!(shown_times(&duet.turn(Video)), written);
    ticked(&duet.hub, 1_000).await;
    assert_eq!(captions.asked().len(), 1);
    // With a map, the song has them too.
    let duet = Duet::with_captions("the cure", true, 185_000, Some(captions));
    found(&duet.hub).await;
    duet.turn(Video);
    ticked(&duet.hub, 1_000).await;
    assert_eq!(shown_times(&duet.turn(Song)), [Some(62_000), Some(68_000), Some(74_000)]);
}

#[tokio::test(start_paused = true)]
async fn a_line_on_the_screen_is_not_put_out_to_be_lit_again_at_once() {
    // At 63 s, with the second line lit by the caption at 62.9 s.
    for (heard, lit) in [(62_000, 1), (63_900, 1), (64_500, 0)] {
        let (hub, _, sync, _calls, _dir) = captioned(&[Says::None], Some(Written::of(CLIP, 56_900))).await;
        assert_eq!(ticked(&hub, 1_000).await.last().unwrap().active_line, Some(1));
        deliver(&sync.sessions()[0], SyncEvent::Times(vec![Some(57_000), Some(heard)])).await;
        assert_eq!(hub.state(0).active_line, Some(lit), "sung at {heard}");
    }
}

#[test]
fn two_songs_with_the_same_recording_in_their_names_are_two_tracks() {
    for recording in ["Remastered 2011", "Live at the Hall", "Acoustic"] {
        let (one, other) = (now_playing(&format!("the cure - {recording}"), 0, 0, true), now_playing(&format!("vampire - {recording}"), 0, 0, true));
        assert_ne!(one.track_key(), other.track_key(), "{recording}");
    }
}

// Times of another recording: the lyrics are shown, and no line is lit until the video's own times are known.

/// `the cure`, in a browser, for `length_ms`; the lyrics found have the times of a recording of 198 s.
async fn of_198_s(length_ms: Option<u64>) -> (PlaybackHub, Arc<FakeSource>, AppState, Arc<FakeSync>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(Asked(Default::default(), Some(198_000))), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let (fake, sync) = (Arc::new(FakeSource::default()), Arc::new(FakeSync::default()));
    let hub = PlaybackHub::with_options(fake.clone(), Arc::new(resolver), HubOptions { sync: Some(sync.clone()), ..HubOptions::default() });
    fake.set(Some(NowPlaying { duration_ms: length_ms, ..now_playing("the cure", 63_000, 0, false) }));
    let state = found(&hub).await;
    (hub, fake, state, sync, dir)
}

/// Whether the lyrics are said to be synced, their times, and the line lit.
fn lit(state: &AppState) -> (bool, Vec<Option<u64>>, Option<usize>) {
    let document = state.lyrics.document.as_ref().expect("the lyrics never go");
    (document.synced, times_of(document), state.active_line)
}

fn unlit() -> (bool, Vec<Option<u64>>, Option<usize>) {
    (false, vec![None; 3], None)
}

#[tokio::test(start_paused = true)]
async fn no_line_is_lit_by_the_times_of_another_recording_until_the_audio_says_them() {
    let (hub, _fake, state, sync, _dir) = of_198_s(Some(217_000)).await;
    assert_eq!((state.lyrics.status, lit(&state)), (LyricsStatus::Found, unlit()), "there at once, to be read");
    let session = sync.sessions()[0].clone();
    assert_eq!(session.request.lines.iter().map(|line| line.timestamp_ms).collect::<Vec<_>>(), LRC.map(Some), "the audio starts from them");
    deliver(&session, SyncEvent::Times(vec![Some(62_000), Some(70_000), Some(80_000)])).await;
    assert_eq!(lit(&hub.state(0)), (true, vec![Some(62_000), Some(70_000), Some(80_000)], Some(0)));
}

#[tokio::test(start_paused = true)]
async fn no_line_is_lit_by_the_times_of_another_recording_when_the_audio_says_none() {
    let (hub, _fake, _, sync, _dir) = of_198_s(Some(217_000)).await;
    deliver(&sync.sessions()[0], SyncEvent::Status(SyncStatus::Unavailable { reason: "no-equivalent".into() })).await;
    assert_eq!(lit(&hub.tick(0).await), unlit());
}

#[tokio::test(start_paused = true)]
async fn the_length_that_comes_after_the_lyrics_says_whose_the_times_are() {
    let as_found = (true, LRC.map(Some).to_vec(), Some(0));
    let (hub, fake, state, _sync, _dir) = of_198_s(None).await;
    assert_eq!(lit(&state), as_found, "nothing says otherwise yet");
    let says = |length| NowPlaying { duration_ms: Some(length), ..now_playing("the cure", 63_000, 0, false) };
    for (length, shown) in [(217_000, unlit()), (0, unlit()), (199_000, as_found.clone()), (217_000, unlit())] {
        fake.set(Some(says(length)));
        assert_eq!(lit(&hub.tick(0).await), shown, "{length}");
    }
}

#[tokio::test(start_paused = true)]
async fn between_a_song_and_its_clip_the_length_says_whose_the_times_are() {
    use crate::youtube::ResultKind::{Song, Video};
    let as_found = LRC.map(Some).to_vec();
    // The song is of 167 s and the clip of 185 s. The times are the song's, the clip's, and of neither.
    for (length, map, song, clip) in [
        (167_000, true, Some(as_found.clone()), Some(moved(FOUND, 18_000))),
        (185_000, true, Some(moved(FOUND, -18_000)), Some(as_found.clone())),
        (240_000, true, None, None),
        (167_000, false, Some(as_found.clone()), None),
        (185_000, false, None, Some(as_found.clone())),
    ] {
        let duet = Duet::with_times_of("the cure", map, 185_000, None, Some(length), Some(167_000));
        let state = found(&duet.hub).await;
        for (state, times) in [(state, &song), (duet.turn(Video), &clip), (duet.turn(Song), &song)] {
            let (synced, shown, _) = lit(&state);
            assert_eq!((synced, &shown), (times.is_some(), times.as_ref().unwrap_or(&vec![None; 3])), "{length} {map}");
        }
    }
}

/// The captions lit YouTube Music's lyrics; LRCLIB is back, with the song as another recording sings it.
#[tokio::test(start_paused = true)]
async fn a_lit_line_is_not_put_out_by_the_times_of_another_recording() {
    let length_ms = in_browser(Some(CLIP)).duration_ms.unwrap();
    for (says, origin_then) in [(Says::TimedOf(length_ms + 40_000), ResolutionOrigin::Ytm), (Says::Timed, ResolutionOrigin::Ytm), (Says::TimedOf(length_ms), ResolutionOrigin::Lrclib)] {
        let (hub, _, _sync, calls, _dir) = captioned(&[Says::Fails, says], Some(Written::of(CLIP, 40_000))).await;
        for state in ticked(&hub, 120_000).await.iter().skip(20) {
            assert!(state.lyrics.document.as_ref().unwrap().synced, "never put out");
        }
        assert_eq!((hub.state(0).lyrics.origin, calls()), (Some(origin_then), 2), "and asked no more");
    }
}

#[test]
fn a_failure_that_passes_is_tried_again_a_few_times() {
    use super::sync::Tries;
    let waits = |reasons: &[&str]| {
        let mut tries = Tries::default();
        reasons.iter().map(|reason| tries.again(reason).map(|wait| wait.as_secs())).collect::<Vec<_>>()
    };
    for reason in ["search", "download", "model"] {
        assert_eq!(waits(&[reason; 5]), [Some(15), Some(60), Some(180), None, None], "{reason}");
    }
    assert_eq!(waits(&["robot"; 3]), [Some(1805), None, None], "after the pause of the downloads");
    for reason in ["language", "too-long", "no-equivalent", "no-match", "windows-runtime", "no-space", "install", "decode", "asr", "no-duration"] {
        assert_eq!(waits(&[reason; 2]), [None, None], "{reason}");
    }
    // Each has its own count, and one never gives the other more.
    assert_eq!(waits(&["download", "robot", "robot"]), [Some(15), Some(1805), None]);
    assert_eq!(waits(&["search", "robot", "download", "robot", "model", "robot", "search", "download"]), [Some(15), Some(1805), Some(60), None, Some(180), None, None, None]);
}

fn failed_by(reason: &str) -> SyncStatus {
    SyncStatus::Unavailable { reason: reason.into() }
}

/// The session `index` says it looks for the audio, and then why it has none.
async fn fails(hub: &PlaybackHub, sync: &FakeSync, index: usize, reason: &str) {
    let before = hub.state(0).lyrics.sync;
    deliver(&sync.sessions()[index], SyncEvent::Status(SyncStatus::FindingAudio)).await;
    let told = if index == 0 { Some(SyncStatus::FindingAudio) } else { before };
    assert_eq!(hub.state(0).lyrics.sync, told, "started again, it is not told step by step");
    deliver(&sync.sessions()[index], SyncEvent::Status(failed_by(reason))).await;
    sync.end(index);
}

fn cure(playing: bool) -> Option<NowPlaying> {
    Some(NowPlaying { duration_ms: Some(217_000), ..now_playing("the cure", 63_000, 0, playing) })
}

/// The network fails and comes back: the lyrics are synced by themselves, and nothing flickers meanwhile.
#[tokio::test(start_paused = true)]
async fn a_sync_that_failed_by_the_network_starts_again_by_itself() {
    let (hub, fake, _, sync, _dir) = of_198_s(Some(217_000)).await;
    fake.set(cure(true));
    fails(&hub, &sync, 0, "download").await;
    let says = |state: &AppState| state.lyrics.sync.clone();
    let unavailable = Some(failed_by("download"));
    let seen = ticked(&hub, 14_000).await;
    assert!(seen.iter().all(|state| says(state) == unavailable) && sync.sessions().len() == 1);
    ticked(&hub, 2_000).await;
    assert_eq!(sync.sessions().len(), 2);
    fails(&hub, &sync, 1, "download").await;
    ticked(&hub, 61_000).await;
    let again = sync.sessions()[2].clone();
    assert_eq!(says(&hub.state(0)), unavailable);
    deliver(&again, SyncEvent::Times(vec![Some(62_000), Some(70_000), Some(80_000)])).await;
    deliver(&again, SyncEvent::Status(SyncStatus::Corrected)).await;
    assert_eq!((lit(&hub.state(0)).0, says(&hub.state(0))), (true, Some(SyncStatus::Corrected)));
    drop(again);
    sync.end(2);
    seconds(&hub, 600).await;
    assert_eq!(sync.sessions().len(), 3);

    // Another track: what was to be tried again is not.
    let (hub, other, _, sync, _dir) = of_198_s(Some(217_000)).await;
    other.set(cure(true));
    fails(&hub, &sync, 0, "download").await;
    other.set(None);
    ticked(&hub, 60_000).await;
    assert_eq!(sync.sessions().len(), 1);
}

/// A long while, one tick a second.
async fn seconds(hub: &PlaybackHub, seconds: u64) {
    for _ in 0..seconds {
        hub.tick(0).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Nobody hears it: the audio is not looked for again until it plays.
#[tokio::test(start_paused = true)]
async fn a_paused_track_waits_to_play_for_its_sync_to_start_again() {
    let (hub, fake, _, sync, _dir) = of_198_s(Some(217_000)).await;
    fake.set(cure(true));
    fails(&hub, &sync, 0, "download").await;
    ticked(&hub, 5_000).await;
    fake.set(cure(false));
    seconds(&hub, 600).await;
    assert_eq!(sync.sessions().len(), 1, "paused");
    fake.set(cure(true));
    ticked(&hub, 100).await;
    assert_eq!(sync.sessions().len(), 2, "it plays again");
}

/// The network's failures do not take the robot's turn, and no order of the two goes on for ever.
#[tokio::test(start_paused = true)]
async fn the_robots_turn_is_its_own() {
    let (hub, fake, _, sync, _dir) = of_198_s(Some(217_000)).await;
    fake.set(cure(true));
    for (index, (reason, wait_s)) in [("download", 15), ("robot", 1_805), ("search", 60), ("model", 180)].into_iter().enumerate() {
        fails(&hub, &sync, index, reason).await;
        seconds(&hub, wait_s - 1).await;
        assert_eq!(sync.sessions().len(), index + 1, "{reason}: not yet");
        seconds(&hub, 3).await;
        assert_eq!(sync.sessions().len(), index + 2, "{reason}");
    }
    fails(&hub, &sync, 4, "robot").await;
    seconds(&hub, 4_000).await;
    assert_eq!(sync.sessions().len(), 5);
}

/// The song's own length is not known, and the times are of a recording that says its own.
#[tokio::test(start_paused = true)]
async fn times_of_a_known_length_are_not_the_songs_when_its_own_is_not_known() {
    use crate::youtube::ResultKind::Video;
    let duet = Duet::with_times_of("the cure", true, 185_000, None, Some(198_000), None);
    found(&duet.hub).await;
    assert_eq!(lit(&duet.turn(Video)), unlit(), "nobody says they are of the song");
    let duet = Duet::with_times_of("the cure", true, 185_000, None, Some(185_000), None);
    found(&duet.hub).await;
    assert_eq!(lit(&duet.turn(Video)).1, LRC.map(Some), "they are the clip's");
}
