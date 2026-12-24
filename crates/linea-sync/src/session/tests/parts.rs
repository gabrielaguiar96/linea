//! Sessions whose audio comes from the page that plays it and from the download, at once.

use std::sync::LazyLock;

use super::super::supply::{Download, Supply};
use super::super::track::{Times, Track};
use super::*;
use crate::audio::Placed;
use crate::fakes::fake_page::{part, FakePage, Step, Webm};
use crate::page::PagePart;

const SECOND: usize = SAMPLE_RATE as usize;

/// 200 s of notes, a quarter of a second each, that never come twice in the same order; silent from
/// 120 to 124 s.
static SOUND: LazyLock<Vec<f32>> = LazyLock::new(|| notes(7, 200));
static WEBM: LazyLock<Webm> = LazyLock::new(|| Webm::encode(&SOUND, 10_000));
/// The whole of it as the download's file has it.
static FILE: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    std::io::Write::write_all(&mut file, &WEBM.file()).unwrap();
    decode(file.path()).unwrap().0
});
/// Another song.
static OTHER: LazyLock<Webm> = LazyLock::new(|| Webm::encode(&notes(11, 60), 10_000));

fn notes(mut seed: u32, seconds: usize) -> Vec<f32> {
    let mut phase = 0f32;
    let mut hz = 0f32;
    (0..seconds * SECOND)
        .map(|n| {
            if n % (SECOND / 4) == 0 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                hz = 150.0 + (seed >> 16) as f32 % 1_500.0;
            }
            phase = (phase + hz / SECOND as f32).fract();
            if (120 * SECOND..124 * SECOND).contains(&n) { 0.0 } else { 0.2 * (phase * std::f32::consts::TAU).sin() }
        })
        .collect()
}

/// `vid-a`'s stream `stream`: its start, then its clusters of each `(after, from, to)`, in seconds.
fn stream(stream: u32, loads: &[(f64, u64, u64)]) -> Vec<Step> {
    let start = part("vid-a", stream, &WEBM.start, 0.0);
    start.into_iter().chain(loads.iter().flat_map(|&(after, from, to)| part("vid-a", stream, &WEBM.between(from * 1000, to * 1000), after))).collect()
}

fn page(steps: Vec<Step>, stays_open: bool) -> Arc<FakePage> {
    Arc::new(FakePage::new("vid-a", steps, stays_open))
}

/// A session of the video `vid-a`, which the page plays.
fn rig(fetcher: FakeFetcher, page: Option<Arc<FakePage>>) -> Rig {
    let mut rig = Rig::new(Arc::new(FakeFetcher { id: Some("vid-a".into()), no_search: true, ..fetcher }));
    rig.video_id = Some("vid-a".into());
    rig.sound = Some(&FILE);
    Arc::get_mut(&mut rig.asr).unwrap().song = Some(&FILE);
    rig.page = page.map(|page| page as Arc<dyn PageAudio>);
    rig
}

/// The first times, once `Corrected` was sent.
async fn correction(rx: &mut mpsc::Receiver<SyncUpdate>) -> Vec<Option<u64>> {
    let mut first = Vec::new();
    loop {
        match next(rx).await.expect("a correction") {
            SyncUpdate::Times(times) => first = times,
            SyncUpdate::Status(SyncStatus::Corrected) => return first,
            SyncUpdate::Status(_) => {}
        }
    }
}

/// `chunks` cover the song, and none is heard again but for the 2 s it shares with its neighbours.
fn assert_each_part_once(chunks: &[(u64, u64)]) {
    let mut heard = Coverage::default();
    for &(start, end) in chunks {
        let again = heard.spans().iter().map(|&(s, e)| end.min(e).saturating_sub(start.max(s))).max().unwrap_or(0);
        assert!(again <= 2_000, "({start}, {end}) heard again in {chunks:?}");
        heard.add(start, end);
    }
    assert!(heard.complete(199_993), "{chunks:?}");
}

/// The page's audio `ms` late.
fn late(ms: f64, mut steps: Vec<Step>) -> Vec<Step> {
    steps.iter_mut().for_each(|step| step.part.offset_ms = ms);
    steps
}

/// Where the words kept of `vid-a` would be on the disk.
fn on_disk(rig: &Rig) -> bool {
    cache::words_file(rig.cache.path(), "vid-a").unwrap().exists()
}

fn hanging() -> FakeFetcher {
    FakeFetcher { hang: Some(Hold::default()), ..Default::default() }
}

/// What today's session does with the whole file: its chunks, its last times and what it keeps.
async fn whole_file() -> (Vec<(u64, u64)>, Vec<Option<u64>>, cache::Heard) {
    let rig = rig(FakeFetcher::default(), None);
    let all = collect(rig.start(synced_lines())).await;
    (rig.chunks(), times(&all).pop().expect("times"), kept(rig.cache.path()))
}

/// Both start with the session: a page with pieces already waiting does not keep the download from its
/// turn, at the first step or at any other that takes a piece. Many times over, so that no luck passes it.
#[tokio::test]
async fn pieces_that_wait_do_not_hold_the_download() {
    for round in 0..50 {
        let (tx, parts) = mpsc::channel(crate::page::PARTS);
        for step in stream(1, &[(0.0, 0, 10), (0.0, 10, 20), (0.0, 20, 30)]) {
            tx.try_send(step.part).expect("room for a piece");
        }
        let turns = Arc::new(AtomicUsize::new(0));
        let given = turns.clone();
        let download = std::future::poll_fn(move |_| {
            given.fetch_add(1, Ordering::SeqCst);
            std::task::Poll::Pending
        });
        let mut supply = Supply::new("vid-a", 200_000, Some(parts), Some(Box::pin(download)));
        for piece in 1..=4 {
            supply.step().await;
            assert_eq!(turns.load(Ordering::SeqCst), piece, "round {round}");
            // The piece is decoded.
            supply.step().await;
        }
        assert!(!supply.behind(), "every piece was read");
    }
}

