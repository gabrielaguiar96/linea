//! What the window is told of the state: only what changed since the last time, and nothing when nothing did.
//!
//! A song that plays is told as an anchor (where it was, when, and how fast it goes): the window works out the rest, and
//! hears of it again only once a reading is somewhere else than that says ([`DRIFT_MS`]). Every message has the next number,
//! so that who lost one knows, and asks for the whole ([`Told::whole`]), as who has just come does.
use serde::Serialize;

use super::{AppState, ArtworkState, Loudness, LyricsState, LyricsStatus, NowPlaying, SyncStatus};
use crate::lang::romanize::Romanization;
use crate::lyrics::ResolutionOrigin;
use crate::player::{PlayerState, QueueItem};
use crate::types::LyricDocument;

/// How far the window's clock may be from the player's before it is told anew. Less than what is seen or heard of a line that
/// lights, and more than two readings of the same clock differ by.
pub const DRIFT_MS: u64 = 30;

/// One message: a part that is absent is as it was, and `null` is there being none. What nobody in the window reads (the
/// position of this instant, the line it lights, the browser's extension) is not in it: the control server gives the state itself.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateNews {
    /// One more than the last message's; the whole has the number of the last one it takes in.
    pub seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now_playing: Option<Option<NowPlaying>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<Option<Loudness>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<LyricsNews>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<LyricsText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artwork: Option<ArtworkState>,
    /// Its `queue` is always empty: it goes apart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<Option<PlayerState>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue: Option<Vec<QueueItem>>,
}

/// How the lyrics are coming along.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsNews {
    pub status: LyricsStatus,
    pub origin: Option<ResolutionOrigin>,
    pub sync: Option<SyncStatus>,
}

/// The lyrics themselves.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsText {
    pub document: Option<LyricDocument>,
    pub romanization: Option<Romanization>,
    pub language: Option<&'static str>,
}

/// The parts, as they were last told.
#[derive(Debug)]
struct Parts {
    now_playing: Option<NowPlaying>,
    volume: Option<Loudness>,
    lyrics: LyricsNews,
    text: LyricsText,
    artwork: ArtworkState,
    player: Option<PlayerState>,
    queue: Vec<QueueItem>,
}

impl Parts {
    fn of(state: AppState) -> Self {
        // Every field by its name: a new one does not build until it is said here whether the window hears of it.
        let AppState { now_playing, position_ms: _, volume, lyrics, active_line: _, artwork, mut player, browser: _ } = state;
        let LyricsState { status, origin, document, sync, romanization, language, foreseen: _ } = lyrics;
        let queue = player.as_mut().map(|player| std::mem::take(&mut player.queue)).unwrap_or_default();
        Self {
            now_playing,
            volume,
            lyrics: LyricsNews { status, origin, sync },
            text: LyricsText { document, romanization, language },
            artwork,
            player,
            queue,
        }
    }
}

/// The one owner of what the window was last told.
#[derive(Debug, Default)]
pub struct Told {
    seq: u64,
    last: Option<Parts>,
}

impl Told {
    /// What there is to say of `state`; `None` when the window knows it all.
    pub fn news(&mut self, state: AppState) -> Option<StateNews> {
        let now = Parts::of(state);
        let Some(last) = &mut self.last else {
            self.seq += 1;
            self.last = Some(now);
            return self.whole();
        };
        let news = StateNews {
            seq: self.seq + 1,
            now_playing: (!goes_on(last.now_playing.as_ref(), now.now_playing.as_ref())).then(|| told(&mut last.now_playing, now.now_playing)),
            volume: (last.volume != now.volume).then(|| told(&mut last.volume, now.volume)),
            lyrics: (last.lyrics != now.lyrics).then(|| told(&mut last.lyrics, now.lyrics)),
            text: (last.text != now.text).then(|| told(&mut last.text, now.text)),
            artwork: (last.artwork != now.artwork).then(|| told(&mut last.artwork, now.artwork)),
            player: (last.player != now.player).then(|| told(&mut last.player, now.player)),
            queue: (last.queue != now.queue).then(|| told(&mut last.queue, now.queue)),
        };
        if news == (StateNews { seq: news.seq, ..StateNews::nothing() }) {
            return None;
        }
        self.seq = news.seq;
        Some(news)
    }

    /// All that was told until now, for who comes after it or lost some; `None` before anything was.
    pub fn whole(&self) -> Option<StateNews> {
        let last = self.last.as_ref()?;
        Some(StateNews {
            seq: self.seq,
            now_playing: Some(last.now_playing.clone()),
            volume: Some(last.volume),
            lyrics: Some(last.lyrics.clone()),
            text: Some(last.text.clone()),
            artwork: Some(last.artwork.clone()),
            player: Some(last.player.clone()),
            queue: Some(last.queue.clone()),
        })
    }
}

impl StateNews {
    fn nothing() -> Self {
        Self { seq: 0, now_playing: None, volume: None, lyrics: None, text: None, artwork: None, player: None, queue: None }
    }
}

fn told<T: Clone>(last: &mut T, now: T) -> T {
    *last = now;
    last.clone()
}

/// Whether what was `told` still says all of `now`: the same track, that goes on as it did.
fn goes_on(told: Option<&NowPlaying>, now: Option<&NowPlaying>) -> bool {
    let (Some(told), Some(now)) = (told, now) else { return told == now };
    let at = now.position_at_ms;
    let here = NowPlaying { position_ms: now.position_ms, position_at_ms: at, ..told.clone() };
    here == *now && told.position_now(at).abs_diff(now.position_now(at)) <= if now.playing { DRIFT_MS } else { 0 }
}
