//! What the page says (`page.js`, `snapshot()`), turned into what the player hears: pure, but for what it
//! remembers of the readings before.
use linea_core::player::{PlayerReport, ReportedState};
use serde::Deserialize;

/// One answer of `window.__linea.snapshot()`: the page's own words, so no number of it goes on as it came ([`ms`]).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Snapshot {
    /// The wall clock, in ms since the Unix epoch.
    pub at_ms: f64,
    /// The player is there and takes a `load`.
    pub ready: bool,
    pub signed_in: bool,
    /// The system says there is a network.
    pub online: bool,
    /// Nothing but the video shows.
    pub only: bool,
    /// `None` until the page is told how loud it plays.
    pub volume: Option<Volume>,
    /// Linea's song; `None` before the first `load` and after a `stop`.
    pub song: Option<Song>,
    /// The load did not hold: evaluate `again(loadId)`.
    pub again: Option<Again>,
    /// It did not hold, and it was asked for again as many times as it is going to be.
    pub gave_up: Option<Again>,
    /// Linea's own keys, pressed with the focus in the page since the snapshot before.
    pub keys: Vec<Key>,
}

/// One of the window's keys (`WindowKey` in src/lib/shortcuts.ts): Space, Ctrl+F or ⌘F, and Esc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    Play,
    Search,
    Close,
}

/// How loud the page plays, 0 (mute) to 100: the last it was `told`, and what its player says `now`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Volume {
    pub told: u8,
    pub now: u8,
}

/// Why a load has to be made once more, by no fault of the song (`page.js`, "Asking again").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Again {
    Replaced,
    Stopped,
    Refused,
}

/// Where the last `load` is. Another song that the page put in its player never shows here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Song {
    pub load_id: u64,
    pub video_id: String,
    /// `getPlayerState()`; unstarted until the player has the song, and ended from its end to the next load.
    pub state: i64,
    /// An ad plays over it.
    pub ad: bool,
    /// The song's own clock, during an ad too.
    pub time_s: f64,
    pub duration_s: Option<f64>,
    pub rate: f64,
    pub ends: u64,
    /// How many times this load found that the song cannot play, for the reason in `status`.
    pub failures: u64,
    /// `playabilityStatus.status` of a song that cannot play.
    pub status: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    /// `false`: a song with only its art. `None`: not known yet.
    pub clip: Option<bool>,
    /// The width and the height of the song's own picture; `None` in an ad, and until there is one.
    pub picture: Option<[u32; 2]>,
    /// The video drew a frame of this load.
    pub frame: bool,
}

/// Why the page cannot be the player: not the song's fault, and nothing in the queue is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The song cannot come: there is no network, or none of it gets here.
    Offline,
    /// The page does not work as Linea knows it.
    Changed,
    /// YouTube refuses the streams of songs it says are fine.
    Refused,
}

impl Failure {
    /// The reason of the player's failure (`PlayerStatus::Failed`).
    pub fn reason(self) -> &'static str {
        match self {
            Failure::Offline => "ytmusic-offline",
            Failure::Changed => "ytmusic-changed",
            Failure::Refused => "ytmusic-refused",
        }
    }
}

/// What to do with one snapshot, in this order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub report: Option<PlayerReport>,
    /// Evaluate `window.__linea.again(loadId)`.
    pub again: Option<u64>,
    /// The page has a player and not the load it was given: the system opened a new document (it does when memory runs
    /// out). It takes a new `load`, from where the song was.
    pub gone: bool,
    pub failure: Option<Failure>,
}

/// How long a song may buffer, or an ad take to start, before it is not coming, with a network and with none.
const STALLED_MS: u64 = 20_000;
const STALLED_OFFLINE_MS: u64 = 2_000;
/// How long a page may take to have a player: 26 s was the slowest opening measured, on Windows, the first time.
const NO_PLAYER_MS: u64 = 40_000;