#[tokio::test(start_paused = true)]
async fn the_page_alone_gives_what_the_whole_file_gives_and_stops_the_download() {
    let page = page(stream(1, &[(0.0, 0, 200)]), true);
    let rig = rig(hanging(), Some(page.clone()));
    let stopped = rig.fetcher.hang.as_ref().unwrap().arm();
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(rig.fetcher.downloads(), 1, "both start");
    within(stopped).await.expect("the download is dropped once the page gave everything");
    within(page.left.notified()).await;
    assert_eq!(rig.tmp_entries(), 0);
    assert_eq!(*page.listened.lock().unwrap(), 1);
    let (chunks, last, heard) = whole_file().await;
    assert_eq!(rig.chunks(), chunks);
    assert_eq!(times(&all).pop(), Some(last));
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, SyncStatus::Transcribing, SyncStatus::Corrected]);
    assert_eq!(kept(rig.cache.path()), heard);
    assert!(heard.quiet.is_some() && heard.complete());
}

#[tokio::test(start_paused = true)]
async fn the_download_stops_the_page_and_no_part_is_heard_twice() {
    let gate = Arc::new(Notify::new());
    let page = page(stream(1, &[(0.0, 0, 90)]), true);
    let rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page.clone()));
    let mut rx = rig.start(synced_lines());
    // Corrected with the page's part of the audio, the download still on its way.
    let first = correction(&mut rx).await;
    assert_eq!(rig.chunks()[0], (58_000, 73_000));
    // All that the page's 90 s allow, and nothing more.
    while rig.chunks().len() < 7 {
        within(tokio::time::sleep(Duration::from_millis(10))).await;
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    let before = rig.chunks();
    assert!(before.iter().all(|&(_, end)| end <= 90_000), "{before:?}");
    gate.notify_one();
    let all = collect(rx).await;
    within(page.left.notified()).await;
    let chunks = rig.chunks();
    assert_eq!(chunks[..before.len()], before);
    assert_each_part_once(&chunks);
    assert!(statuses(&all).is_empty(), "{all:?}");
    let (_, last, whole) = whole_file().await;
    let own = kept(rig.cache.path());
    assert_eq!((&own.words, &own.quiet, own.complete()), (&whole.words, &whole.quiet, true));
    assert_shift(times(&all).last().unwrap_or(&first), 0..45, -3_000);
    assert_shift(&last, 0..45, -3_000);
}

/// At the pace measured on a page: a chunk is heard as soon as its 15 s are there, one at a time.
#[tokio::test(start_paused = true)]
async fn each_chunk_is_heard_as_soon_as_its_audio_is_there() {
    let page = Arc::new(FakePage::paced("vid-a", &WEBM, &[(0.7, 20.0), (5.2, 30.0), (9.3, 40.0), (15.2, 50.0)]));
    let rig = rig(FakeFetcher { robot: true, ..Default::default() }, Some(page));
    *rig.playhead.lock().unwrap() = Some(0);
    let began = tokio::time::Instant::now();
    let _rx = rig.start(synced_lines());
    for (at_ms, chunks) in [(600, 0), (1_000, 1), (5_100, 1), (5_500, 2), (15_100, 2), (15_500, 3), (60_000, 3)] {
        tokio::time::sleep_until(began + Duration::from_millis(at_ms)).await;
        assert_eq!(rig.chunks().len(), chunks, "at {at_ms} ms");
    }
    assert_eq!(rig.chunks(), [(0, 15_000), (13_000, 28_000), (26_000, 41_000)]);
}

/// The owner's rule: refused or paused, the session goes on with the page and shows no error.
#[tokio::test(start_paused = true)]
async fn without_the_download_the_page_goes_on_and_no_error_shows() {
    let (_, last, _) = whole_file().await;
    for (name, fetcher, downloads) in [
        ("refused", FakeFetcher { robot: true, ..Default::default() }, 1),
        ("paused", FakeFetcher { paused: true, ..Default::default() }, 0),
        ("failed", FakeFetcher { fail_download: true, ..Default::default() }, 1),
    ] {
        let rig = rig(fetcher, Some(page(stream(1, &[(0.0, 0, 80), (9.0, 80, 140), (9.0, 140, 200)]), true)));
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(rig.fetcher.downloads(), downloads, "{name}");
        assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, SyncStatus::Transcribing, SyncStatus::Corrected], "{name}");
        assert_eq!(times(&all).pop().as_ref(), Some(&last), "{name}");
        assert_each_part_once(&rig.chunks());
        assert!(kept(rig.cache.path()).complete(), "{name}");
        assert_eq!(rig.tmp_entries(), 0, "{name}");
    }
}

/// A video yt-dlp has nothing for (`known` says none) still plays in the page.
#[tokio::test(start_paused = true)]
async fn a_video_with_no_download_is_heard_from_the_page() {
    let mut rig = rig(FakeFetcher::default(), Some(page(stream(1, &[(0.0, 0, 200)]), true)));
    rig.fetcher = Arc::new(FakeFetcher { no_search: true, ..Default::default() });
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
    assert_eq!(rig.fetcher.downloads(), 0);
}

