use super::{PlayerCommand, PlayerReport, ReportedState};

/// How long after a command the player may still tell of before it: the time for the command to reach the player
/// and for the player's answer to be read. The frame reports every 250 ms, and at every change.
pub(super) const SETTLE_MS: u64 = 1_000;

/// Whether the person wants the current song playing, and so whether the queue may go on by itself when it ends,
/// turns out not to play or is removed. The one owner of that question: nothing plays without a play. And the one
/// owner of whose end an ENDED is: the frame says it over and over until a play, or a load, gets to the video.
///
/// A command decides at once, and for [`SETTLE_MS`] a report that says the opposite is dropped: it may have been
/// read before the player got the command. One that agrees ends that wait, unless it was read before the
/// command was even sent. From then on the player's word counts, for a play or a pause made in the player
/// itself (its own button, the system's keys).
///
/// Every state with every command and every report is in the tables of the tests.
#[derive(Debug, Clone, Default)]
pub(super) struct Intent {
    plays: bool,
    /// The video of the last `Load`.
    video_id: String,
    run: Run,
    /// The last command, while the player has not agreed with it.
    settling: Option<Settling>,
    just_paused: Option<JustPaused>,
}

/// Where the current run of the song is: from its `Load`, or from the play after its end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Run {
    /// It has not played: a PAUSED is not a pause yet. A load that never plays may read so too.
    #[default]
    New,
    Played,
    /// It ended. Or the same video was loaded again, and what the player says may still be of its run before.
    /// While a command settles, an ENDED is that one's; once it settled, it is the end, whoever's: a player that
    /// never leaves it does not hold the queue.
    Ended,
}

#[derive(Debug, Clone, Copy)]
struct Settling {
    sent_ms: u64,
    left: Countdown,
}

/// The player said it paused less than [`SETTLE_MS`] ago, not counting the time of an ad since. A browser pauses
/// a video that reaches its end right before it says so: when the end comes this soon, that pause is nobody's.
#[derive(Debug, Clone, Copy)]
struct JustPaused {
    left: Countdown,
    /// The last report was of an ad.
    in_ad: bool,
}

/// [`SETTLE_MS`], running out from one reading to the next. A clock set back stops it for that one step only.
#[derive(Debug, Clone, Copy)]
struct Countdown {
    /// The last reading.
    at_ms: u64,
    left_ms: u64,
}

impl Countdown {
    fn from(at_ms: u64) -> Self {
        Countdown { at_ms, left_ms: SETTLE_MS }
    }

    /// Whether some is left at `at_ms`.
    fn run_to(&mut self, at_ms: u64) -> bool {
        self.left_ms = self.left_ms.saturating_sub(at_ms.saturating_sub(self.at_ms));
        self.at_ms = at_ms;
        self.left_ms > 0
    }
}

impl Settling {
    /// Whether the command still settles at `at_ms`. A reading from before the command takes none of its time.
    fn run_to(&mut self, at_ms: u64) -> bool {
        if at_ms >= self.sent_ms {
            self.left.at_ms = self.left.at_ms.max(self.sent_ms);
        }
        self.left.run_to(at_ms)
    }
}

impl JustPaused {
    /// Whether it is still just paused at `at_ms`: the time between two reports of an ad is the ad's.
    fn run_to(&mut self, at_ms: u64, ad: bool) -> bool {
        if std::mem::replace(&mut self.in_ad, ad) && ad {
            self.left.at_ms = self.left.at_ms.max(at_ms);
            return true;
        }
        self.left.run_to(at_ms)
    }
}

impl Intent {
    /// The queue may go on by itself.
    pub(super) fn goes_on(&self) -> bool {
        self.plays
    }

    /// A command, at `now_ms`. A `Load` starts a new run: what was known was of the one before. A `Seek` says
    /// nothing of what the person wants, but over an ended song it leaves the end; otherwise nothing, as `Show`.
    pub(super) fn command(&mut self, command: &PlayerCommand, now_ms: u64) {
        self.plays = match command {
            PlayerCommand::Play => true,
            PlayerCommand::Pause | PlayerCommand::Stop => false,
            PlayerCommand::Load { video_id, play, .. } => {
                self.run = if self.video_id == *video_id { Run::Ended } else { Run::New };
                self.video_id.clone_from(video_id);
                *play
            }
            PlayerCommand::Seek { .. } if self.run == Run::Ended => self.plays,
            PlayerCommand::Seek { .. } | PlayerCommand::Show => return,
        };
        self.settling = Some(Settling { sent_ms: now_ms, left: Countdown::from(now_ms) });
        self.just_paused = None;
    }

