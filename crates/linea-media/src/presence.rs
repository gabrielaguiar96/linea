//! Which players a polled reader (MPRIS on Linux, GSMTC on Windows) has, and what each one said.
//!
//! The one rule of a player's presence: it is there while the system lists it (D-Bus `ListNames`,
//! GSMTC `GetSessions`). A listed player whose read gets no answer is still there, read as its last
//! answer, and so is every player of the last listing when the listing itself gets no answer. Under
//! load the answers stop for seconds on end while the player plays (measured on Linux: Chrome missed
//! the 200 ms D-Bus timeout at load 6–7, each miss a blank the reader used to give up after
//! `EMPTY_GRACE_MS`; the latency runs at load 26–53 had a blank of about 44 s that restarted the
//! track's sync session). An answer with no track is a blank, which `Latest` owns.
//!
//! The hold is bounded by [`QUIET_LIMIT_MS`]: a player that has not answered for that long stops
//! counting as playing. Its clock stops where it would have been at the limit (never past the
//! track's length, `NowPlaying::position_now`), so a hung player no longer holds the clock against
//! one that plays, and its track stays (the same epoch) while the system still lists it.
// The Mac's reader lists nothing (MediaRemote reports one track): it uses only the limit.
#![cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]

use std::collections::{HashMap, HashSet};

use linea_core::playback::NowPlaying;

/// How long a source that stopped answering is still believed: a listed player keeps playing on its
/// last answer this long and then reads as paused; the Mac's MediaRemote, which lists nothing, holds
/// its last track this long and then gives it up (`Latest::event_driven`). One limit for the three
/// readers, from the record: the adapter's restarts wait 1, 2, 4 and 8 s (15 s before the fifth,
/// which waits 30 s: an adapter that broken is not a blink), the Mac's ~37 s gap was inferred to hold
/// a second session started about 16 s after the first, and the old hub rule held a missing track
/// 60 s. 30 s covers the blinks; past it the clock stops rather than guess (the Linux 44 s blank then
/// freezes the lyrics for its last 14 s but keeps the track, its lyrics and its sync session).
pub const QUIET_LIMIT_MS: u64 = 30_000;

/// The answer a player gave last (its tracks: one player, or every session under one app id), and
/// since when it has not answered.
struct Answer {
    tracks: Vec<NowPlaying>,
    quiet_since: Option<u64>,
}

/// `track`, held since `since` without an answer, as read at `now_ms`: itself within
/// [`QUIET_LIMIT_MS`], then paused where its clock was at the limit.
pub(crate) fn held(track: &NowPlaying, since: u64, now_ms: u64) -> NowPlaying {
    let limit = since.saturating_add(QUIET_LIMIT_MS);
    if now_ms <= limit || !track.playing {
        return track.clone();
    }
    NowPlaying { position_ms: track.position_now(limit), position_at_ms: limit, playing: false, ..track.clone() }
}

/// What a polled reader knows of the players it reads (`kind` names them in the log: "mpris
/// player", "gsmtc session").
pub(crate) struct Presence {
    kind: &'static str,
    listed: HashSet<String>,
    answers: HashMap<String, Answer>,
    /// Since when the listing has got no answer (`None`: it answered last time).
    list_quiet_since: Option<u64>,
}

impl Presence {
    pub(crate) fn new(kind: &'static str) -> Self {
        Self { kind, listed: HashSet::new(), answers: HashMap::new(), list_quiet_since: None }
    }

    /// The system's listing: a player off it is gone, with its last answer.
    pub(crate) fn listed(&mut self, names: &[String]) {
        let kind = self.kind;
        if self.list_quiet_since.take().is_some() {
            tracing::info!("the {kind}s' list answers again");
        }
        for gone in self.listed.iter().filter(|name| !names.contains(name)) {
            tracing::info!(player = %gone, "{kind} left the system's list");
        }
        self.listed = names.iter().cloned().collect();
        self.answers.retain(|name, _| names.contains(name));
    }

    /// The track of the listed player `name` after its read (`outcome`: its track, or no answer), at
    /// `now_ms`: its answer, or without one its last answer under the limit. (MPRIS's; GSMTC reads
    /// by app id, [`Presence::answered_all`].)
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn answered<E: std::fmt::Display>(&mut self, name: &str, outcome: Result<Option<NowPlaying>, E>, now_ms: u64) -> Option<NowPlaying> {
        self.answered_all(name, outcome.map(|track| track.into_iter().collect()), now_ms).into_iter().next()
    }

    /// [`Presence::answered`] for a name that stands for several players read together (the GSMTC
    /// sessions under one app id): their tracks when every read answered, or else the name's last
    /// full answer under the limit.
    pub(crate) fn answered_all<E: std::fmt::Display>(&mut self, name: &str, outcome: Result<Vec<NowPlaying>, E>, now_ms: u64) -> Vec<NowPlaying> {
        let kind = self.kind;
        match outcome {
            Ok(tracks) => {
                let previous = self.answers.insert(name.to_string(), Answer { tracks: tracks.clone(), quiet_since: None });
                if previous.is_some_and(|answer| answer.quiet_since.is_some()) {
                    tracing::info!(player = %name, "{kind} answers again");
                }
                tracks
            }
            Err(error) => {
                let answer = self.answers.entry(name.to_string()).or_insert(Answer { tracks: Vec::new(), quiet_since: None });
                if answer.quiet_since.is_none() {
                    tracing::warn!(player = %name, %error, "{kind} did not answer: read as its last answer");
                }
                let since = *answer.quiet_since.get_or_insert(now_ms);
                answer.tracks.iter().map(|track| held(track, since, now_ms)).collect()
            }
        }
    }

    /// Whether the last listing named any player: a reader that cannot even reach the system (no
    /// D-Bus connection, no GSMTC manager) reads as unlisted only then.
    pub(crate) fn has_players(&self) -> bool {
        !self.listed.is_empty()
    }

    /// The listing itself got no answer (`error`): every player of the last listing is read as
    /// unanswered, at `now_ms`, under the same limit. A listing that has not answered for longer
    /// than [`QUIET_LIMIT_MS`] is no listing: its players are gone.
    pub(crate) fn unlisted<E: std::fmt::Display>(&mut self, error: E, now_ms: u64) -> Vec<NowPlaying> {
        let kind = self.kind;
        if self.list_quiet_since.is_none() {
            tracing::warn!(%error, "the {kind}s' list did not answer: the last list stands");
        }
        let since = *self.list_quiet_since.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) > QUIET_LIMIT_MS {
            if !self.listed.is_empty() {
                tracing::warn!(quiet_ms = now_ms - since, "the {kind}s' list did not answer past the limit: its players are gone");
            }
            self.listed.clear();
            self.answers.clear();
            return Vec::new();
        }
        let mut names: Vec<String> = self.listed.iter().cloned().collect();
        names.sort();
        names.iter().flat_map(|name| self.answered_all(name, Err::<Vec<NowPlaying>, _>("the list did not answer"), now_ms)).collect()
    }
}