/// The page gives nothing that can be used: the session is the download's, as with no page.
#[tokio::test(start_paused = true)]
async fn a_page_that_gives_nothing_leaves_the_download_alone() {
    let (chunks, last, _) = whole_file().await;
    let mp4 = part("vid-a", 1, b"\0\0\0\x20ftypdash\0\0\0\0iso6mp41 and more", 0.0);
    let ad: Vec<Step> = ad(1, 60);
    let old = [stream(2, &[]), ad.clone()].concat();
    for (name, steps, stays_open) in [("closed", vec![], false), ("silent", vec![], true), ("mp4", mp4, true), ("ad", ad, true), ("old", old, true)] {
        let gate = Arc::new(Notify::new());
        let page = page(steps, stays_open);
        let rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page.clone()));
        let rx = rig.start(synced_lines());
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(rig.chunks(), [], "{name}");
        gate.notify_one();
        let all = collect(rx).await;
        assert_eq!((rig.chunks(), times(&all).pop()), (chunks.clone(), Some(last.clone())), "{name}");
        if stays_open {
            within(page.left.notified()).await;
        }
    }
    // Neither has audio: the download's reason, at the end and not before.
    for (fetcher, reason) in [(FakeFetcher { robot: true, ..Default::default() }, "robot"), (FakeFetcher { fail_download: true, ..Default::default() }, "download"), (FakeFetcher { paused: true, ..Default::default() }, "robot")] {
        let rig = rig(fetcher, Some(page(ad_then_nothing(), false)));
        let all = collect(rig.start(synced_lines())).await;
        assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, unavailable(reason)]);
        assert_eq!(rig.tmp_entries(), 0);
    }
}

/// `seconds` of an ad, in a stream of its own; the player already names the song.
fn ad(stream: u32, seconds: u64) -> Vec<Step> {
    let bytes = [OTHER.start.clone(), OTHER.between(0, seconds * 1000)].concat();
    part("vid-a", stream, &bytes, 0.0).into_iter().map(|s| Step { part: PagePart { ad: true, ..s.part }, ..s }).collect()
}

fn ad_then_nothing() -> Vec<Step> {
    ad(1, 30)
}

/// What a supply has once it wants nothing more.
async fn supplied(page: Option<Arc<FakePage>>, download: Option<Download>) -> Supply {
    let mut supply = Supply::new("vid-a", 200_000, page.and_then(|page| page.listen("vid-a")), download);
    while supply.alive() {
        within(supply.step()).await;
    }
    supply
}

/// `track` has nothing but `vid-a`'s own audio, where it belongs.
fn assert_own(track: &Track) {
    for &(start, end) in track.samples() {
        let (start, end) = (start as usize, (end as usize).min(SOUND.len()));
        for at in (start..end.saturating_sub(SECOND)).step_by(SECOND).filter(|at| !(119 * SECOND..124 * SECOND).contains(at)) {
            let (own, other) = (&SOUND[at..at + SECOND], &track.pcm.0[at..at + SECOND]);
            let both: f32 = own.iter().zip(other).map(|(x, y)| x * y).sum();
            let energy = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>();
            let alike = both / (energy(own) * energy(other)).sqrt();
            assert!(alike > 0.9, "{alike} at {} s", at / SECOND);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_of_an_ad_or_of_another_song_enters_the_track() {
    let next_song = part("vid-b", 4, &[OTHER.start.clone(), OTHER.between(0, 60_000)].concat(), 0.0);
    // An ad, the song, an ad in the middle of it, the song again from there, the next song; and a piece
    // of the first song's stream that comes late.
    let steps = [ad(1, 30), stream(2, &[(0.0, 0, 50)]), ad(3, 30), next_song, stream(5, &[(0.0, 50, 70)]), stream(2, &[(0.0, 70, 90)])].concat();
    let supply = supplied(Some(page(steps, false)), None).await;
    assert_eq!(supply.track().ms().spans(), [(0, 69_993)]);
    assert_own(supply.track());
    assert_eq!(supply.end_ms(), None, "its end did not come");
}

/// The page has the start and what follows a seek: the rest is not there, and is never heard. With no
/// download and not all of the song, nothing confirms what was heard: it stays off the disk, and the next
/// session hears the song anew.
#[tokio::test(start_paused = true)]
async fn a_hole_is_not_heard_and_a_part_of_the_song_alone_is_not_kept() {
    let first = rig(FakeFetcher { robot: true, ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 90), (0.1, 130, 170)]), false)));
    let all = collect(first.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected), "it is good for the screen");
    let chunks = first.chunks();
    assert!(chunks.iter().all(|&(start, end)| end <= 90_000 || (start >= 129_990 && end <= 170_000)), "{chunks:?}");
    assert!(!on_disk(&first));
    let again = rig(FakeFetcher::default(), None);
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    let (chunks, last, whole) = whole_file().await;
    assert_eq!((again.chunks(), times(&all).pop(), kept(first.cache.path())), (chunks, Some(last), whole));
}