/// No YouTube id is longer (they have 11), and no name is worth more.
const ID_BYTES: usize = 64;
const NAME_CHARS: usize = 300;

fn short(name: &str) -> String {
    name.chars().take(NAME_CHARS).collect()
}

/// Reads one page, from its opening. Another page, another reader.
#[derive(Debug, Default)]
pub struct Reader {
    /// The `failures` of the last load that were told: the player counts a failure each time it hears of one.
    told: (u64, u64),
    waiting: Option<(Waiting, u64)>,
}

/// What the page has been doing for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waiting {
    NoPlayer,
    Buffering { load_id: u64 },
}

impl Reader {
    /// `load_id` is the last `load` evaluated when this snapshot was asked for, `None` before one and after a `stop`: one
    /// sent since is not in it. `now_ms` is a clock that never goes back (the snapshot's own may).
    pub fn read(&mut self, page: &Snapshot, load_id: Option<u64>, now_ms: u64) -> Reading {
        let gone = page.ready && load_id.is_some() && load_id != page.song.as_ref().map(|song| song.load_id);
        if gone {
            *self = Reader::default(); // another document counts from nothing, and says nothing of the load
            return Reading { gone, ..Reading::default() };
        }
        Reading {
            gone: false,
            report: page.song.as_ref().and_then(|song| self.report(song, page.at_ms)),
            again: page.again.and(page.song.as_ref()).map(|song| song.load_id),
            failure: self.failure(page, now_ms),
        }
    }

    /// The song as the player hears it. A song that cannot play is told once, and then no more until it is asked
    /// for again.
    fn report(&mut self, song: &Song, at_ms: f64) -> Option<PlayerReport> {
        if song.video_id.len() > ID_BYTES {
            return None;
        }
        let (error, load_id) = (song.status.as_deref().map(error_for), song.load_id);
        if error.is_some() && std::mem::replace(&mut self.told, (load_id, song.failures)) == (load_id, song.failures) {
            return None;
        }
        Some(PlayerReport {
            video_id: song.video_id.clone(),
            state: state(song.state),
            position_ms: ms(song.time_s),
            position_at_ms: whole(at_ms),
            duration_ms: song.duration_s.map(ms).filter(|&duration| duration > 0),
            error,
            rate_permille: Some(ms(song.rate).min(u64::from(MAX_RATE_PERMILLE)) as u32),
            load_id,
            ends: song.ends,
            title: song.title.as_deref().map(short),
            author: song.author.as_deref().map(short),
            ad: song.ad,
            clip: song.clip,
            picture: song.picture.filter(|sides| sides.iter().all(|&side| side > 0)),
        })
    }

    /// The computer slept: what the page waits for has all its time from now on.
    pub fn slept(&mut self) {
        self.waiting = None;
    }

    fn failure(&mut self, page: &Snapshot, now_ms: u64) -> Option<Failure> {
        let waiting = match &page.song {
            _ if !page.ready => Some(Waiting::NoPlayer),
            // Of an ad, "unstarted" is its media until it first plays; of a song, the page asks for it again (`again`).
            Some(song) if state(song.state) == ReportedState::Buffering || (song.ad && state(song.state) == ReportedState::Unstarted) => Some(Waiting::Buffering { load_id: song.load_id }),
            _ => None,
        };
        let since = match self.waiting {
            Some((was, since)) if Some(was) == waiting => since,
            _ => now_ms,
        };
        self.waiting = waiting.map(|waiting| (waiting, since));
        let waited = |limit_ms: u64| now_ms.saturating_sub(since) >= limit_ms;
        match (waiting, page.gave_up) {
            (Some(Waiting::NoPlayer), _) if waited(NO_PLAYER_MS) => Some(if page.online { Failure::Changed } else { Failure::Offline }),
            (Some(Waiting::Buffering { .. }), _) if waited(if page.online { STALLED_MS } else { STALLED_OFFLINE_MS }) => Some(Failure::Offline),
            (_, Some(_)) if !page.online => Some(Failure::Offline),
            // The page alone says that a song does not start.
            (_, Some(Again::Replaced | Again::Stopped)) => Some(Failure::Changed),
            (_, Some(Again::Refused)) => Some(Failure::Refused),
            _ => None,
        }
    }
}

