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
    rig.page = page.map(|page| page as Arc<dyn PageAudio>);
    rig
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
    while next(&mut rx).await.expect("a correction") != SyncUpdate::Status(SyncStatus::Corrected) {}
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
    let mut heard = Coverage::default();
    for &(start, end) in &chunks {
        let again = heard.spans().iter().map(|&(s, e)| end.min(e).saturating_sub(start.max(s))).max().unwrap_or(0);
        assert!(again <= 2_000, "({start}, {end}) heard again in {chunks:?}");
        heard.add(start, end);
    }
    assert!(heard.complete(199_993));
    assert!(statuses(&all).is_empty(), "{all:?}");
    let (_, last, whole) = whole_file().await;
    let own = kept(rig.cache.path());
    assert_eq!((&own.words, &own.quiet, own.complete()), (&whole.words, &whole.quiet, true));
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
    let (chunks, last, _) = whole_file().await;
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
        let mut own = rig.chunks();
        own.sort_unstable();
        let mut whole = chunks.clone();
        whole.sort_unstable();
        assert_eq!(own.first().map(|c| c.0), whole.first().map(|c| c.0), "{name}");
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
    let mut supply = Supply::new("vid-a", page.and_then(|page| page.listen("vid-a")), download);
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

/// The page has the start and what follows a seek: the rest is not there, and nothing is said of it.
#[tokio::test(start_paused = true)]
async fn a_hole_is_neither_heard_nor_quiet_and_the_next_session_hears_only_it() {
    let first = rig(FakeFetcher { robot: true, ..Default::default() }, Some(page(stream(1, &[(0.0, 0, 90), (0.1, 130, 170)]), false)));
    let all = collect(first.start(synced_lines())).await;
    assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
    let heard = kept(first.cache.path());
    assert_eq!(heard.duration_ms, 0, "the end is not known");
    assert!(!heard.complete());
    assert_eq!(heard.covered.spans().len(), 2);
    assert!(heard.covered.first_gap(89_000, 131_000).is_some_and(|gap| gap < 90_100), "{:?}", heard.covered);
    assert!(heard.quiet.is_none() && heard.quiet().is_empty(), "{:?}", heard.quiet());
    assert_eq!(heard.levels[95 * 20..125 * 20], [None; 600], "nothing is known of the hole");
    // The same song again, downloaded.
    let again = rig(FakeFetcher::default(), None);
    let all = collect(again.start_in(first.cache.path(), synced_lines())).await;
    let chunks = again.chunks();
    assert!(chunks.iter().all(|&(start, end)| start >= 87_000 && (end <= 133_000 || start >= 167_000)), "{chunks:?}");
    let (_, last, whole) = whole_file().await;
    let own = kept(first.cache.path());
    assert_eq!((&own.words, own.duration_ms, own.complete()), (&whole.words, whole.duration_ms, true));
    assert_eq!(own.quiet, whole.quiet);
    assert_eq!(times(&all).pop(), Some(last));
}

#[tokio::test(start_paused = true)]
async fn a_page_with_other_times_gives_way_to_the_download_and_is_heard_again() {
    let logged = Logged::capture();
    let (chunks, _, whole) = whole_file().await;
    // With much in common, and with the 20 s a page has when a download usually ends.
    for (loaded, playhead) in [(90, 60_000), (20, 0)] {
        let gate = Arc::new(Notify::new());
        let mut steps = stream(1, &[(0.0, 0, loaded)]);
        steps.iter_mut().for_each(|step| step.part.offset_ms = 1_000.0);
        let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(steps, true)));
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
        assert_eq!(rig.chunks()[last..], chunks, "{loaded} s: all of it again, in the download's audio");
        assert_eq!(kept(rig.cache.path()), whole, "{loaded} s");
        assert_eq!(statuses(&all).last(), Some(&SyncStatus::Corrected));
        let said = logged.lines("heard anew");
        assert!(said.last().is_some_and(|said| said.contains("WARN") && said.contains(" out=") && said.contains(" seconds=")), "{said:?}");
    }
    assert_eq!(logged.lines("heard anew").len(), 2);
}

/// The wrong words are gone from the disk before anything is heard again.
#[tokio::test(start_paused = true)]
async fn words_heard_in_the_wrong_place_are_not_kept() {
    let gate = Arc::new(Notify::new());
    let mut steps = stream(1, &[(0.0, 0, 90)]);
    steps.iter_mut().for_each(|step| step.part.offset_ms = 1_000.0);
    let mut rig = rig(FakeFetcher { gate: Some(gate.clone()), ..Default::default() }, Some(page(steps, true)));
    // The first chunk after the page's seven is held.
    Arc::get_mut(&mut rig.asr).unwrap().hold_call = Some((8, Hold::default()));
    let hold = &rig.asr.hold_call.as_ref().unwrap().1;
    let stopped = hold.arm();
    let mut rx = rig.start(synced_lines());
    while next(&mut rx).await.expect("a correction") != SyncUpdate::Status(SyncStatus::Corrected) {}
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(rig.chunks().len(), 7);
    assert!(!kept(rig.cache.path()).words.is_empty());
    gate.notify_one();
    within(hold.started.notified()).await;
    drop(rx);
    within(stopped).await.unwrap();
    assert_eq!(kept(rig.cache.path()), cache::Heard::default());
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