#[tokio::test(start_paused = true)]
async fn a_page_with_other_times_gives_way_to_the_download_and_is_heard_again() {
    let logged = Logged::capture();
    let (chunks, _, whole) = whole_file().await;
    // With much in common, and with the 20 s a page has when a download usually ends.
    for (loaded, playhead) in [(90, 60_000), (20, 0)] {
        let gate = Arc::new(Notify::new());
        let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(late(1_000.0, stream(1, &[(0.0, 0, loaded)])), true)));
        *rig.playhead.lock().unwrap() = Some(playhead);
        // The page's last chunk is being heard when the download ends: it is given up.
        let last = if loaded == 90 { 6 } else { 1 };
        Arc::get_mut(&mut rig.asr).unwrap().hold_call = Some((last, Hold::default()));
        let hold = &rig.asr.hold_call.as_ref().unwrap().1;
        let given_up = hold.arm();
        let rx = rig.start(synced_lines());
        within(hold.started.notified()).await;
        gate.notify_one();
        *rig.playhead.lock().unwrap() = Some(60_000);
        within(given_up).await.expect("what is heard in the wrong place is dropped");
        let all = collect(rx).await;
        if loaded == 90 {
            assert_shift(&times(&all)[0], 10..20, -2_000);
        }
        assert_shift(&times(&all).pop().unwrap(), 0..45, -3_000);
        assert_eq!(rig.chunks()[last..], chunks, "{loaded} s: all of it again, in the download's audio");
        assert_eq!(kept(rig.cache.path()), whole, "{loaded} s");
        assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
        let said = logged.lines("heard anew");
        assert!(said.last().is_some_and(|said| said.contains("WARN") && said.contains(" out=") && said.contains(" seconds=")), "{said:?}");
    }
    assert_eq!(logged.lines("heard anew").len(), 2);
}

/// What the page's audio gave is only written once it is known to be in its place: before that the song
/// changes, the download fails or the app closes, and nothing wrong stays.
#[tokio::test(start_paused = true)]
async fn words_from_a_page_are_not_kept_before_they_are_confirmed() {
    for (name, offset, fetcher) in [
        ("dropped", 1_000.0, hanging()),
        ("dropped, in its place", 0.0, hanging()),
        ("the download fails", 1_000.0, FakeFetcher { fail_download: true, ..Default::default() }),
        ("the downloads are paused", 1_000.0, FakeFetcher { paused: true, ..Default::default() }),
    ] {
        let rig = rig(fetcher, Some(page(late(offset, stream(1, &[(0.0, 0, 90)])), true)));
        let mut rx = rig.start(synced_lines());
        correction(&mut rx).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(rig.chunks().len(), 7, "{name}");
        drop(rx);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!on_disk(&rig), "{name}");
    }
}

/// Confirmed by the download, what the page gave is kept, with nothing heard after it to say so.
#[tokio::test(start_paused = true)]
async fn words_from_a_page_are_kept_once_the_download_confirms_them() {
    let gate = Arc::new(Notify::new());
    let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 90)]), true)));
    Arc::get_mut(&mut rig.asr).unwrap().hold_call = Some((8, Hold::default()));
    let hold = &rig.asr.hold_call.as_ref().unwrap().1;
    let mut rx = rig.start(synced_lines());
    correction(&mut rx).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!on_disk(&rig));
    gate.notify_one();
    within(hold.started.notified()).await;
    // The next chunk is still being heard.
    assert_eq!(kept(rig.cache.path()).covered.spans(), [(0, 86_000)]);
}

/// A stream that is all there, and is not the song: an ad nobody said was one, half a minute long. It does
/// not stop the download, and nothing of it stays.
#[tokio::test(start_paused = true)]
async fn a_whole_stream_of_another_length_does_not_stop_the_download() {
    let gate = Arc::new(Notify::new());
    let short = Webm::encode(&notes(11, 30), 10_000);
    let rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(part("vid-a", 1, &short.file(), 0.0), true)));
    let rx = rig.start(synced_lines());
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!on_disk(&rig));
    gate.notify_one();
    let all = collect(rx).await;
    let (_, last, whole) = whole_file().await;
    assert_eq!((times(&all).pop(), kept(rig.cache.path())), (Some(last), whole));
}

/// The first 12 s have no sound: the 20 s a page has when the download ends are too few to compare.
static LATE_START: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let mut sound = FILE.clone();
    sound[..12 * SECOND].fill(0.0);
    sound
});

/// Too little in common to tell: what came from the page is heard again in the download, and the
/// correction on the screen stays until another one takes its place.
#[tokio::test(start_paused = true)]
async fn what_the_download_cannot_confirm_is_heard_again() {
    let webm = Webm::encode(&LATE_START, 10_000);
    let mut results = Vec::new();
    for page_late in [None, Some(0.0), Some(1_000.0)] {
        let gate = Arc::new(Notify::new());
        let steps = |ms| late(ms, part("vid-a", 1, &[webm.start.clone(), webm.between(0, 20_000)].concat(), 0.0));
        let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, page_late.map(|ms| page(steps(ms), true)));
        rig.sound = Some(&LATE_START);
        Arc::get_mut(&mut rig.asr).unwrap().song = Some(&LATE_START);
        *rig.playhead.lock().unwrap() = Some(0);
        let rx = rig.start(synced_lines());
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(rig.chunks().len(), usize::from(page_late.is_some()));
        gate.notify_one();
        let all = collect(rx).await;
        assert!(times(&all).iter().all(|times| times.iter().any(Option::is_some)));
        results.push((times(&all).pop(), kept(rig.cache.path())));
    }
    assert_eq!(results[1], results[0]);
    assert_eq!(results[2], results[0]);
}

