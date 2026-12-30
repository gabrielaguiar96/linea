//! What the account thinks of the songs that play: liked, disliked or neither, as YouTube Music has it. It keeps it of each
//! `videoId`, so of a song and of its clip apart, and so does this: the one shown and changed is of the recording that plays.
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::RADIO_RETRY_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rating {
    None,
    Liked,
    Disliked,
}

/// What the person presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RatingButton {
    Like,
    Dislike,
}

impl Rating {
    /// What a press makes of it: the same button again takes back what it did.
    fn pressed(self, button: RatingButton) -> Rating {
        let its = match button {
            RatingButton::Like => Rating::Liked,
            RatingButton::Dislike => Rating::Disliked,
        };
        if self == its { Rating::None } else { its }
    }
}

/// The rating the player asks for ([`YouTubePlayer::take_rating_request`](super::YouTubePlayer::take_rating_request)), of
/// this `videoId`. The answer carries its `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatingRequest {
    pub id: u64,
    pub video_id: String,
}

/// A change for YouTube Music to make ([`YouTubePlayer::press_rating`](super::YouTubePlayer::press_rating)): `video_id` is
/// `rating` from now on, whatever plays by then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatingChange {
    pub id: u64,
    pub video_id: String,
    pub rating: Rating,
}

struct Rated {
    /// By YouTube Music's last word.
    confirmed: Rating,
    /// What the person last asked for, shown while it is on its way.
    change: Option<(u64, Rating)>,
}

impl Rated {
    fn shown(&self) -> Rating {
        self.change.map_or(self.confirmed, |(_, rating)| rating)
    }
}

/// The last rating asked for. It is asked for once for each time its song comes to play.
struct Read {
    id: u64,
    video_id: String,
    state: ReadState,
}

enum ReadState {
    Asked,
    Done,
    Failed { retry_at_ms: u64 },
}

/// Whether the page has an account to rate the songs for.
#[derive(Default, PartialEq, Eq)]
enum Account {
    /// The page has not said yet.
    #[default]
    Unknown,
    There,
    /// YouTube Music says there is none, whatever this page still thinks: only another page has one.
    Over,
}

#[derive(Default)]
pub(super) struct Ratings {
    account: Account,
    of: HashMap<String, Rated>,
    /// What YouTube Music takes no rating of.
    refused: HashSet<String>,
    read: Option<Read>,
    /// The `id` of the last request or change (0 before any).
    numbers: u64,
}

impl Ratings {
    /// `None`: not known, or YouTube Music takes none of this one.
    pub(super) fn of(&self, video_id: &str) -> Option<Rating> {
        self.of.get(video_id).map(Rated::shown)
    }

    /// The page has an account.
    pub(super) fn signed_in(&mut self) {
        if self.account == Account::Unknown {
            self.account = Account::There;
        }
    }

    /// Whether a press on this one is taken: from before its rating is known, so that nothing comes and goes at each song.
    pub(super) fn takes(&self, video_id: &str) -> bool {
        self.account == Account::There && !self.refused.contains(video_id)
    }

    /// The request for the rating of `playing`, when it is due. The one of a song gone by is waited for no more.
    pub(super) fn asks(&mut self, playing: &str, now_ms: u64) -> Option<RatingRequest> {
        // Its change says what it is, once it is made.
        if self.of.get(playing).is_some_and(|rated| rated.change.is_some()) {
            return None;
        }
        let due = match self.read.as_ref().filter(|read| read.video_id == playing).map(|read| &read.state) {
            None => true,
            Some(ReadState::Asked | ReadState::Done) => false,
            Some(ReadState::Failed { retry_at_ms }) => now_ms >= *retry_at_ms,
        };
        due.then(|| {
            self.numbers += 1;
            self.read = Some(Read { id: self.numbers, video_id: playing.into(), state: ReadState::Asked });
            RatingRequest { id: self.numbers, video_id: playing.into() }
        })
    }

    pub(super) fn waits_for(&self, id: u64) -> bool {
        self.read.as_ref().is_some_and(|read| read.id == id && matches!(read.state, ReadState::Asked))
    }

    pub(super) fn answered(&mut self, id: u64, answer: Result<Option<Rating>, ()>, now_ms: u64) {
        if !self.waits_for(id) {
            return;
        }
        let Some(read) = &mut self.read else { return };
        read.state = match answer {
            Ok(_) => ReadState::Done,
            Err(()) => ReadState::Failed { retry_at_ms: now_ms + RADIO_RETRY_MS },
        };
        if answer.is_ok() {
            self.account = Account::There;
        }
        match answer {
            Ok(Some(confirmed)) => {
                self.refused.remove(&read.video_id);
                self.of.insert(read.video_id.clone(), Rated { confirmed, change: None });
            }
            Ok(None) => {
                self.of.remove(&read.video_id);
                self.refused.insert(read.video_id.clone());
            }
            Err(()) => {}
        }
    }

    /// `plays`: it is the one that plays, whose buttons are there from before its rating is known.
    pub(super) fn press(&mut self, video_id: &str, button: RatingButton, plays: bool) -> Option<RatingChange> {
        // One not known yet is shown with none, and that is what is pressed.
        if plays && !self.of.contains_key(video_id) && self.takes(video_id) {
            self.of.insert(video_id.into(), Rated { confirmed: Rating::None, change: None });
        }
        let rated = self.of.get_mut(video_id)?;
        let rating = rated.shown().pressed(button);
        self.numbers += 1;
        rated.change = Some((self.numbers, rating));
        // An answer on its way may be of before this.
        if let Some(read) = self.read.as_mut().filter(|read| read.video_id == video_id && matches!(read.state, ReadState::Asked)) {
            read.state = ReadState::Done;
        }
        Some(RatingChange { id: self.numbers, video_id: video_id.into(), rating })
    }

    /// Whether `change` is still the last thing asked for its song.
    pub(super) fn wants(&self, change: &RatingChange) -> bool {
        self.of.get(&change.video_id).is_some_and(|rated| rated.change == Some((change.id, change.rating)))
    }

    /// What came of `change`. `true`: it failed, and the person is to know, since nothing they asked for later took its
    /// place. The rating is again the one there was, and is asked for anew: a change that got no answer may have been made.
    pub(super) fn changed(&mut self, change: &RatingChange, made: bool) -> bool {
        let Some(rated) = self.of.get_mut(&change.video_id) else {
            // The page was opened anew to make it, and what it was asked meanwhile may be of before the change.
            self.read.take_if(|read| read.video_id == change.video_id && matches!(read.state, ReadState::Asked));
            return !made;
        };
        let last = rated.change.is_some_and(|(id, _)| id == change.id);
        if last {
            rated.change = None;
        }
        if made {
            rated.confirmed = change.rating;
            return false;
        }
        if last {
            self.read.take_if(|read| read.video_id == change.video_id);
        }
        last
    }

    /// There is no account any more. When one is asked for next stays as it was.
    pub(super) fn forget(&mut self) {
        self.of.clear();
        self.refused.clear();
        self.account = Account::Over;
    }

    /// Another page is there to answer, maybe of another account.
    pub(super) fn asks_anew(&mut self) {
        self.forget();
        self.account = Account::Unknown;
        self.read = None;
    }
}
