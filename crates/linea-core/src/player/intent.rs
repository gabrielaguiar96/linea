use super::{PlayerCommand, PlayerReport, ReportedState};

/// How long after a command the player may still tell of before it: the time for the command to reach the player
/// and for the player's answer to be read. The frame reports every 250 ms, and at every change.
pub(super) const SETTLE_MS: u64 = 1_000;

/// Whether the person wants the current song playing, and so whether the queue may go on by itself when it ends,
/// turns out not to play or is removed. The one owner of that question: nothing plays without a play.
///
/// A command decides at once, and for [`SETTLE_MS`] a report that says the opposite is dropped: it may have been
/// read before the player got the command. One that agrees ends that wait, unless it was read before the
/// command was even sent. From then on the player's word counts, for a play or a pause made in the player itself (its own button, the system's keys).
#[derive(Debug, Clone, Default)]
pub(super) struct Intent {
    plays: bool,
    /// When the last command was sent, while the player has not agreed with it.
    settling_since: Option<u64>,
    /// The song played since its `Load`: only then is a PAUSED a pause. A load that never plays may read so too.
    played: bool,
    just_paused: Option<JustPaused>,
}

/// The player said it paused less than [`SETTLE_MS`] ago, not counting the time of an ad since. A browser pauses
/// a video that reaches its end right before it says so: when the end comes this soon, that pause is nobody's.
#[derive(Debug, Clone, Copy)]
struct JustPaused {
    /// When it said so, or the last report of an ad since.
    since_ms: u64,
    /// The last report was of an ad.
    in_ad: bool,
}

impl Intent {
    /// The queue may go on by itself.
    pub(super) fn goes_on(&self) -> bool {
        self.plays
    }

    /// A command, as it is decided or as it reaches the player, at `now_ms`. `Seek` and `Show` say nothing. A
    /// `Load` starts from nothing: what was known was about the load before.
    pub(super) fn command(&mut self, command: &PlayerCommand, now_ms: u64) {
        let (plays, played) = match command {
            PlayerCommand::Play => (true, self.played),
            PlayerCommand::Pause | PlayerCommand::Stop => (false, self.played),
            PlayerCommand::Load { play, .. } => (*play, false),
            PlayerCommand::Seek { .. } | PlayerCommand::Show => return,
        };
        *self = Intent { plays, settling_since: Some(now_ms), played, just_paused: None };
    }