/// The page has a little more than the length an earlier session kept: the song ends all the same.
#[tokio::test(start_paused = true)]
async fn audio_past_the_end_known_is_not_heard_for_ever() {
    let rig = rig(FakeFetcher { paused: true, ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 190), (3.0, 190, 200)]), true)));
    let whole = whole_file().await.2;
    let words: Vec<Word> = whole.words.iter().filter(|w| w.start_ms < 100_000).cloned().collect();
    let before = cache::Heard { duration_ms: 189_000, covered: Coverage::from_spans(&[(0, 100_000)]), words, ..Default::default() };
    cache::store(&cache::words_file(rig.cache.path(), "vid-a").unwrap(), &before).unwrap();
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::Corrected]);
    let own = kept(rig.cache.path());
    assert_eq!((own.duration_ms, own.complete()), (199_993, true));
    assert!(rig.chunks().len() <= 9, "{:?}", rig.chunks());
}

/// A page of pieces that never end.
struct Endless {
    first: Vec<Step>,
    then: PagePart,
}

impl PageAudio for Endless {
    fn listen(&self, _: &str) -> Option<mpsc::Receiver<PagePart>> {
        let (tx, rx) = mpsc::channel(crate::page::PARTS);
        let (first, then) = (self.first.clone(), self.then.clone());
        tokio::spawn(async move {
            for step in first {
                let _ = tx.send(step.part).await;
            }
            while tx.send(then.clone()).await.is_ok() {}
        });
        Some(rx)
    }
}

#[tokio::test(start_paused = true)]
async fn pieces_that_never_end_do_not_hold_the_first_chunk() {
    let mut rig = rig(FakeFetcher { paused: true, ..Default::default() }, None);
    // The song's first 10 s over and over: work for the decoder, and nothing new.
    let then = part("vid-a", 1, &WEBM.between(0, 10_000), 0.0).remove(0).part;
    rig.page = Some(Arc::new(Endless { first: stream(1, &[(0.0, 0, 20)]), then }));
    let mut rx = rig.start(synced_lines());
    let heard = async {
        while rx.recv().await.expect("a chunk") != SyncUpdate::Status(SyncStatus::Corrected) {}
    };
    // The clock stands still while the page gives: wall time.
    let wall = std::time::Instant::now();
    tokio::pin!(heard);
    loop {
        tokio::select! {
            biased;
            () = &mut heard => break,
            () = tokio::task::yield_now() => assert!(wall.elapsed() < Duration::from_secs(10), "no chunk is heard"),
        }
    }
}

/// Nothing new to hear: no step of hearing is shown.
#[tokio::test(start_paused = true)]
async fn a_page_with_only_what_was_heard_shows_no_transcribing() {
    let mut rig = rig(FakeFetcher { robot: true, ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 60)]), false)));
    rig.progress = vec![0, 100];
    let before = cache::Heard { duration_ms: 199_993, covered: Coverage::from_spans(&[(0, 90_000)]), ..Default::default() };
    cache::store(&cache::words_file(rig.cache.path(), "vid-a").unwrap(), &before).unwrap();
    let all = collect(rig.start(synced_lines())).await;
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::DownloadingAudio, unavailable("robot")]);
    assert_eq!(kept(rig.cache.path()), before);
}

/// All of it was heard, but not where it ends: the end is kept when it is known, and the song is not
/// downloaded again.
#[tokio::test(start_paused = true)]
async fn the_end_is_kept_even_with_nothing_left_to_hear() {
    let rig = rig(FakeFetcher::default(), None);
    let whole = whole_file().await.2;
    cache::store(&cache::words_file(rig.cache.path(), "vid-a").unwrap(), &cache::Heard { duration_ms: 0, quiet: None, ..whole.clone() }).unwrap();
    collect(rig.start(synced_lines())).await;
    assert_eq!((rig.fetcher.downloads(), rig.chunks()), (1, vec![]));
    assert_eq!(kept(rig.cache.path()), whole);
}

/// The two suppliers do not agree on the end to the ms: words kept with the end of the download's audio
/// are all of the page's, and the song is not asked for again in every session.
#[tokio::test(start_paused = true)]
async fn the_end_kept_gives_way_to_the_one_of_the_audio_there_is() {
    let whole = whole_file().await.2;
    let rig = rig(hanging(), Some(page(stream(1, &[(0.0, 0, 200)]), true)));
    cache::store(&cache::words_file(rig.cache.path(), "vid-a").unwrap(), &cache::Heard { duration_ms: 200_020, ..whole.clone() }).unwrap();
    collect(rig.start(synced_lines())).await;
    assert_eq!(rig.chunks(), []);
    assert_eq!(kept(rig.cache.path()), whole);
}

/// The download confirms the page's audio while a chunk of it is being heard: that chunk is written with
/// the ones before it, once, and each one after it once.
#[tokio::test(start_paused = true)]
async fn words_confirmed_while_a_chunk_is_heard_are_written_once() {
    let gate = Arc::new(Notify::new());
    let slow: [Arc<Notify>; 2] = Default::default();
    let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 90)]), true)));
    Arc::get_mut(&mut rig.asr).unwrap().slow_call = Some((3, slow.clone()));
    let rx = rig.start(synced_lines());
    within(slow[0].notified()).await;
    gate.notify_one();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!on_disk(&rig));
    slow[1].notify_one();
    collect(rx).await;
    let file = cache::words_file(rig.cache.path(), "vid-a").unwrap();
    let written = cache::STORED.lock().unwrap().iter().filter(|path| **path == file).count();
    assert_eq!(written, rig.chunks().len() - 2);
    assert_eq!(kept(rig.cache.path()), whole_file().await.2);
}

