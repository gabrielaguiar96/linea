//! The translation comes after the lyrics, of the track it was asked for and no other, as the person turns it on and off.
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use tokio::sync::oneshot;

use super::super::hub::TRANSLATING_AFTER;
use super::romanization::{read_of, stage, Lrclib, Stage, JA, OTHER};
use super::*;
use TranslationStatus::{Done, Translating, Unavailable};

/// One lyrics asked for, and where to say what comes of it.
type Asked = (TranslationRequest, Option<oneshot::Sender<Translated>>);

/// Knows Japanese, and says what it is told to, when it is told.
#[derive(Default)]
pub(super) struct FakeTranslation {
    asked: Mutex<Vec<Asked>>,
    /// What it says at once, in the order it is asked, before it waits to be told.
    at_once: Mutex<VecDeque<Translated>>,
    /// The one it kept.
    kept: Mutex<Option<HashMap<String, String>>>,
}

#[async_trait]
impl TranslationProvider for FakeTranslation {
    fn speaks(&self, language: &str, _: Target) -> bool {
        language == "ja"
    }

    async fn kept(&self, _: &TranslationRequest) -> Option<HashMap<String, String>> {
        self.kept.lock().unwrap().clone()
    }

    async fn translate(&self, request: &TranslationRequest) -> Translated {
        let answer = self.at_once.lock().unwrap().pop_front();
        let (tx, rx) = oneshot::channel();
        self.asked.lock().unwrap().push((request.clone(), Some(tx)));
        match answer {
            Some(answer) => answer,
            None => rx.await.expect("the test tells it, or the hub lets go first"),
        }
    }
}

impl FakeTranslation {
    pub(super) fn requests(&self) -> Vec<TranslationRequest> {
        self.asked.lock().unwrap().iter().map(|(request, _)| request.clone()).collect()
    }

    fn sender(&self, index: usize) -> oneshot::Sender<Translated> {
        self.asked.lock().unwrap()[index].1.take().expect("told once")
    }

