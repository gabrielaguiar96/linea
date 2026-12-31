use serde::{Deserialize, Serialize};

use crate::types::LyricsTrackRequest;

/// The wall clock positions are read at (ms since the Unix epoch): the one the app ticks the hub
/// with and the one a sync session's playhead reads.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A track as one now-playing source reports it, with the position read at `position_at_ms`
/// (wall clock, ms since the Unix epoch).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub source: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    pub position_ms: u64,
    pub position_at_ms: u64,
    pub playing: bool,
    /// The YouTube video playing, when it is known: Linea's own player says it, and the browser's extension for the
    /// system sources (`crate::browser`), which only report title and artist.
    #[serde(default)]
    pub video_id: Option<String>,
    /// The speed the position moves at while playing, in thousandths (`1000` is 1×): Linea's own
    /// player reads it from the frame (`getPlaybackRate()`); `None` (the system sources) is 1×.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_permille: Option<u32>,
}

/// How far a position playing at `rate_permille` (`None` is 1×) moves in `elapsed_ms` of wall clock.
pub fn advanced_ms(elapsed_ms: u64, rate_permille: Option<u32>) -> u64 {
    match rate_permille {
        None | Some(1_000) => elapsed_ms,
        Some(rate) => elapsed_ms.saturating_mul(u64::from(rate)) / 1_000,
    }
}

impl NowPlaying {
    /// Position at `now_ms`: moves with the clock, at the playback rate, only while playing, never past
    /// the duration.
    pub fn position_now(&self, now_ms: u64) -> u64 {
        let position = if self.playing {
            self.position_ms + advanced_ms(now_ms.saturating_sub(self.position_at_ms), self.rate_permille)
        } else {
            self.position_ms
        };
        self.duration_ms.map_or(position, |duration| position.min(duration))
    }

    /// With its names as they are seen ([`crate::text::visible`]). Everything that plays, and what comes next, comes in the hub by here:
    /// what is searched for, compared, kept and shown is this.
    pub fn readable(self) -> Self {
        use crate::text::visible;
        let album = self.album.as_deref().map(visible).filter(|album| !album.is_empty());
        Self { title: visible(&self.title), artist: visible(&self.artist), album, ..self }
    }

    /// The song, whatever channel noise its title or artist carries, and whichever of its videos plays.
    pub fn identity(&self) -> String {
        crate::identity::document_identity(&self.title, &self.artist)
    }

    /// Linea's own player reports it, whose track nobody else says anything of.
    pub fn is_lineas(&self) -> bool {
        self.source.starts_with("linea:")
    }

    /// Same song, same key, whatever channel noise the title or artist carries; with a video id,
    /// one key per video (`{identity}#{id}`), so two uploads of the same song are two tracks.
    pub fn track_key(&self) -> String {
        let identity = self.identity();
        match &self.video_id {
            Some(id) => format!("{identity}#{id}"),
            None => identity,
        }
    }

    /// What its lyrics are looked for with: its guests as the catalogs write them, whatever language the title came in.
    pub fn to_request(&self) -> LyricsTrackRequest {
        let (title, featured_artists) = crate::guests::plain_guests(&self.title);
        LyricsTrackRequest {
            title,
            artist: self.artist.clone(),
            featured_artists,
            album: self.album.clone(),
            // A player that says 0 has not read it yet.
            duration_ms: self.duration_ms.filter(|length| *length > 0),
            video_id: self.video_id.clone(),
            source_url: None,
        }
    }
}

/// How loud a player that takes a volume from Linea plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loudness {
    /// 0 to 100; 0 is mute.
    At(u8),
    /// Nobody knows: to read it, the system would first ask the person whether Linea may, which waits for them to use it
    /// ([`NowPlayingSource::ask_volume`]).
    Unasked,
}

/// A number, or `"unasked"`.
impl Serialize for Loudness {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Loudness::At(percent) => to.serialize_u8(*percent),
            Loudness::Unasked => to.serialize_str("unasked"),
        }
    }
}

/// The one source that owns the clock on this platform (spec 4.2).
pub trait NowPlayingSource: Send + Sync {
    fn name(&self) -> &'static str;
    fn current(&self) -> Option<NowPlaying>;
    /// The source has read its players at least once: until then, no track only means it does not know yet.
    fn answered(&self) -> bool {
        true
    }
    /// The page that had the track is gone. A track that is only held, the system having said that nothing plays, goes now;
    /// one the system still names stays, whoever is gone. Whether one went.
    fn release(&self) -> bool {
        false
    }
    /// [`current`](Self::current), and how loud that very player plays: read together, since the track may be another's by
    /// the next call. `None` for the volume: it takes none from Linea, and the screens have no control for it. Which players
    /// do is a fixed table of each source's, never found out by trying.
    fn with_volume(&self) -> (Option<NowPlaying>, Option<Loudness>) {
        (self.current(), None)
    }
    /// The volume alone.
    fn volume(&self) -> Option<Loudness> {
        self.with_volume().1
    }
    /// The person used the volume of a player whose level nobody knows ([`Loudness::Unasked`]): how loud it is, once they
    /// let Linea read it, however long they take. `None` when they do not. One that is known asks nothing.
    fn ask_volume(&self) -> Option<u8> {
        match self.volume()? {
            Loudness::At(percent) => Some(percent),
            Loudness::Unasked => None,
        }
    }
    /// The person asks that player, whose level is known, to play this loud, 0 to 100. `false` when it takes none.
    fn set_volume(&self, _percent: u8) -> bool {
        false
    }
    /// Whether the window is on the screen: what only it shows, and the system does not tell of by itself, is read only then.
    fn watched(&self, _seen: bool) {}
    /// Ask the player to act at `now_ms`. `false` when nothing is playing or the player can't.
    fn act(&self, _action: PlaybackAction, _now_ms: u64) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackAction {
    Play,
    Pause,
    Seek(u64),
    Next,
    Previous,
}