/// The words of an earlier session were confirmed: a page in the wrong place takes nothing from them.
#[tokio::test(start_paused = true)]
async fn a_page_in_the_wrong_place_leaves_the_words_kept_before() {
    let whole = whole_file().await.2;
    let words: Vec<Word> = whole.words.iter().filter(|w| (58_000..86_000).contains(&w.start_ms)).cloned().collect();
    let before = cache::Heard { duration_ms: 199_993, covered: Coverage::from_spans(&[(58_000, 86_000)]), words, ..Default::default() };
    for heard_first in [false, true] {
        let gate = Arc::new(Notify::new());
        let ready = Arc::new(Notify::new());
        let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(late(1_000.0, stream(1, &[(0.0, 0, 120)])), true)));
        cache::store(&cache::words_file(rig.cache.path(), "vid-a").unwrap(), &before).unwrap();
        if !heard_first {
            // The speech server is ready only after the download.
            rig.model_gate = Some(ready.clone());
        }
        let rx = rig.start(synced_lines());
        tokio::time::sleep(Duration::from_secs(5)).await;
        let wrong = rig.chunks().len();
        assert_eq!(wrong > 0, heard_first);
        gate.notify_one();
        tokio::time::sleep(Duration::from_secs(5)).await;
        ready.notify_one();
        let all = collect(rx).await;
        let chunks = rig.chunks()[wrong..].to_vec();
        assert!(chunks.iter().all(|&(start, end)| start >= 84_000 || end <= 60_000), "{chunks:?}");
        assert_shift(&times(&all).pop().unwrap(), 0..45, -3_000);
        assert_eq!(kept(rig.cache.path()).words, whole.words);
    }
}

/// A chunk of the page's audio was lost to the speech server, and all of the song was then heard in the
/// download: nothing is lost.
#[tokio::test(start_paused = true)]
async fn a_chunk_lost_in_the_wrong_place_is_not_a_lost_chunk() {
    let gate = Arc::new(Notify::new());
    let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(late(1_000.0, stream(1, &[(0.0, 0, 90)])), true)));
    let asr = Arc::get_mut(&mut rig.asr).unwrap();
    asr.fail_call = Some(1);
    asr.sung.truncate(5);
    let rx = rig.start(unsynced_lines());
    tokio::time::sleep(Duration::from_secs(5)).await;
    gate.notify_one();
    assert_eq!(statuses(&collect(rx).await).last(), Some(&unavailable("no-match")));
}

/// The end came first, in another stream: all of it is there once the rest is.
#[tokio::test(start_paused = true)]
async fn a_later_stream_can_complete_the_song() {
    let steps = [stream(1, &[(0.0, 130, 200)]), stream(2, &[(0.0, 0, 130)])].concat();
    // The page stays open, and the download never ends.
    let supply = supplied(Some(page(steps, true)), Some(Box::pin(std::future::pending()))).await;
    assert_eq!((supply.track().ms().spans(), supply.end_ms()), (&[(0, 199_993)][..], Some(199_993)));
}

/// The page closes on a song whose last cluster does not say how long it is, and which ends a little before
/// the length its start says: nothing more comes, so that was its end, and the page gave all of it.
#[tokio::test(start_paused = true)]
async fn a_page_that_closes_at_the_end_of_the_song_gave_all_of_it() {
    let mut bytes = Webm::start(Some(200_060.0));
    for (_, cluster) in &WEBM.clusters {
        bytes.extend([&cluster[..4], &[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], &cluster[12..]].concat());
    }
    let whole = supplied(Some(page(part("vid-a", 1, &bytes, 0.0), false)), Some(Box::pin(std::future::pending())));
    let supply = tokio::time::timeout(Duration::from_secs(60), whole).await.expect("the download is stopped");
    assert_eq!((supply.track().ms().spans(), supply.end_ms(), supply.sure()), (&[(0, 199_993)][..], Some(199_993), true));
    // Closed before that, it did not.
    let supply = supplied(Some(page(part("vid-a", 1, &bytes[..bytes.len() - 20_000], 0.0), false)), None).await;
    assert_eq!((supply.end_ms(), supply.sure()), (None, false));
}

/// YouTube Music's list says 200 s of a song that ends up to 1 s before, and its audio some ms before that.
#[tokio::test(start_paused = true)]
async fn the_song_ends_where_its_length_was_rounded_up_from() {
    for (short, its_end) in [(1_008, true), (1_500, true), (1_501, false)] {
        let mut supply = Supply::new("vid-a", 199_993 + short, page(stream(1, &[(0.0, 0, 200)]), true).listen("vid-a"), None);
        // The page stays open: only the end of the song closes it.
        let whole = tokio::time::timeout(Duration::from_secs(60), async { while supply.alive() { supply.step().await } }).await;
        assert_eq!((whole.is_ok(), supply.end_ms(), supply.sure()), (its_end, its_end.then_some(199_993), its_end), "{short} ms short");
    }
}