    /// A report of the current video. One of an ad says nothing about the song, one way or the other. `false`: an
    /// ENDED of the run before the last command, which ends nothing.
    #[must_use]
    pub(super) fn report(&mut self, report: &PlayerReport) -> bool {
        let at_ms = report.position_at_ms;
        self.settling.take_if(|settling| !settling.run_to(at_ms));
        self.just_paused.take_if(|paused| !paused.run_to(at_ms, report.ad));
        if report.ad {
            return true;
        }
        let before_the_command = self.settling.is_some_and(|settling| at_ms < settling.sent_ms);
        let plays = match report.state {
            ReportedState::Playing => Some(true),
            ReportedState::Paused | ReportedState::Cued => Some(false),
            ReportedState::Unstarted | ReportedState::Buffering => None, // on its way to one of them
            ReportedState::Ended => {
                if self.settling.is_some() && self.run == Run::Ended {
                    return false;
                }
                self.plays |= self.just_paused.take().is_some();
                self.run = Run::Ended;
                return true;
            }
        };
        let contradicts = self.settling.is_some() && plays.is_some_and(|plays| plays != self.plays);
        if before_the_command || contradicts {
            return true;
        }
        if plays.is_some() {
            self.settling = None;
        }
        match plays {
            Some(true) => (self.plays, self.run, self.just_paused) = (true, Run::Played, None),
            Some(false) if self.plays && self.run == Run::Played => {
                (self.plays, self.just_paused) = (false, Some(JustPaused { left: Countdown::from(at_ms), in_ad: false }));
            }
            _ if self.run == Run::Ended => self.run = Run::New, // it left its end
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When the command is sent.
    const T: u64 = 1_000_000;
    /// The columns of the tables below.
    const STATES: [ReportedState; 6] =
        [ReportedState::Unstarted, ReportedState::Cued, ReportedState::Buffering, ReportedState::Playing, ReportedState::Paused, ReportedState::Ended];

    fn load(play: bool) -> PlayerCommand {
        load_of("a", play)
    }

    fn load_of(video_id: &str, play: bool) -> PlayerCommand {
        PlayerCommand::Load { video_id: video_id.into(), play, start_ms: 0, load_id: 0 }
    }

    fn report(state: ReportedState, at_ms: u64, ad: bool) -> PlayerReport {
        serde_json::from_value(serde_json::json!({"videoId": "a", "state": state, "positionMs": 0, "positionAtMs": at_ms, "ad": ad})).unwrap()
    }

    /// Right after `command`, over a song that had played (and that the player then paused, before a `Play`) or
    /// over a load that never played.
    fn after(command: &PlayerCommand, played: bool) -> Intent {
        let mut intent = Intent::default();
        intent.command(&load(true), T - 60_000);
        if played {
            let _ = intent.report(&report(ReportedState::Playing, T - 50_000, false));
            if *command == PlayerCommand::Play {
                let _ = intent.report(&report(ReportedState::Paused, T - 40_000, false));
            }
        }
        intent.command(command, T);
        intent
    }

    /// Each command, over a song that had played or not, and whether the queue goes on after one report of each
    /// state: read while the command settles, and once it settled.
    fn commands() -> [(PlayerCommand, bool, [bool; 6], [bool; 6]); 10] {
        const O: bool = false;
        const X: bool = true;
        //                                    Unst Cued Buff Play Paus Ended
        [
            (PlayerCommand::Play, true, /* */ [X, X, X, X, X, X], [X, O, X, X, O, X]),
            (PlayerCommand::Play, false, /**/ [X, X, X, X, X, X], [X, X, X, X, X, X]),
            (PlayerCommand::Pause, true, /**/ [O, O, O, O, O, O], [O, O, O, X, O, O]),
            (PlayerCommand::Pause, false, /**/ [O, O, O, O, O, O], [O, O, O, X, O, O]),
            (PlayerCommand::Stop, true, /* */ [O, O, O, O, O, O], [O, O, O, X, O, O]),
            (PlayerCommand::Stop, false, /**/ [O, O, O, O, O, O], [O, O, O, X, O, O]),
            (load(true), true, /*          */ [X, X, X, X, X, X], [X, X, X, X, X, X]),
            (load(true), false, /*         */ [X, X, X, X, X, X], [X, X, X, X, X, X]),
            (load(false), true, /*         */ [O, O, O, O, O, O], [O, O, O, X, O, O]),
            (load(false), false, /*        */ [O, O, O, O, O, O], [O, O, O, X, O, O]),
        ]
    }

    #[test]
    fn every_command_with_every_report() {
        for (command, played, settling, settled) in commands() {
            let asked = after(&command, played).goes_on();
            assert_eq!(asked, matches!(command, PlayerCommand::Play | PlayerCommand::Load { play: true, .. }), "{command:?} decides at once");
            for (column, state) in STATES.into_iter().enumerate() {
                for (at_ms, expected) in [(T - 1, settling[column]), (T, settling[column]), (T + SETTLE_MS - 1, settling[column]), (T + SETTLE_MS, settled[column])] {
                    for (ad, expected) in [(false, expected), (true, asked)] {
                        let mut intent = after(&command, played);
                        let _ = intent.report(&report(state, at_ms, ad));
                        assert_eq!(intent.goes_on(), expected, "{command:?} (played: {played}), {state:?} at {}, ad: {ad}", at_ms as i64 - T as i64);
                    }
                }
            }
        }
    }

    /// The states, as the tables below name them: the queue goes on (`+`) or not (`-`); the run is new (`n`), played
    /// (`p`), just paused (`j`) or ended (`e`); and the last command still settles (`*`).
    fn state(name: &str) -> Intent {
        let settling = name.ends_with('*').then(|| Settling { sent_ms: T, left: Countdown::from(T) });
        let run = match &name[1..2] {
            "n" => Run::New,
            "p" | "j" => Run::Played,
            _ => Run::Ended,
        };
        let just_paused = (&name[1..2] == "j").then(|| JustPaused { left: Countdown::from(T), in_ad: false });
        Intent { plays: name.starts_with('+'), video_id: "a".into(), run, settling, just_paused }
    }

    fn name(intent: &Intent) -> String {
        let run = match intent.run {
            _ if intent.just_paused.is_some() => "j",
            Run::New => "n",
            Run::Played => "p",
            Run::Ended => "e",
        };
        format!("{}{run}{}", if intent.goes_on() { '+' } else { '-' }, if intent.settling.is_some() { "*" } else { "" })
    }

    /// `state` after a report, with a `~` when it is an ENDED that ends nothing.
    fn reported(state_name: &str, state_read: ReportedState, at_ms: u64, ad: bool) -> String {
        let mut intent = state(state_name);
        let counts = intent.report(&report(state_read, at_ms, ad));
        name(&intent) + if counts { "" } else { "~" }
    }

    fn rows(table: &'static str) -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
        table.lines().map(str::split_whitespace).filter_map(|mut row| Some((row.next()?, row.collect())))
    }

    // The columns are `STATES`: Unstarted, Cued, Buffering, Playing, Paused, Ended.

    /// With no command settling: none was sent, or the report was read [`SETTLE_MS`] or more after it.
    const SETTLED: &str = "
        +n    +n  +n  +n  +p  +n  +e
        +p    +p  -j  +p  +p  -j  +e
        +e    +n  +n  +n  +p  +n  +e
        -n    -n  -n  -n  +p  -n  -e
        -p    -p  -p  -p  +p  -p  -e
        -e    -n  -n  -n  +p  -n  -e
        -j    -j  -j  -j  +p  -j  +e
    ";
    /// Read within [`SETTLE_MS`] of the command.
    const SETTLING: &str = "
        +n*   +n* +n* +n* +p  +n* +e*
        +p*   +p* +p* +p* +p  +p* +e*
        +e*   +n* +e* +n* +p  +e* +e*~
        -n*   -n* -n  -n* -n* -n  -e*
        -p*   -p* -p  -p* -p* -p  -e*
        -e*   -n* -n  -n* -e* -n  -e*~
    ";

    #[test]
    fn every_state_with_every_report() {
        let settled = |state_name: &str| state_name.trim_end_matches('*').to_string();
        for (from, to) in rows(SETTLED) {
            for (state_read, to) in STATES.into_iter().zip(to) {
                assert_eq!(reported(from, state_read, T, false), to, "{from}, {state_read:?}");
                assert_eq!(reported(from, state_read, T + SETTLE_MS - 1, false), to, "{from}, {state_read:?}, just before the limit");
                assert_eq!(reported(from, state_read, T, true), from, "{from}, {state_read:?} of an ad");
            }
        }
        // A pause that lasted is one like any other.
        let paused = rows(SETTLED).find(|(from, _)| *from == "-p").unwrap().1;
        for (state_read, to) in STATES.into_iter().zip(paused) {
            assert_eq!(reported("-j", state_read, T + SETTLE_MS, false), to, "-j that lasted, {state_read:?}");
            assert_eq!(reported("-j", state_read, T + SETTLE_MS, true), "-p", "-j that lasted, {state_read:?} of an ad");
        }
        for (from, to) in rows(SETTLING) {
            let once_settled = rows(SETTLED).find(|(row, _)| *row == settled(from)).unwrap().1;
            for ((state_read, to), later) in STATES.into_iter().zip(to).zip(once_settled) {
                for at_ms in [T, T + SETTLE_MS - 1] {
                    assert_eq!(reported(from, state_read, at_ms, false), to, "{from}, {state_read:?} at {}", at_ms - T);
                    assert_eq!(reported(from, state_read, at_ms, true), from, "{from}, {state_read:?} of an ad at {}", at_ms - T);
                }
                assert_eq!(reported(from, state_read, T + SETTLE_MS, false), later, "{from}, {state_read:?} once it settled");
                assert_eq!(reported(from, state_read, T + SETTLE_MS, true), settled(from), "{from}, {state_read:?} of an ad once it settled");
                // Read before the command: nothing, but for the end of a song, which is its end all the same.
                let before = if state_read == ReportedState::Ended { to } else { from };
                assert_eq!(reported(from, state_read, T - 1, false), before, "{from}, {state_read:?} read before the command");
                assert_eq!(reported(from, state_read, T - 1, true), from, "{from}, {state_read:?} of an ad, before the command");
            }
        }
    }

    #[test]
    fn every_state_with_every_command() {
        let states = || rows(SETTLED).chain(rows(SETTLING)).map(|(from, _)| from);
        assert_eq!(states().count(), 13);
        for from in states() {
            let run = if &from[1..2] == "j" { "p" } else { &from[1..2] };
            for (command, to) in [
                (PlayerCommand::Play, format!("+{run}*")),
                (PlayerCommand::Pause, format!("-{run}*")),
                (PlayerCommand::Stop, format!("-{run}*")),
                (load_of("b", true), "+n*".into()),
                (load_of("b", false), "-n*".into()),
                (load_of("a", true), "+e*".into()),
                (load_of("a", false), "-e*".into()),
                (PlayerCommand::Seek { position_ms: 0 }, if run == "e" { format!("{}e*", &from[..1]) } else { from.to_string() }),
                (PlayerCommand::Show, from.to_string()),
            ] {
                let mut intent = state(from);
                intent.command(&command, T + 10);
                assert_eq!(name(&intent), to, "{from}, {command:?}");
            }
        }
    }

    /// The wait ends by the time that passes, not by the clock: set back, it still ends, and what was read before
    /// the command takes none of it.
    #[test]
    fn the_wait_always_ends() {
        let mut intent = state("+e*");
        assert!((0..4).all(|k| !intent.report(&report(ReportedState::Ended, T - 60_000 + 250 * k, false))));
        assert!(intent.report(&report(ReportedState::Ended, T - 59_000, false)));
        let mut intent = state("+e*");
        assert!(!intent.report(&report(ReportedState::Ended, T - 800, false)));
        assert!(!intent.report(&report(ReportedState::Ended, T + SETTLE_MS - 1, false)));
        assert!(intent.report(&report(ReportedState::Ended, T + SETTLE_MS, false)));
    }

    /// The first report ends the wait only when it agrees with the command: then the opposite one right after it,
    /// still within the time, counts.
    #[test]
    fn a_report_that_agrees_ends_the_wait() {
        for (command, played, ..) in commands() {
            let asked = after(&command, played).goes_on();
            let opposite = if asked { ReportedState::Paused } else { ReportedState::Playing };
            for first in STATES {
                let agrees = match first {
                    ReportedState::Playing => asked,
                    ReportedState::Paused | ReportedState::Cued => !asked,
                    _ => false,
                };
                for (at_ms, ad) in [(T, false), (T + 100, false), (T + 100, true), (T - 1, false)] {
                    let mut intent = after(&command, played);
                    let _ = intent.report(&report(first, at_ms, ad));
                    let _ = intent.report(&report(opposite, T + 200, false));
                    let ends = agrees && !ad && at_ms >= T;
                    assert_eq!(intent.goes_on() != asked, ends, "{command:?} (played: {played}), {first:?} at {} (ad: {ad}), then {opposite:?}", at_ms as i64 - T as i64);
                }
            }
        }
    }

    /// A pause told by the player, then reports of the song and of an ad, then its end.
    #[test]
    fn the_pause_right_before_the_end_is_nobodys() {
        let paused = |command: Option<PlayerCommand>| {
            let mut intent = after(&load(true), false);
            let _ = intent.report(&report(ReportedState::Playing, T + 100, false));
            if let Some(command) = command {
                intent.command(&command, T + 5_000);
            }
            let _ = intent.report(&report(ReportedState::Paused, T + 5_000, false));
            assert!(!intent.goes_on());
            intent
        };
        let ended = |mut intent: Intent, at_ms: u64| {
            let _ = intent.report(&report(ReportedState::Ended, at_ms, false));
            intent.goes_on()
        };
        assert!(ended(paused(None), T + 5_004));
        assert!(ended(paused(None), T + 5_000 + SETTLE_MS - 1));
        assert!(!ended(paused(None), T + 5_000 + SETTLE_MS), "a pause that lasted, though nothing was read in between");
        let mut long_before_an_ad = paused(None);
        let _ = long_before_an_ad.report(&report(ReportedState::Playing, T + 5_000 + SETTLE_MS, true));
        assert!(!ended(long_before_an_ad, T + 5_000 + SETTLE_MS + 4), "nor does an ad after it bring it back");
        let mut read_twice = paused(None);
        let _ = read_twice.report(&report(ReportedState::Paused, T + 5_002, false));
        assert!(ended(read_twice, T + 5_004), "the timer's reading between the two");
        let mut before_an_ad = paused(None);
        let _ = before_an_ad.report(&report(ReportedState::Playing, T + 5_100, true));
        let _ = before_an_ad.report(&report(ReportedState::Playing, T + 20_000, true));
        assert!(ended(before_an_ad, T + 20_100), "an ad between them does not count");
        // The song read paused once more after the ad, before its end; and one that stays so.
        for (last_ms, nobodys) in [(T + 20_250, true), (T + 20_000 + SETTLE_MS, false)] {
            let mut around_an_ad = paused(None);
            let _ = around_an_ad.report(&report(ReportedState::Playing, T + 5_100, true));
            let _ = around_an_ad.report(&report(ReportedState::Playing, T + 20_000, true));
            let _ = around_an_ad.report(&report(ReportedState::Paused, last_ms, false));
            assert_eq!(ended(around_an_ad, last_ms + 4), nobodys, "paused again at {}", last_ms - T);
        }
        let mut paused_before = paused(None);
        let _ = paused_before.report(&report(ReportedState::Paused, T + 5_000 + SETTLE_MS, false));
        let _ = paused_before.report(&report(ReportedState::Playing, T + 7_000, true));
        assert!(!ended(paused_before, T + 7_100), "paused well before the ad");
        for state in [ReportedState::Paused, ReportedState::Cued, ReportedState::Buffering, ReportedState::Unstarted] {
            let mut stays = paused(None);
            let _ = stays.report(&report(state, T + 5_000 + SETTLE_MS, false));
            assert!(!ended(stays, T + 6_250), "{state:?}: it stayed paused, so somebody paused it");
        }
        assert!(!ended(paused(Some(PlayerCommand::Pause)), T + 5_004), "paused from Linea");
        let mut played_out = after(&PlayerCommand::Pause, true);
        let _ = played_out.report(&report(ReportedState::Ended, T + 5_000, false));
        assert!(!played_out.goes_on(), "an end is not a play");
    }

    /// Whether the queue goes on after a song that played, paused at `T + 5_000` by nobody's command, and then
    /// these reports.
    fn paused_then(reports: &[(ReportedState, u64, bool)]) -> bool {
        let mut intent = after(&load(true), false);
        let _ = intent.report(&report(ReportedState::Playing, T + 100, false));
        let _ = intent.report(&report(ReportedState::Paused, T + 5_000, false));
        for &(state, at_ms, ad) in reports {
            let _ = intent.report(&report(state, T + at_ms, ad));
        }
        intent.goes_on()
    }

    /// What counts is the time paused, before and after an ad, and never the ad's.
    #[test]
    fn the_time_paused_before_an_ad_counts() {
        use ReportedState::{Ended, Playing};
        assert!(!paused_then(&[(Playing, 5_900, true), (Playing, 20_000, true), (Ended, 20_900, false)]), "900 ms and 900 ms");
        assert!(!paused_then(&[(Playing, 5_500, true), (Playing, 20_000, true), (Ended, 20_500, false)]), "exactly the limit");
        assert!(paused_then(&[(Playing, 5_500, true), (Playing, 20_000, true), (Ended, 20_499, false)]));
        assert!(!paused_then(&[(Playing, 5_400, true), (ReportedState::Paused, 5_800, false), (Playing, 6_100, true), (Ended, 6_200, false)]), "two ads");
    }

    /// The wall clock set back neither keeps a pause new nor makes it old.
    #[test]
    fn a_clock_set_back_does_not_change_how_long_the_pause_was() {
        use ReportedState::{Ended, Paused, Playing};
        let back: Vec<_> = (0..=16).map(|k| (Paused, 250 * k, false)).chain([(Ended, 4_100, false)]).collect();
        assert!(!paused_then(&back), "four seconds paused, read five seconds back");
        assert!(paused_then(&[(Paused, 2_000, false), (Ended, 2_100, false)]));
        assert!(paused_then(&[(Playing, 5_100, true), (Playing, 10_000, true), (Playing, 8_000, true), (Ended, 10_100, false)]), "during an ad");
    }

    #[test]
    fn a_load_starts_from_nothing() {
        // The wait of a pause, and what was known of the song, end with the load before.
        let mut intent = after(&PlayerCommand::Pause, true);
        intent.command(&load(false), T + 100);
        let _ = intent.report(&report(ReportedState::Cued, T + 200, false));
        let _ = intent.report(&report(ReportedState::Playing, T + 300, false));
        assert!(intent.goes_on());
        intent.command(&load(true), T + 400);
        let _ = intent.report(&report(ReportedState::Paused, T + 400 + SETTLE_MS, false));
        assert!(intent.goes_on(), "this load never played");
        // A pause just told by the player is not the next load's.
        let mut intent = after(&PlayerCommand::Pause, true);
        let _ = intent.report(&report(ReportedState::Playing, T + SETTLE_MS, false));
        let _ = intent.report(&report(ReportedState::Paused, T + 5_000, false));
        intent.command(&load(false), T + 5_001);
        let _ = intent.report(&report(ReportedState::Ended, T + 5_002, false));
        assert!(!intent.goes_on());
    }

    #[test]
    fn a_seek_and_a_show_say_nothing() {
        for command in [PlayerCommand::Seek { position_ms: 0 }, PlayerCommand::Show] {
            let mut intent = after(&PlayerCommand::Pause, true);
            let _ = intent.report(&report(ReportedState::Paused, T + 100, false));
            intent.command(&command, T + 200);
            assert!(!intent.goes_on());
            let _ = intent.report(&report(ReportedState::Playing, T + 300, false));
            assert!(intent.goes_on(), "{command:?} opens no wait");
        }
    }
}
