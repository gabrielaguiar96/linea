//! The translation comes after the lyrics, of the track it was made for and no other, as the person turns it on and off.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;

use tokio::sync::{mpsc, watch};

use super::romanization::{read_of, stage, Lrclib, Stage, JA, OTHER};
use super::*;
use crate::playback::translation::{line_from, to_translate};
use TranslationStatus::{Done, Preparing, Translating};

/// What one was asked, where it says what comes of it, and the line it is told is being sung.
type Session = (TranslationRequest, mpsc::Sender<TranslationEvent>, watch::Receiver<Option<usize>>);

#[derive(Default)]
pub(super) struct FakeTranslation {
    sessions: Mutex<Vec<Session>>,
    released: AtomicUsize,
}

impl TranslationProvider for FakeTranslation {
    fn start(&self, request: TranslationRequest, playhead: watch::Receiver<Option<usize>>) -> mpsc::Receiver<TranslationEvent> {
        let (tx, rx) = mpsc::channel(8);
        self.sessions.lock().unwrap().push((request, tx, playhead));
        rx
    }

    fn release(&self) {
        self.released.fetch_add(1, SeqCst);
    }
}

impl FakeTranslation {
    fn requests(&self) -> Vec<TranslationRequest> {
        self.sessions.lock().unwrap().iter().map(|(request, ..)| request.clone()).collect()
    }

    fn session(&self, index: usize) -> mpsc::Sender<TranslationEvent> {
        self.sessions.lock().unwrap()[index].1.clone()
    }

    /// The line that a session is told is being sung.
    fn playhead(&self, index: usize) -> Option<usize> {
        *self.sessions.lock().unwrap()[index].2.borrow()
    }
}

fn wants(translate: Option<Target>) -> AuxPrefs {
    AuxPrefs { romanize: true, translate }
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(10)).await;
}

fn said(lines: &[(&str, &str)]) -> HashMap<String, String> {
    lines.iter().map(|(id, line)| (id.to_string(), line.to_string())).collect()
}

/// Sends what a session says, in its order, and lets the hub take it.
async fn say(session: &mpsc::Sender<TranslationEvent>, status: TranslationStatus, lines: &[(&str, &str)]) {
    session.send(TranslationEvent::Status(status)).await.expect("the session is still followed");
    session.send(TranslationEvent::Lines(said(lines))).await.expect("the session is still followed");
    settle().await;
}

/// The Japanese song on the screen, its translation into Portuguese under way.
async fn translating() -> Stage {
    let stage = stage(JA, Lrclib::Answers);
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    found(&stage.hub).await;
    stage.hub.tick(0).await;
    settle().await;
    stage
}

#[tokio::test(start_paused = true)]
async fn nothing_starts_for_who_never_asked() {
    let stage = stage(JA, Lrclib::Answers);
    assert_eq!(AuxPrefs::default().translate, None);
    found(&stage.hub).await;
    stage.hub.tick(0).await;
    settle().await;
    assert_eq!(stage.translation.requests(), []);
    assert_eq!(stage.hub.state(0).lyrics.translation, None);
}

#[tokio::test(start_paused = true)]
async fn the_lyrics_never_wait_for_the_translation() {
    let stage = stage(JA, Lrclib::Answers);
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    // Nobody ever answers, and they are there all the same, with how they read.
    let state = found(&stage.hub).await;
    assert_eq!((read_of(&state).len(), state.lyrics.translation), (3, None));
    stage.hub.tick(0).await;
    settle().await;
    assert_eq!(stage.hub.tick(0).await.lyrics.status, LyricsStatus::Found);
    let requests = stage.translation.requests();
    assert_eq!(requests.len(), 1, "one session, however many ticks");
    let lines = JA.iter().enumerate().map(|(i, text)| (format!("l{i}"), text.to_string())).collect();
    // The track is paused at 15 s: on its second line, which starts at 14 s.
    assert_eq!((&requests[0], stage.translation.playhead(0)), (&TranslationRequest { language: Some("ja"), target: Target::Pt, lines }, Some(1)));
}