/// A stream that is not as long as the song is said once, not again with each piece that follows a seek.
#[tokio::test(start_paused = true)]
async fn a_stream_of_another_length_is_said_once() {
    let logged = Logged::capture();
    let short = Webm::encode(&notes(11, 30), 10_000);
    let back = [0, 10_000].map(|at| short.between(at, at + 10_000));
    let steps = [part("vid-a", 1, &short.file(), 0.0), part("vid-a", 1, &back[0], 0.0), part("vid-a", 1, &back[1], 0.0)].concat();
    let supply = supplied(Some(page(steps, false)), None).await;
    assert_eq!((supply.track().ms().spans(), supply.sure()), (&[(0, 29_993)][..], false));
    assert_eq!(logged.lines("sync page audio is not as long as the track").len(), 1);
}

/// The last ms of a stream are not lost to the next.
#[tokio::test(start_paused = true)]
async fn a_new_stream_ends_the_one_before() {
    let supply = supplied(Some(page([stream(1, &[(0.0, 0, 50)]), stream(2, &[])].concat(), false)), None).await;
    assert_eq!(supply.track().ms().spans(), [(0, 49_993)]);
}

/// `abort` in the middle of a cluster, said by a piece with nothing in it.
#[tokio::test(start_paused = true)]
async fn a_restart_counts_with_no_bytes() {
    let cluster = WEBM.between(0, 10_000);
    let mut empty = part("vid-a", 1, &[0], 0.0);
    empty[0].part = PagePart { restart: true, bytes: Vec::new(), ..empty[0].part.clone() };
    let steps = [stream(1, &[]), part("vid-a", 1, &cluster[..cluster.len() / 2], 0.0), empty, part("vid-a", 1, &WEBM.between(20_000, 40_000), 0.0)].concat();
    let supply = supplied(Some(page(steps, false)), None).await;
    assert_eq!(supply.track().ms().spans().last(), Some(&(19_994, 39_993)));
    assert_own(supply.track());
}

/// A driver that gives larger pieces than it should.
#[tokio::test(start_paused = true)]
async fn a_piece_too_large_is_read_all_the_same() {
    let mut step = part("vid-a", 1, &[0], 0.0);
    step[0].part.bytes = WEBM.file();
    assert!(step[0].part.bytes.len() > 4 * crate::page::PART_BYTES);
    let supply = supplied(Some(page(step, false)), None).await;
    assert_eq!(supply.track().pcm.0, *FILE);
}

/// Without a page, a failure after the correction the words kept gave is in the log, as it always was.
#[tokio::test(start_paused = true)]
async fn a_failure_after_the_kept_correction_is_logged() {
    let logged = Logged::capture();
    let first = interrupted_session().await;
    for fetcher in [FakeFetcher { robot: true, ..Default::default() }, FakeFetcher { fail_download: true, ..Default::default() }] {
        let mut again = Rig::new(Arc::new(FakeFetcher { id: Some("vid-a".into()), ..fetcher }));
        again.video_id = Some("vid-a".into());
        let before = logged.lines("sync stopped after its correction").len();
        let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
        assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
        assert_eq!(logged.lines("sync stopped after its correction").len(), before + 1);
    }
}

/// What the version before this one wrote.
#[tokio::test(start_paused = true)]
async fn the_words_of_an_earlier_version_are_still_read() {
    let json = r#"{"duration_ms":199993,"covered":[[0,60000]],"words":[{"text":"river","start_ms":1000,"end_ms":1250},{"text":"and","start_ms":1300,"end_ms":1550}],"quiet":[[120000,124000]]}"#;
    let rig = rig(FakeFetcher::default(), None);
    let file = cache::words_file(rig.cache.path(), "vid-a").unwrap();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, json).unwrap();
    let heard = kept(rig.cache.path());
    assert_eq!((heard.duration_ms, heard.covered.spans(), heard.words.len(), heard.quiet.as_deref()), (199_993, &[(0, 60_000)][..], 2, Some(&[(120_000, 124_000)][..])));
    collect(rig.start(synced_lines())).await;
    assert!(rig.chunks().iter().all(|&(start, _)| start >= 58_000), "{:?}", rig.chunks());
    assert!(kept(rig.cache.path()).complete());
}

/// Their times are only compared with enough audio in common.
#[test]
fn times_are_judged_only_with_enough_in_common() {
    let sound = Pcm16k(SOUND.clone());
    let from = |start: usize, seconds: usize, late: usize| {
        let mut track = Track::default();
        track.put(Placed { at: start * SECOND + late, samples: SOUND[start * SECOND..(start + seconds) * SECOND].to_vec() });
        track
    };
    assert_eq!(from(0, 9, 0).times_in(&sound), Times::Unknown { seconds: 9 });
    assert_eq!(from(0, 9, SECOND).times_in(&sound), Times::Unknown { seconds: 9 }, "a suspicion is not enough");
    assert_eq!(from(0, 20, 0).times_in(&sound), Times::Same { seconds: 20 });
    assert_eq!(from(0, 20, SECOND / 50).times_in(&sound), Times::Same { seconds: 20 }, "20 ms are the format's");
    assert_eq!(from(0, 20, SECOND / 5).times_in(&sound), Times::Differ { out: 20, seconds: 20, at_s: 0 });
    // Of a long one, seconds from all over it.
    assert_eq!(from(0, 100, SECOND / 5).times_in(&sound), Times::Differ { out: 50, seconds: 50, at_s: 0 });
    // A scratch is not a supplier's times.
    let mut scratched = from(0, 40, 0);
    scratched.pcm.0[5 * SECOND..8 * SECOND].copy_from_slice(&SOUND[60 * SECOND..63 * SECOND]);
    assert_eq!(scratched.times_in(&sound), Times::Same { seconds: 40 });
    // Past the end of the download there is nothing to compare with.
    let short = Pcm16k(SOUND[..19 * SECOND + SECOND / 2].to_vec());
    assert_eq!(from(0, 20, 0).times_in(&short), Times::Same { seconds: 19 });
    // Silence says nothing.
    let quiet = Pcm16k(vec![0.0; 200 * SECOND]);
    assert_eq!(Track::whole(quiet).times_in(&sound), Times::Unknown { seconds: 0 });
}