    /// A report of the current load. One of an ad says nothing about the song, one way or the other.
    pub(super) fn report(&mut self, report: &PlayerReport) {
        let at_ms = report.position_at_ms;
        self.just_paused = self.just_paused.filter(|paused| (paused.in_ad && report.ad) || at_ms < paused.since_ms + SETTLE_MS);
        if let Some(paused) = &mut self.just_paused {
            paused.in_ad = report.ad;
            if report.ad {
                paused.since_ms = at_ms;
            }
        }
        if report.ad {
            return;
        }
        if report.state == ReportedState::Ended {
            self.plays |= self.just_paused.take().is_some();
            return;
        }
        let plays = match report.state {
            ReportedState::Playing => true,
            ReportedState::Paused | ReportedState::Cued => false,
            _ => return, // on its way to one of them
        };
        if self.settling_since.is_some_and(|since| at_ms < since || (plays != self.plays && at_ms < since + SETTLE_MS)) {
            return;
        }
        self.settling_since = None;
        if plays {
            (self.plays, self.played, self.just_paused) = (true, true, None);
        } else if self.plays && self.played {
            (self.plays, self.just_paused) = (false, Some(JustPaused { since_ms: at_ms, in_ad: false }));
        }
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
        PlayerCommand::Load { video_id: "a".into(), play, start_ms: 0, load_id: 0 }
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
            intent.report(&report(ReportedState::Playing, T - 50_000, false));
            if *command == PlayerCommand::Play {
                intent.report(&report(ReportedState::Paused, T - 40_000, false));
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
                        intent.report(&report(state, at_ms, ad));
                        assert_eq!(intent.goes_on(), expected, "{command:?} (played: {played}), {state:?} at {}, ad: {ad}", at_ms as i64 - T as i64);
                    }
                }
            }
        }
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
                    intent.report(&report(first, at_ms, ad));
                    intent.report(&report(opposite, T + 200, false));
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
            intent.report(&report(ReportedState::Playing, T + 100, false));
            if let Some(command) = command {
                intent.command(&command, T + 5_000);
            }
            intent.report(&report(ReportedState::Paused, T + 5_000, false));
            assert!(!intent.goes_on());
            intent
        };
        let ended = |mut intent: Intent, at_ms: u64| {
            intent.report(&report(ReportedState::Ended, at_ms, false));
            intent.goes_on()
        };
        assert!(ended(paused(None), T + 5_004));
        assert!(ended(paused(None), T + 5_000 + SETTLE_MS - 1));
        assert!(!ended(paused(None), T + 5_000 + SETTLE_MS), "a pause that lasted, though nothing was read in between");
        let mut long_before_an_ad = paused(None);
        long_before_an_ad.report(&report(ReportedState::Playing, T + 5_000 + SETTLE_MS, true));
        assert!(!ended(long_before_an_ad, T + 5_000 + SETTLE_MS + 4), "nor does an ad after it bring it back");
        let mut read_twice = paused(None);
        read_twice.report(&report(ReportedState::Paused, T + 5_002, false));
        assert!(ended(read_twice, T + 5_004), "the timer's reading between the two");
        let mut before_an_ad = paused(None);
        before_an_ad.report(&report(ReportedState::Playing, T + 5_100, true));
        before_an_ad.report(&report(ReportedState::Playing, T + 20_000, true));
        assert!(ended(before_an_ad, T + 20_100), "an ad between them does not count");
        // The song read paused once more after the ad, before its end; and one that stays so.
        for (last_ms, nobodys) in [(T + 20_250, true), (T + 20_000 + SETTLE_MS, false)] {
            let mut around_an_ad = paused(None);
            around_an_ad.report(&report(ReportedState::Playing, T + 5_100, true));
            around_an_ad.report(&report(ReportedState::Playing, T + 20_000, true));
            around_an_ad.report(&report(ReportedState::Paused, last_ms, false));
            assert_eq!(ended(around_an_ad, last_ms + 4), nobodys, "paused again at {}", last_ms - T);
        }
        let mut paused_before = paused(None);
        paused_before.report(&report(ReportedState::Paused, T + 5_000 + SETTLE_MS, false));
        paused_before.report(&report(ReportedState::Playing, T + 7_000, true));
        assert!(!ended(paused_before, T + 7_100), "paused well before the ad");
        for state in [ReportedState::Paused, ReportedState::Cued, ReportedState::Buffering, ReportedState::Unstarted] {
            let mut stays = paused(None);
            stays.report(&report(state, T + 5_000 + SETTLE_MS, false));
            assert!(!ended(stays, T + 6_250), "{state:?}: it stayed paused, so somebody paused it");
        }
        assert!(!ended(paused(Some(PlayerCommand::Pause)), T + 5_004), "paused from Linea");
        let mut played_out = after(&PlayerCommand::Pause, true);
        played_out.report(&report(ReportedState::Ended, T + 5_000, false));
        assert!(!played_out.goes_on(), "an end is not a play");
    }

    #[test]
    fn a_load_starts_from_nothing() {
        // The wait of a pause, and what was known of the song, end with the load before.
        let mut intent = after(&PlayerCommand::Pause, true);
        intent.command(&load(false), T + 100);
        intent.report(&report(ReportedState::Cued, T + 200, false));
        intent.report(&report(ReportedState::Playing, T + 300, false));
        assert!(intent.goes_on());
        intent.command(&load(true), T + 400);
        intent.report(&report(ReportedState::Paused, T + 400 + SETTLE_MS, false));
        assert!(intent.goes_on(), "this load never played");
        // A pause just told by the player is not the next load's.
        let mut intent = after(&PlayerCommand::Pause, true);
        intent.report(&report(ReportedState::Playing, T + SETTLE_MS, false));
        intent.report(&report(ReportedState::Paused, T + 5_000, false));
        intent.command(&load(false), T + 5_001);
        intent.report(&report(ReportedState::Ended, T + 5_002, false));
        assert!(!intent.goes_on());
    }

    #[test]
    fn a_seek_and_a_show_say_nothing() {
        for command in [PlayerCommand::Seek { position_ms: 0 }, PlayerCommand::Show] {
            let mut intent = after(&PlayerCommand::Pause, true);
            intent.report(&report(ReportedState::Paused, T + 100, false));
            intent.command(&command, T + 200);
            assert!(!intent.goes_on());
            intent.report(&report(ReportedState::Playing, T + 300, false));
            assert!(intent.goes_on(), "{command:?} opens no wait");
        }
    }
}