    /// Tells the one asked for in the place `index`, and lets the hub take it.
    async fn say(&self, index: usize, answer: Translated) {
        self.sender(index).send(answer).expect("the hub still waits for it");
        settle().await;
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

fn status(stage: &Stage) -> Option<TranslationStatus> {
    stage.hub.state(0).lyrics.translation.map(|translation| translation.status)
}

/// The Japanese song on the screen, and its translation asked for.
async fn translating() -> Stage {
    let stage = stage(JA, Lrclib::Answers);
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    found(&stage.hub).await;
    stage.hub.tick(0).await;
    settle().await;
    stage
}

#[tokio::test(start_paused = true)]
async fn nothing_is_asked_for_who_never_wanted_it() {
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
    assert_eq!(status(&stage), None, "one made before comes in less than this: nothing is said of it");
    tokio::time::sleep(TRANSLATING_AFTER).await;
    assert_eq!(status(&stage), Some(Translating));
    let lines = JA.iter().enumerate().map(|(i, text)| (format!("l{i}"), text.to_string())).collect();
    let request = TranslationRequest { source: "lrclib".into(), id: 7, language: "ja", target: Target::Pt, lines };
    assert_eq!(stage.translation.requests(), [request], "once, however many ticks");
}

#[tokio::test(start_paused = true)]
async fn what_comes_is_shown_under_its_lines() {
    let stage = translating().await;
    stage.translation.say(0, Translated::Lines(said(&[("l0", "o mar"), ("l1", "a sua voz")]))).await;
    let wire = serde_json::to_value(stage.hub.state(0)).unwrap();
    assert_eq!(wire["lyrics"]["translation"], serde_json::json!({ "status": { "status": "done" }, "target": "pt", "lines": { "l0": "o mar", "l1": "a sua voz" } }));
    assert_eq!(stage.hub.tick(0).await.lyrics.translation.unwrap().lines.len(), 2, "and it stays");
}

/// Lyrics that nobody numbered, or in a language that is not translated: nothing is asked.
#[tokio::test(start_paused = true)]
async fn lyrics_that_have_no_translation_are_not_asked_for() {
    let english = ["I was walking by the river at night", "and I could hear your voice again", "until the morning came for us"];
    let of = |lines, lrclib| async move {
        let stage = stage(lines, lrclib);
        stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
        found(&stage.hub).await;
        stage.hub.tick(0).await;
        settle().await;
        (status(&stage), stage.translation.requests().len())
    };
    assert_eq!(of(english, Lrclib::Answers).await, (Some(Unavailable { reason: "language" }), 0));
    assert_eq!(of(JA, Lrclib::IsStoodInFor).await, (Some(Unavailable { reason: "no-catalog" }), 0), "YouTube Music's own");
}

/// As the app's ticker, for so long.
async fn ticks(stage: &Stage, seconds: u64) {
    for _ in 0..seconds * 2 {
        stage.hub.tick(0).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// The song on the screen plays, or is paused.
fn plays(stage: &Stage, playing: bool) {
    stage.fake.set(Some(now_playing("umi", 15_000, 0, playing)));
}

/// The song plays, and `answers` are what comes of asking for its translation, one after another.
async fn answered(answers: impl IntoIterator<Item = Translated>) -> Stage {
    let stage = stage(JA, Lrclib::Answers);
    plays(&stage, true);
    stage.translation.at_once.lock().unwrap().extend(answers);
    stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
    found(&stage.hub).await;
    ticks(&stage, 1).await;
    stage
}

fn later(seconds: u64) -> Translated {
    Translated::Later { after: Duration::from_secs(seconds) }
}

#[tokio::test(start_paused = true)]
async fn one_that_cannot_be_had_now_is_asked_for_again_and_the_lyrics_go_on() {
    let stage = answered([later(60), later(0)]).await;
    assert_eq!(status(&stage), Some(Unavailable { reason: "later" }));
    ticks(&stage, 57).await;
    assert_eq!(stage.translation.requests().len(), 1, "not before it was told to");
    ticks(&stage, 4).await;
    assert_eq!(stage.translation.requests().len(), 2);
    ticks(&stage, 17).await;
    assert_eq!(stage.translation.requests().len(), 3);
    tokio::time::sleep(TRANSLATING_AFTER * 2).await;
    assert_eq!(status(&stage), Some(Unavailable { reason: "later" }), "nothing new is said of it");
    stage.translation.say(2, Translated::Lines(said(&[("l0", "o mar")]))).await;
    assert_eq!(status(&stage), Some(Done));
}

#[tokio::test(start_paused = true)]
async fn it_is_not_asked_for_without_end() {
    let stage = answered(std::iter::repeat_n(later(0), 100)).await;
    ticks(&stage, 600).await;
    assert_eq!(stage.translation.requests().len(), 13, "for as long as a song lasts, and a while more");
    ticks(&stage, 60 * 60).await;
    assert_eq!(stage.translation.requests().len(), 13);
    // Another song has its own.
    stage.fake.set(Some(now_playing("yoru", 0, 0, true)));
    found(&stage.hub).await;
    ticks(&stage, 1).await;
    assert_eq!(stage.translation.requests().len(), 14);
}

#[tokio::test(start_paused = true)]
async fn paused_nobody_is_asked_again_until_it_plays() {
    let stage = answered([later(0), later(0)]).await;
    plays(&stage, false);
    ticks(&stage, 60 * 60).await;
    assert_eq!(stage.translation.requests().len(), 1);
    plays(&stage, true);
    ticks(&stage, 1).await;
    assert_eq!(stage.translation.requests().len(), 2, "at once: it waited enough");
}

#[tokio::test(start_paused = true)]
async fn the_network_back_in_the_same_song_brings_it_within_a_minute() {
    // Three minutes with no network.
    let stage = answered(std::iter::repeat_n(later(0), 5)).await;
    ticks(&stage, 180).await;
    assert_eq!(status(&stage), Some(Unavailable { reason: "later" }));
    ticks(&stage, 60).await;
    stage.translation.say(5, Translated::Lines(said(&[("l0", "o mar")]))).await;
    assert_eq!(status(&stage), Some(Done));
}

#[tokio::test(start_paused = true)]
async fn one_kept_is_shown_at_once_and_a_better_one_or_none_takes_its_place() {
    let old = said(&[("l0", "o mar antigo")]);
    let shown = |stage: &Stage| stage.hub.state(0).lyrics.translation.map(|translation| (translation.status, translation.lines));
    for (answer, then) in [
        (Translated::Lines(said(&[("l0", "o mar")])), (Done, said(&[("l0", "o mar")]))),
        (Translated::Lines(old.clone()), (Done, old.clone())),
        (later(0), (Done, old.clone())),
        (Translated::Never, (Unavailable { reason: "none" }, HashMap::new())),
    ] {
        let stage = stage(JA, Lrclib::Answers);
        *stage.translation.kept.lock().unwrap() = Some(old.clone());
        stage.hub.set_aux_prefs(wants(Some(Target::Pt)));
        found(&stage.hub).await;
        stage.hub.tick(0).await;
        settle().await;
        assert_eq!(shown(&stage), Some((Done, old.clone())), "with nobody's answer yet");
        tokio::time::sleep(TRANSLATING_AFTER * 4).await;
        assert_eq!(shown(&stage), Some((Done, old.clone())), "nothing is said of what is asked meanwhile");
        stage.translation.say(0, answer).await;
        assert_eq!(shown(&stage), Some(then));
    }
}

#[tokio::test(start_paused = true)]
async fn as_it_comes_the_app_is_told_and_waits_for_no_tick() {
    let stage = translating().await;
    let rung = |stage: &Stage| {
        let hub = stage.hub.clone();
        async move { tokio::time::timeout(Duration::from_millis(1), hub.news()).await.is_ok() }
    };
    while rung(&stage).await {} // the lyrics' own
    stage.translation.say(0, Translated::Lines(said(&[("l0", "o mar")]))).await;
    assert!(rung(&stage).await);
}

#[tokio::test(start_paused = true)]
async fn lyrics_with_none_are_asked_for_once() {
    let stage = translating().await;
    stage.translation.say(0, Translated::Never).await;
    assert_eq!(status(&stage), Some(Unavailable { reason: "none" }));
    tokio::time::sleep(Duration::from_secs(600)).await;
    stage.hub.tick(0).await;
    settle().await;
    assert_eq!(stage.translation.requests().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_late_translation_never_lands_on_the_next_track() {
    let stage = translating().await;
    let late = stage.translation.sender(0);
    // The next song's lines have the same ids.
    stage.fake.set(Some(now_playing("yoru", 0, 0, false)));
    assert_eq!(stage.hub.state(0).lyrics.translation, None, "not even before the tick");
    assert_eq!(stage.hub.tick(0).await.lyrics.translation, None);
    found(&stage.hub).await;
    settle().await;
    assert!(late.is_closed(), "nobody waits for a track that is gone");
    stage.hub.tick(0).await;
    settle().await;
    assert_eq!(stage.translation.requests()[1].lines[0].1, OTHER[0], "and the new one has its own");
    stage.translation.say(1, Translated::Lines(said(&[("l0", "a noite de chuva")]))).await;
    assert_eq!(stage.hub.state(0).lyrics.translation.unwrap().lines, said(&[("l0", "a noite de chuva")]));
}

#[tokio::test(start_paused = true)]
async fn the_times_of_the_sync_keep_it() {
    let stage = translating().await;
    stage.translation.say(0, Translated::Lines(said(&[("l0", "o mar")]))).await;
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
    assert_eq!(status(&stage), Some(Unavailable { reason: "no-catalog" }));
    let better = stage.until(|state| state.lyrics.origin == Some(ResolutionOrigin::Lrclib)).await;
    assert_eq!(better.lyrics.translation, None, "the lines have the same ids");
    stage.hub.tick(0).await;
    settle().await;
    assert_eq!(stage.translation.requests()[0].lines[0].1, JA[0]);
}

/// The tray and the control server call from threads with no runtime.
#[tokio::test(start_paused = true)]
async fn turned_on_in_the_middle_it_starts_at_the_next_tick_and_turned_off_it_goes_at_once() {
    let stage = stage(JA, Lrclib::Answers);
    found(&stage.hub).await;
    let turn = |translate| {
        let hub = stage.hub.clone();
        std::thread::spawn(move || hub.set_aux_prefs(wants(translate))).join().expect("no runtime is needed");
    };
    turn(Some(Target::Pt));
    settle().await;
    assert_eq!(stage.translation.requests(), [], "nothing before the tick");
    stage.hub.tick(0).await;
    settle().await;
    // The same choice again changes nothing.
    turn(Some(Target::Pt));
    stage.hub.tick(0).await;
    settle().await;
    let late = stage.translation.sender(0);
    turn(None);
    let state = stage.hub.state(0);
    assert_eq!(state.lyrics.translation, None, "at once, with no tick");
    assert_eq!(read_of(&state).len(), 3, "the romanization is another choice");
    settle().await;
    assert!(late.is_closed(), "nobody waits for it");
    assert_eq!(stage.translation.requests().len(), 1);
}

#[test]
fn instrumental_and_empty_lines_have_nothing_to_translate() {
    let mut document = LyricDocument { source: "lrclib".into(), catalog_id: Some(7), ..synced_doc(&[1_000, 2_000, 3_000, 4_000]) };
    for (line, text) in document.lines.iter_mut().zip([JA[0], "  ", JA[1], JA[2]]) {
        line.text = text.into();
    }
    document.lines[2].is_instrumental = true;
    let request = TranslationRequest::of(&document, Target::Pt).unwrap();
    assert_eq!(request.lines.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["l0", "l3"]);
}