/// The song changes, the player stops, the app closes: the receiver is gone.
#[tokio::test(start_paused = true)]
async fn dropping_the_receiver_stops_both_suppliers() {
    let page = page(stream(1, &[(0.0, 0, 20)]), true);
    let rig = rig(hanging(), Some(page.clone()));
    let hold = rig.fetcher.hang.as_ref().unwrap();
    let stopped = hold.arm();
    let rx = rig.start(synced_lines());
    within(hold.started.notified()).await;
    drop(rx);
    within(stopped).await.expect("the download is dropped");
    within(page.left.notified()).await;
    assert_eq!(rig.tmp_entries(), 0);
}

/// Every word kept: neither supplier is asked.
#[tokio::test(start_paused = true)]
async fn a_song_already_heard_asks_neither_supplier() {
    let first = rig(FakeFetcher::default(), None);
    collect(first.start(synced_lines())).await;
    let page = page(stream(1, &[(0.0, 0, 200)]), true);
    let again = rig(FakeFetcher::default(), Some(page.clone()));
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    assert_eq!(statuses(&all), [SyncStatus::FindingAudio, SyncStatus::Corrected]);
    assert_eq!((again.fetcher.downloads(), *page.listened.lock().unwrap()), (0, 0));
}

/// 20 minutes from both: what is kept is one track, with room for a minute more.
#[test]
fn a_track_takes_room_a_minute_at_a_time() {
    let mut track = Track::default();
    for n in 0..125 {
        track.put(Placed { at: n * 10 * SECOND, samples: vec![0.1; 10 * SECOND] });
        assert!(track.pcm.0.capacity() <= track.pcm.0.len() + 60 * SECOND, "at {n}");
    }
    assert_eq!(track.samples(), [(0, 1250 * SAMPLE_RATE)]);
}

#[test]
fn a_chunk_waits_for_its_audio() {
    let there = |spans: &[(u64, u64)], end, more| Available { have: Coverage::from_spans(spans), end, more };
    let none = Coverage::default();
    // 15 s in a row from 2 s before the playhead, or from where the audio begins.
    assert_eq!(none.next_chunk(&there(&[(0, 14_900)], None, true), Some(0), None), None);
    assert_eq!(none.next_chunk(&there(&[(0, 20_000)], None, true), Some(0), None), Some((0, 15_000)));
    assert_eq!(none.next_chunk(&there(&[(30_000, 50_000)], None, true), Some(30_500), None), Some((30_000, 45_000)));
    // The playhead's is not there yet: the first that is there ahead of it, then the ones before.
    assert_eq!(none.next_chunk(&there(&[(0, 20_000)], None, true), Some(60_000), None), Some((0, 15_000)));
    assert_eq!(none.next_chunk(&there(&[(0, 20_000), (80_000, 99_000)], None, true), Some(60_000), None), Some((80_000, 95_000)));
    // The end of the track, or of what will come, cuts it short.
    assert_eq!(none.next_chunk(&there(&[(0, 9_000)], Some(9_000), true), Some(0), None), Some((0, 9_000)));
    assert_eq!(none.next_chunk(&there(&[(0, 9_000)], None, false), Some(0), None), Some((0, 9_000)));
    // Heard up to 15 s: nothing more until 28 s are there.
    let heard = Coverage::from_spans(&[(0, 15_000)]);
    assert_eq!(heard.next_chunk(&there(&[(0, 27_900)], None, true), Some(5_000), Some(15_000)), None);
    assert_eq!(heard.next_chunk(&there(&[(0, 28_000)], None, true), Some(5_000), Some(15_000)), Some((13_000, 28_000)));
}

/// Whatever there is and was heard, a chunk is of the audio there is, before the end, and has something not
/// heard yet: so every turn of the session's loop covers more, or is its last.
#[test]
fn every_chunk_covers_something_new() {
    let mut seed = 5u32;
    let mut next = |below: u64| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        u64::from(seed >> 8) % below
    };
    for n in 0..20_000 {
        let mut spans = |many: u64| Coverage::from_spans(&(0..many).map(|_| (next(60_000), next(20_000))).map(|(s, long)| (s, s + long)).collect::<Vec<_>>());
        let (have, mut heard) = (spans(3), spans(4));
        let end = (n % 3 > 0).then(|| 30_000 + next(40_000));
        let audio = Available { have, end, more: n % 2 == 0 };
        let (playhead, mut last_end) = ((n % 5 > 0).then(|| next(80_000)), None);
        let covered = |c: &Coverage| c.spans().iter().map(|(s, e)| e - s).sum::<u64>();
        while let Some((start, stop)) = heard.next_chunk(&audio, playhead, last_end) {
            assert!(start < stop && end.is_none_or(|end| stop <= end), "{start}..{stop} of {audio:?}");
            assert!(audio.have.holds(start, stop), "{start}..{stop} of {audio:?}");
            let before = covered(&heard);
            heard.add(start, stop);
            assert!(covered(&heard) > before, "{start}..{stop} was heard, {audio:?}");
            last_end = Some(stop);
        }
    }
}