/// Whoever reads the state sees it done with its lines, or neither.
#[tokio::test(start_paused = true)]
async fn one_made_before_is_there_whole_and_done_at_once() {
    let stage = translating().await;
    stage.translation.session(0).send(TranslationEvent::Kept(said(&[("l0", "o mar")]))).await.unwrap();
    settle().await;
    let state = stage.hub.state(0).lyrics.translation.expect("the first thing the session says");
    assert_eq!((state.status, state.target, state.lines), (Done, Target::Pt, said(&[("l0", "o mar")])));
}

#[tokio::test(start_paused = true)]
async fn the_session_is_told_where_the_person_takes_the_song() {
    let stage = translating().await;
    for (position_ms, line) in [(18_500, Some(2)), (10_500, Some(0)), (14_500, Some(1))] {
        stage.fake.set(Some(now_playing("umi", position_ms, 0, false)));
        stage.hub.tick(0).await;
        assert_eq!(stage.translation.playhead(0), line, "at {position_ms} ms");
    }
    assert_eq!(stage.translation.requests().len(), 1, "the same session");
}

#[tokio::test(start_paused = true)]
async fn what_it_says_is_shown_as_it_comes() {
    let stage = translating().await;
    let session = stage.translation.session(0);
    say(&session, Preparing { percent: 40 }, &[]).await;
    let wire = serde_json::to_value(stage.hub.state(0)).unwrap();
    assert_eq!(wire["lyrics"]["translation"], serde_json::json!({ "status": { "status": "preparing", "percent": 40 }, "target": "pt", "lines": {} }));
    say(&session, Translating { done: 1, total: 3 }, &[("l1", "a tua voz")]).await;
    say(&session, Done, &[("l0", "o mar"), ("l1", "a tua voz")]).await;
    let state = stage.hub.tick(0).await.lyrics.translation.unwrap();
    assert_eq!(state, TranslationState { status: Done, target: Target::Pt, lines: said(&[("l0", "o mar"), ("l1", "a tua voz")]) });
}

#[tokio::test(start_paused = true)]
async fn lines_before_any_status_are_ignored() {
    let stage = translating().await;
    stage.translation.session(0).send(TranslationEvent::Lines(said(&[("l0", "o mar")]))).await.unwrap();
    settle().await;
    assert_eq!(stage.hub.state(0).lyrics.translation, None);
}

#[tokio::test(start_paused = true)]
async fn a_late_translation_never_lands_on_the_next_track() {
    let stage = translating().await;
    let session = stage.translation.session(0);
    say(&session, Translating { done: 1, total: 3 }, &[("l0", "o mar")]).await;
    // The next song's lines have the same ids.
    stage.fake.set(Some(now_playing("kaze", 0, 0, false)));
    assert_eq!(stage.hub.state(0).lyrics.translation, None, "not even before the tick");
    // Said between the change and the tick that sees it, or after it: it stays with the song that is gone.
    session.send(TranslationEvent::Lines(said(&[("l0", "o mar, tarde")]))).await.unwrap();
    assert_eq!(stage.hub.tick(0).await.lyrics.translation, None);
    found(&stage.hub).await;
    settle().await;
    assert_eq!(stage.hub.tick(0).await.lyrics.translation, None);
    settle().await;
    assert!(session.is_closed(), "the session of a track that is gone stops");
    assert_eq!(stage.translation.requests().len(), 2, "and the new one has its own");
    say(&stage.translation.session(1), Done, &[("l0", "o vento")]).await;
    assert_eq!(stage.hub.state(0).lyrics.translation.unwrap().lines, said(&[("l0", "o vento")]));
}

#[tokio::test(start_paused = true)]
async fn the_times_of_the_sync_keep_it() {
    let stage = translating().await;
    say(&stage.translation.session(0), Done, &[("l0", "o mar")]).await;
    let session = stage.sync.sessions()[0].clone();
    deliver(&session, SyncEvent::Times(vec![Some(11_000), Some(15_000), Some(19_000)])).await;
    let state = stage.hub.tick(0).await;
    assert_eq!(times_of(state.lyrics.document.as_ref().unwrap())[0], Some(11_000));
    assert_eq!(state.lyrics.translation.unwrap().lines, said(&[("l0", "o mar")]));
    assert_eq!(stage.translation.requests().len(), 1);
}

