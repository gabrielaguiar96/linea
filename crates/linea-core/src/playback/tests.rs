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
        Ok(Some(ProviderHit { document: doc, exact: true }))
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
    (PlaybackHub::new(fake.clone(), Arc::new(resolver)), fake, dir)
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
    let state = AppState { now_playing: None, position_ms: Some(1), lyrics: LyricsState::idle(), active_line: Some(0), artwork: ArtworkState::idle() };
    let wire = serde_json::to_value(&state).unwrap();
    assert_eq!(wire["positionMs"], 1);
    assert_eq!(wire["activeLine"], 0);
    assert_eq!(wire["lyrics"]["status"], "idle");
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
        Ok(Some(ProviderHit { document: doc, exact: true }))
    }
}

fn flaky_hub(title: &'static str, failures: usize) -> (PlaybackHub, Arc<FakeSource>, Arc<std::sync::atomic::AtomicUsize>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let lrclib = FlakyProvider { title, failures, calls: calls.clone() };
    let resolver = Resolver::new(Arc::new(lrclib), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let fake = Arc::new(FakeSource::default());
    (PlaybackHub::new(fake.clone(), Arc::new(resolver)), fake, calls, dir)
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

/// A system source for the router tests: a fixed track, and the actions it received.
#[derive(Default)]
struct RecordingSource {
    track: std::sync::Mutex<Option<NowPlaying>>,
    acted: std::sync::Mutex<Vec<PlaybackAction>>,
}

impl NowPlayingSource for RecordingSource {
    fn name(&self) -> &'static str {
        "system"
    }
    fn current(&self) -> Option<NowPlaying> {
        self.track.lock().unwrap().clone()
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
    let router = SourceRouter::new(Some(fake.clone()), Some(system));
    assert_eq!(router.current().unwrap().title, "drivers license");
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert_eq!(router.current().unwrap().title, "the cure");
    fake.set(None);
    assert_eq!(router.current().unwrap().source, "mpris:test");
}

#[test]
fn router_acts_on_the_source_that_owns_the_clock() {
    let fake = Arc::new(FakeSource::default());
    let system = system_playing("drivers license");
    let router = SourceRouter::new(Some(fake.clone()), Some(system.clone()));
    assert!(router.act(PlaybackAction::Pause, 0));
    assert_eq!(*system.acted.lock().unwrap(), vec![PlaybackAction::Pause]);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    assert!(router.act(PlaybackAction::Pause, 0));
    assert!(!fake.current().unwrap().playing, "the fake owns the clock now");
    assert_eq!(system.acted.lock().unwrap().len(), 1, "the system player is left alone");
}

#[test]
fn router_without_sources_is_empty() {
    let router = SourceRouter::new(None, None);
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
    (PlaybackHub::with_artwork(fake.clone(), Arc::new(resolver), art), fake, dir)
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

#[tokio::test(start_paused = true)]
async fn hub_without_artwork_provider_stays_idle() {
    let (hub, fake, _dir) = hub(vec![("the cure", 10)]);
    fake.set(Some(now_playing("the cure", 0, 0, true)));
    hub.tick(0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.tick(0).await.artwork.status, ArtworkStatus::Idle);
}