/// The player's error for a song that cannot play, by the page's `status` and never by its words, which come in
/// the account's language. All of them mark the song. `LOGIN_REQUIRED` is a private song's with nobody signed in,
/// and may be the anti-bot screen's too: `MARKS_IN_A_ROW` stops the queue there.
fn error_for(status: &str) -> u16 {
    match status {
        "ERROR" => 100,
        _ => 150,
    }
}

/// An undocumented state reads as unstarted, never as playing.
pub(super) fn state(state: i64) -> ReportedState {
    match state {
        0 => ReportedState::Ended,
        1 => ReportedState::Playing,
        2 => ReportedState::Paused,
        3 => ReportedState::Buffering,
        5 => ReportedState::Cued,
        _ => ReportedState::Unstarted,
    }
}

/// The end of the year 9999: any time the page tells stays at or under it, so that no sum of the player's overflows.
const MAX_MS: f64 = 253_402_300_799_999.0;
/// The fastest a browser plays.
const MAX_RATE_PERMILLE: u32 = 16_000;

/// `seconds` in whole milliseconds.
fn ms(seconds: f64) -> u64 {
    whole(seconds * 1000.0)
}

/// 0 for anything that is not a time.
fn whole(ms: f64) -> u64 {
    if ms.is_finite() { ms.clamp(0.0, MAX_MS).round() as u64 } else { 0 }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use linea_core::player::{error_rule, ErrorRule, Unplayable};

    /// What page.test.ts checks the page's snapshot against, too.
    pub fn snapshot() -> Snapshot {
        serde_json::from_str(include_str!("snapshot.json")).unwrap()
    }

    fn with(change: impl FnOnce(&mut Snapshot, &mut Song)) -> Snapshot {
        let mut page = snapshot();
        let mut song = page.song.take().unwrap();
        change(&mut page, &mut song);
        page.song = Some(song);
        page
    }

    /// With the load the page has.
    fn read(reader: &mut Reader, page: &Snapshot, now_ms: u64) -> Reading {
        reader.read(page, page.song.as_ref().map(|song| song.load_id), now_ms)
    }

    fn report(page: &Snapshot) -> PlayerReport {
        read(&mut Reader::default(), page, 0).report.unwrap()
    }

    #[test]
    fn a_song_playing_is_its_report() {
        let expected = PlayerReport {
            video_id: "lineaplay01".into(),
            state: ReportedState::Playing,
            position_ms: 3_457,
            position_at_ms: 1_766_000_004_250,
            duration_ms: Some(20_000),
            error: None,
            rate_permille: Some(1_000),
            load_id: 7,
            ends: 0,
            title: Some("Linea player one".into()),
            author: Some("Linea E2E".into()),
            ad: false,
            clip: Some(true),
            picture: Some([1920, 1080]),
        };
        assert_eq!(read(&mut Reader::default(), &snapshot(), 0), Reading { report: Some(expected), again: None, gone: false, failure: None });
    }

    #[test]
    fn a_name_is_cut_and_an_id_that_is_none_says_nothing() {
        let page = with(|_, song| (song.title, song.author) = (Some("é".repeat(5_000)), Some("a".repeat(300))));
        assert_eq!((report(&page).title, report(&page).author), (Some("é".repeat(300)), Some("a".repeat(300))));
        let page = with(|_, song| song.video_id = "v".repeat(65));
        assert_eq!(read(&mut Reader::default(), &page, 0).report, None);
    }

    #[test]
    fn every_state_has_its_name_and_an_unknown_one_is_not_playing() {
        use ReportedState::*;
        for (number, name) in [(-1, Unstarted), (0, Ended), (1, Playing), (2, Paused), (3, Buffering), (5, Cued), (4, Unstarted), (9, Unstarted)] {
            assert_eq!(report(&with(|_, song| song.state = number)).state, name, "{number}");
        }
    }

    #[test]
    fn the_load_the_ends_and_the_ad_go_as_they_are() {
        let told = report(&with(|_, song| (song.load_id, song.ends, song.ad, song.rate) = (12, 3, true, 1.25)));
        assert_eq!((told.load_id, told.ends, told.ad, told.rate_permille), (12, 3, true, Some(1_250)));
    }

    #[test]
    fn numbers_that_are_no_time_are_zero_and_no_duration() {
        let told = report(&with(|_, song| (song.time_s, song.duration_s) = (-1.0, Some(0.0))));
        assert_eq!((told.position_ms, told.duration_ms), (0, None));
        assert_eq!(report(&with(|_, song| song.duration_s = None)).duration_ms, None);
        assert_eq!([f64::NAN, f64::NEG_INFINITY, f64::INFINITY].map(ms), [0, 0, 0]);
    }

    /// Numbers no real page tells: the player goes on adding to them, and must not overflow.
    #[test]
    fn a_number_too_big_stops_at_a_time_the_player_can_count_from() {
        let told = report(&with(|page, song| (page.at_ms, song.time_s, song.duration_s, song.rate) = (1e30, 1e300, Some(1e300), 1e30)));
        let max = MAX_MS as u64;
        assert_eq!((told.position_at_ms, told.position_ms, told.duration_ms, told.rate_permille), (max, max, Some(max), Some(MAX_RATE_PERMILLE)));
        assert!(max.checked_mul(u64::from(MAX_RATE_PERMILLE)).is_some_and(|ms| ms.checked_add(max).is_some()));
        let told = report(&with(|page, song| (page.at_ms, song.rate) = (f64::NAN, f64::NAN)));
        assert_eq!((told.position_at_ms, told.rate_permille), (0, Some(0)), "and the player takes no rate of 0");
        assert_eq!(report(&with(|_, song| song.rate = 4_294_967.296)).rate_permille, Some(MAX_RATE_PERMILLE), "2^32 is not 0");
        assert_eq!(report(&with(|_, song| song.duration_s = Some(f64::MAX))).duration_ms, None, "no number of milliseconds");
    }

    #[test]
    fn with_no_song_there_is_nothing_to_tell() {
        let page = Snapshot { song: None, ..snapshot() };
        assert_eq!(Reader::default().read(&page, None, 0), Reading::default());
    }

    #[test]
    fn a_load_the_page_no_longer_has_is_gone() {
        let bare = |ready| Snapshot { ready, song: None, only: false, ..snapshot() };
        let gone = |page: &Snapshot, load_id| Reader::default().read(page, load_id, 0).gone;
        assert!(gone(&bare(true), Some(7)));
        assert!(!gone(&bare(false), Some(7)), "a page with no player yet takes no load");
        assert!(!gone(&bare(true), None), "nothing was asked of it, or it was stopped");
        assert!(!gone(&snapshot(), None));
        assert!(!gone(&snapshot(), Some(7)));
        // And that is all there is to it, whatever the page still says of a load before.
        let just_gone = Reading { gone: true, ..Reading::default() };
        let mut reader = Reader::default();
        assert_eq!(reader.read(&bare(true), Some(7), 0), just_gone);
        for (again, gave_up, state, status) in [(None, None, 1, None), (Some(Again::Stopped), None, -1, None), (None, Some(Again::Refused), 3, None), (None, Some(Again::Replaced), -1, Some("ERROR"))] {
            let old = with(|page, song| (page.again, page.gave_up, song.state, song.status, song.failures) = (again, gave_up, state, status.map(Into::into), 1));
            for now_ms in [0, 2 * STALLED_MS] {
                assert_eq!(reader.read(&old, Some(8), now_ms), just_gone, "{old:?}");
            }
            assert_eq!((reader.told, reader.waiting), Default::default(), "nor is any of it remembered");
        }
    }

    #[test]
    fn a_new_document_counts_from_nothing() {
        let mut reader = Reader::default();
        assert!(read(&mut reader, &failed(7, 1, "ERROR"), 0).report.is_some());
        assert!(reader.read(&Snapshot { song: None, ..snapshot() }, Some(7), 250).gone);
        assert!(read(&mut reader, &failed(7, 1, "ERROR"), 500).report.is_some(), "its first failure is a new one");
        let buffers = with(|_, song| song.state = 3);
        read(&mut reader, &buffers, 1_000);
        reader.read(&Snapshot { song: None, ..snapshot() }, Some(7), 2_000);
        assert_eq!(read(&mut reader, &buffers, STALLED_MS + 1_500).failure, None);
    }

    fn failed(load_id: u64, failures: u64, status: &str) -> Snapshot {
        with(|_, song| (song.load_id, song.failures, song.state, song.status) = (load_id, failures, -1, Some(status.into())))
    }

    #[test]
    fn a_song_that_cannot_play_is_marked_by_its_status() {
        for (status, mark) in [("UNPLAYABLE", Unplayable::EmbedBlocked), ("LOGIN_REQUIRED", Unplayable::EmbedBlocked), ("ERROR", Unplayable::NotFound), ("SOMETHING_NEW", Unplayable::EmbedBlocked)] {
            let told = report(&failed(1, 1, status));
            assert_eq!(error_rule(told.error.unwrap()), ErrorRule::Mark(mark), "{status}");
        }
    }

    #[test]
    fn a_failure_is_told_once_until_the_song_is_asked_for_again() {
        let mut reader = Reader::default();
        let mut tells = |load_id, failures| read(&mut reader, &failed(load_id, failures, "ERROR"), 0).report.map(|report| report.load_id);
        assert_eq!([tells(1, 1), tells(1, 1), tells(1, 1)], [Some(1), None, None]);
        assert_eq!([tells(1, 2), tells(1, 2)], [Some(1), None], "played again");
        assert_eq!([tells(2, 1), tells(2, 1)], [Some(2), None], "the next load");
    }

    /// `PlayerReport`s of a bad song at the end of the queue, as the engine sends them: read over and over, one mark.
    #[test]
    fn a_bad_song_read_over_and_over_is_one_mark() {
        let mut reader = Reader::default();
        let marks = (0..40).filter_map(|n| read(&mut reader, &failed(1, 1, "UNPLAYABLE"), n * 250).report).filter(|report| report.error.is_some()).count();
        assert_eq!(marks, 1);
    }

    #[test]
    fn asking_again_names_the_load_and_the_song_goes_on_being_told() {
        for again in [Again::Replaced, Again::Stopped, Again::Refused] {
            let reading = read(&mut Reader::default(), &with(|page, song| (page.again, song.state) = (Some(again), -1)), 0);
            assert_eq!((reading.again, reading.failure), (Some(7), None));
            assert_eq!(reading.report.unwrap().error, None, "{again:?} says nothing against the song");
        }
        let words = ["replaced", "stopped", "refused"].map(|word| serde_json::from_value::<Again>(word.into()).unwrap());
        assert_eq!(words, [Again::Replaced, Again::Stopped, Again::Refused], "the page's own words");
    }

    #[test]
    fn given_up_it_is_the_pages_failure_and_never_the_songs() {
        for (gave_up, online, failure) in [
            (Again::Replaced, true, Some(Failure::Changed)),
            (Again::Refused, true, Some(Failure::Refused)),
            (Again::Stopped, true, Some(Failure::Changed)),
            (Again::Replaced, false, Some(Failure::Offline)),
            (Again::Refused, false, Some(Failure::Offline)),
            (Again::Stopped, false, Some(Failure::Offline)),
        ] {
            let reading = read(&mut Reader::default(), &with(|page, song| (page.gave_up, page.online, song.state) = (Some(gave_up), online, -1)), 0);
            assert_eq!(reading.failure, failure, "{gave_up:?}, online: {online}");
            assert_eq!(reading.report.unwrap().error, None);
        }
        // Whatever the song was before that: an ad over it, or waiting, or played.
        let mut reader = Reader::default();
        for (state, ad) in [(5, false), (2, false), (1, false), (0, false), (-1, true)] {
            read(&mut reader, &with(|_, song| (song.state, song.ad) = (state, ad)), 0);
            let gave_up = with(|page, song| (page.gave_up, song.ad, song.state) = (Some(Again::Stopped), ad, -1));
            assert_eq!(read(&mut reader, &gave_up, 0).failure, Some(Failure::Changed), "after {state}, an ad: {ad}");
        }
        assert_eq!([Failure::Offline, Failure::Changed, Failure::Refused].map(Failure::reason), ["ytmusic-offline", "ytmusic-changed", "ytmusic-refused"]);
    }

    /// The first moment a page that keeps saying the same fails, read every 250 ms from 1 s on.
    fn fails(page: &Snapshot) -> Option<(u64, Failure)> {
        let mut reader = Reader::default();
        (4..400).map(|n| n * 250).find_map(|now_ms| Some((now_ms - 1_000, read(&mut reader, page, now_ms).failure?)))
    }

    #[test]
    fn a_song_that_buffers_and_buffers_has_no_network() {
        let buffers = |online| with(|page, song| (page.online, song.state) = (online, 3));
        assert_eq!(fails(&buffers(true)), Some((STALLED_MS, Failure::Offline)));
        assert_eq!(fails(&buffers(false)), Some((STALLED_OFFLINE_MS, Failure::Offline)));
        assert_eq!(fails(&with(|page, song| (page.online, song.state, song.ad) = (false, 3, true))), Some((STALLED_OFFLINE_MS, Failure::Offline)), "an ad that stops coming");
        assert_eq!(fails(&with(|_, song| (song.state, song.ad) = (-1, true))), Some((STALLED_MS, Failure::Offline)), "an ad that never comes");
        for state in [-1, 0, 1, 2, 5] {
            assert_eq!(fails(&with(|page, song| (page.online, song.state) = (false, state))), None, "{state}: what is there plays on");
        }
    }

    #[test]
    fn each_wait_is_its_own() {
        let mut reader = Reader::default();
        let buffers = |load_id| with(|_, song| (song.state, song.load_id) = (3, load_id));
        assert_eq!(read(&mut reader, &buffers(1), 0).failure, None);
        assert_eq!(read(&mut reader, &snapshot(), 10_000).failure, None);
        assert_eq!(read(&mut reader, &buffers(1), 11_000).failure, None);
        assert_eq!(read(&mut reader, &buffers(1), STALLED_MS + 10_999).failure, None, "it had played in between");
        assert_eq!(read(&mut reader, &buffers(2), STALLED_MS + 11_000).failure, None, "another load");
        assert_eq!(read(&mut reader, &buffers(2), 2 * STALLED_MS + 11_000).failure, Some(Failure::Offline));
        assert_eq!(read(&mut reader, &snapshot(), 2 * STALLED_MS + 11_250).failure, None, "and it is over when it plays");
    }

    #[test]
    fn a_page_with_no_player_changed_or_never_came() {
        let bare = |online| Snapshot { ready: false, online, song: None, ..snapshot() };
        assert_eq!(fails(&bare(true)), Some((NO_PLAYER_MS, Failure::Changed)));
        assert_eq!(fails(&bare(false)), Some((NO_PLAYER_MS, Failure::Offline)));
    }
}