/// The track is the same one, and its lyrics are others.
#[tokio::test(start_paused = true)]
async fn lyrics_replaced_meanwhile_are_translated_anew() {
    let stage = stage(JA, Lrclib::IsStoodInFor);
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    found(&stage.hub).await;
    stage.hub.tick(0).await;
    settle().await;
    let session = stage.translation.session(0);
    assert_eq!(stage.translation.requests()[0].lines[0].1, OTHER[0]);
    say(&session, Done, &[("l0", "a noite de chuva")]).await;
    let better = stage.until(|state| state.lyrics.origin == Some(ResolutionOrigin::Lrclib)).await;
    assert_eq!(better.lyrics.translation, None, "the lines have the same ids");
    stage.hub.tick(0).await;
    settle().await;
    assert!(session.is_closed());
    assert_eq!(stage.translation.requests()[1].lines[0].1, JA[0]);
}

/// The tray and the control server call from threads with no runtime.
#[tokio::test(start_paused = true)]
async fn turned_on_in_the_middle_it_starts_at_the_line_being_sung() {
    let stage = stage(JA, Lrclib::Answers);
    found(&stage.hub).await;
    let hub = stage.hub.clone();
    std::thread::spawn(move || hub.set_aux_prefs(wants(Some(Target::En)))).join().expect("no runtime is needed");
    settle().await;
    assert_eq!(stage.translation.requests(), [], "nothing before the tick");
    stage.fake.set(Some(now_playing("umi", 18_500, 0, false)));
    stage.hub.tick(0).await;
    settle().await;
    let requests = stage.translation.requests();
    assert_eq!((requests.len(), requests[0].target, stage.translation.playhead(0)), (1, Target::En, Some(2)));
}

#[tokio::test(start_paused = true)]
async fn turning_it_off_clears_it_and_stops_the_work() {
    let stage = translating().await;
    let session = stage.translation.session(0);
    say(&session, Translating { done: 1, total: 3 }, &[("l0", "o mar")]).await;
    let hub = stage.hub.clone();
    std::thread::spawn(move || hub.set_aux_prefs(wants(None))).join().expect("no runtime is needed");
    let state = stage.hub.state(0);
    assert_eq!(state.lyrics.translation, None, "at once, with no tick");
    assert_eq!(read_of(&state).len(), 3, "the romanization is another choice");
    assert_eq!(stage.translation.released.load(SeqCst), 1, "and what it holds in memory");
    settle().await;
    assert!(session.is_closed());
}

#[tokio::test(start_paused = true)]
async fn another_language_starts_it_over() {
    let stage = translating().await;
    let first = stage.translation.session(0);
    say(&first, Done, &[("l0", "o mar")]).await;
    // The same choice again changes nothing.
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    assert!(stage.hub.tick(0).await.lyrics.translation.is_some());
    stage.hub.set_aux_prefs(wants(Some(Target::En)));
    assert_eq!(stage.hub.state(0).lyrics.translation, None);
    stage.hub.tick(0).await;
    settle().await;
    assert!(first.is_closed());
    say(&stage.translation.session(1), Done, &[("l0", "the sea")]).await;
    let state = stage.hub.state(0).lyrics.translation.unwrap();
    assert_eq!((state.target, state.lines), (Target::En, said(&[("l0", "the sea")])));
    assert_eq!(stage.translation.released.load(SeqCst), 0, "the engine may be the same");
}

#[test]
fn instrumental_and_empty_lines_are_not_sent_and_the_playhead_counts_without_them() {
    let mut lines: Vec<LyricLine> = (0..8).map(|i| line(i, Some(1_000 * i as u64))).collect();
    (lines[3].is_instrumental, lines[4].text) = (true, "  ".into());
    assert_eq!(to_translate(&lines).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["l0", "l1", "l2", "l5", "l6", "l7"]);
    assert_eq!(line_from(&lines, Some(5)), Some(3));
    assert_eq!(line_from(&lines, Some(3)), Some(3), "on one that is not sent: the next one");
    assert_eq!(line_from(&lines, None), None);
    assert_eq!(line_from(&lines[..5], Some(4)), None, "after the last one sent");
}

#[test]
fn the_target_is_the_language_the_app_speaks() {
    for (locale, target) in [(Some("pt"), Target::Pt), (Some("pt-PT"), Target::Pt), (Some("pt_BR"), Target::Pt), (Some("en-US"), Target::En), (Some("ja"), Target::En), (None, Target::En)] {
        assert_eq!(Target::of_system(locale), target, "{locale:?}");
    }
}
