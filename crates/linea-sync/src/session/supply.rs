//! The two suppliers of a track's audio, at work together: the page that plays it ([`PagePart`]s, as it
//! loads) and the download (all of it at once). Both start with the session, and each part of the audio
//! is the one of whoever brought it first: it is the same audio. The first to have all of it stops the
//! other. Neither is a second try of the other: one that ends without audio only leaves the other alone.
//!
//! **One rule says when the audio is the song's** ([`Supply::sure`]): the download is; what the page gave
//! is once the download has the same sound at the same times ([`Track::times_in`]), or once it goes from
//! 0 to an end where the track asked for ends. Only then may the page stop the download, and only then is
//! what was heard kept on disk. Until then it is heard and shown all the same. When the download comes
//! and does not confirm it (other times, or too little in common to tell), the download is right, and
//! what was heard in the page's audio is heard again.
//!
//! **Memory.** Per session, for a track of `m` minutes (20 at most) at 16 kHz in `f32`, 3.84 MB a minute:
//! - the audio there is: 3.84 m MB (the times of a page are refused past 21 minutes);
//! - what the page gave and was not decoded yet: [`PARTS`](crate::page::PARTS) + 1 pieces of at most
//!   [`PART_BYTES`](crate::page::PART_BYTES), and 1 MB of an element cut by the end of one;
//! - when the download ends: the file (some 1 MB a minute) and its audio, 3.84 m MB more until it takes
//!   the page's place.
//!
//! So 20 minutes are at most 77 MB of audio, 154 MB while the download's takes its place, and some
//! 50 MB of files and buffers. Measured on 19 minutes (`examples/parts_probe.rs`), over what the process
//! had: 116 MB with the page alone, 115 MB with the download alone, 203 MB with both.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::coverage::Available;
use super::track::{Times, Track};
use super::SAMPLE_RATE;
use crate::audio::{AudioError, Pcm16k, Placed, PlacedAudio};
use crate::page::PagePart;
use crate::timeline::at_ms;

/// The page's audio ends this near the length asked for, or it is not known to be the song: YouTube Music's
/// list, where that length comes from, rounds it up (by as much as 1 s), and the audio ends some ms before
/// what the player says (8 ms, measured).
const LENGTH_MS: u64 = 1_500;

/// A step that ended without audio: its name (the reason the app is given) and its error, for the log.
#[derive(Debug)]
pub(super) struct Failure {
    pub step: &'static str,
    pub error: String,
}

pub(super) type Download = Pin<Box<dyn Future<Output = Result<Pcm16k, Failure>> + Send>>;

struct Page {
    parts: mpsc::Receiver<PagePart>,
    /// The stream being read, and its decoder; the decoder is away while it works.
    stream: Option<u32>,
    audio: Option<Box<PlacedAudio>>,
    /// Something that is not this track's was left out (said once in the log).
    left_out: bool,
}

/// What ran on the blocking pool.
enum Done {
    Decoded { audio: Option<Box<PlacedAudio>>, placed: Vec<Placed>, error: Option<AudioError> },
    Compared { pcm: Pcm16k, times: Times },
}

pub(super) struct Supply {
    video_id: String,
    /// How long the track asked for is.
    asked_ms: u64,
    page: Option<Page>,
    download: Option<Download>,
    /// One at a time: the pieces of a page go in order.
    work: Option<JoinHandle<Done>>,
    track: Arc<Track>,
    /// Where the track ends, once its last sample came.
    end_ms: Option<u64>,
    sure: bool,
    /// Counts up when what was heard in the page's audio is not to be trusted: the download, which is
    /// here now, did not confirm it.
    pub turn: u32,
    pub failure: Option<Failure>,
}

impl Supply {
    pub fn new(video_id: &str, asked_ms: u64, page: Option<mpsc::Receiver<PagePart>>, download: Option<Download>) -> Self {
        let page = page.map(|parts| Page { parts, stream: None, audio: None, left_out: false });
        Self {
            video_id: video_id.into(),
            asked_ms,
            page,
            download,
            work: None,
            track: Arc::default(),
            end_ms: None,
            sure: false,
            turn: 0,
            failure: None,
        }
    }

    /// More audio may come.
    pub fn alive(&self) -> bool {
        self.page.is_some() || self.download.is_some() || self.work.is_some()
    }

    pub fn track(&self) -> &Arc<Track> {
        &self.track
    }

    /// Where the track ends, once that is known.
    pub fn end_ms(&self) -> Option<u64> {
        self.end_ms
    }

    /// The audio there is is all of the song, and at its times (the rule at the top): no more comes.
    pub fn sure(&self) -> bool {
        self.sure
    }

    /// The page gave something already that was not read yet.
    pub fn behind(&self) -> bool {
        self.work.is_some() || self.page.as_ref().is_some_and(|page| !page.parts.is_empty())
    }

    /// The audio there is to choose a chunk from; `kept` is where an earlier session found the end.
    pub fn available(&self, kept: Option<u64>) -> Available {
        Available { have: self.track.ms(), end: self.end_ms.or(kept), more: self.alive() }
    }

    /// `step`, with the suppliers at work beside it, for something heard in the audio there is; `None`, and
    /// `step` dropped, as soon as that audio is not to be trusted.
    pub async fn hearing<T>(&mut self, step: impl Future<Output = T>) -> Option<T> {
        tokio::pin!(step);
        let turn = self.turn;
        while self.alive() {
            tokio::select! {
                biased;
                out = &mut step => return Some(out),
                () = self.step() => {}
            }
            if self.turn != turn {
                return None;
            }
        }
        Some(step.await)
    }

    /// `step`, with the suppliers at work beside it.
    pub async fn beside<T>(&mut self, step: impl Future<Output = T>) -> T {
        tokio::pin!(step);
        while self.alive() {
            tokio::select! {
                biased;
                out = &mut step => return out,
                () = self.step() => {}
            }
        }
        step.await
    }

    /// Waits for the next thing either supplier does. It can be dropped at any moment: what it waits for
    /// stays here. Not to be called once no supplier is [alive](Self::alive).
    pub async fn step(&mut self) {
        if let Some(work) = self.work.as_mut() {
            let done = work.await;
            self.work = None;
            return self.worked(done);
        }
        let (page, download) = (self.page.as_mut(), self.download.as_mut());
        let part = async {
            match page {
                Some(page) => page.parts.recv().await,
                None => std::future::pending().await,
            }
        };
        let downloaded = async {
            match download {
                Some(download) => download.await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            // The download first: it only runs when it is asked, and a page with pieces waiting, which is
            // always ready, would keep it from starting.
            biased;
            downloaded = downloaded => self.downloaded(downloaded),
            part = part => self.came(part),
        }
    }

    fn came(&mut self, part: Option<PagePart>) {
        let Some(page) = self.page.as_mut() else { return };
        let Some(part) = part else {
            tracing::info!(at_ms = at_ms(), "sync page gives no more audio");
            let (mut placed, mut ended) = (Vec::new(), false);
            if let Some(audio) = page.audio.as_mut() {
                match audio.close(&mut placed) {
                    Ok(()) => ended = audio.ended(),
                    Err(error) => tracing::warn!(at_ms = at_ms(), %error, "sync page audio cut short"),
                }
            }
            self.page = None;
            return self.placed(placed, ended);
        };
        let older = page.stream.is_some_and(|stream| part.stream < stream);
        if part.ad || part.video_id != self.video_id || older {
            if !page.left_out {
                tracing::info!(at_ms = at_ms(), video_id = part.video_id, ad = part.ad, stream = part.stream, "sync page audio of something else left out");
                page.left_out = true;
            }
            return;
        }
        if page.stream.is_none() {
            tracing::info!(at_ms = at_ms(), "sync page audio started");
        }
        let another = page.stream != Some(part.stream);
        page.stream = Some(part.stream);
        let audio = page.audio.take();
        self.work = Some(tokio::task::spawn_blocking(move || {
            let mut placed = Vec::new();
            let decoded = decode_part(audio, another, &part, &mut placed);
            match decoded {
                Ok(audio) => Done::Decoded { audio: Some(audio), placed, error: None },
                Err(error) => Done::Decoded { audio: None, placed, error: Some(error) },
            }
        }));
    }

    fn worked(&mut self, done: Result<Done, tokio::task::JoinError>) {
        match done {
            Ok(Done::Decoded { audio, placed, error }) => {
                let ended = audio.as_ref().is_some_and(|audio| audio.ended());
                if let Some(page) = self.page.as_mut() {
                    page.audio = audio;
                }
                if let Some(error) = error {
                    tracing::warn!(at_ms = at_ms(), %error, "sync page gives no audio that can be read");
                    self.page = None;
                }
                self.placed(placed, ended);
            }
            Ok(Done::Compared { pcm, times }) => self.take(pcm, times),
            Err(error) => {
                tracing::error!(at_ms = at_ms(), %error, "sync audio work failed");
                self.page = None;
            }
        }
    }

    /// Audio of the page, in its place; `ended`: a stream came to its end with it.
    fn placed(&mut self, placed: Vec<Placed>, ended: bool) {
        if !placed.is_empty() {
            let track = Arc::make_mut(&mut self.track);
            placed.into_iter().for_each(|piece| track.put(piece));
        }
        if ended {
            self.ended();
        }
        self.whole();
    }

    /// A stream of the page came to its end: the track's, where it was asked to end.
    fn ended(&mut self) {
        let Some(&(_, end)) = self.track.ms().spans().last() else { return };
        match end.abs_diff(self.asked_ms) <= LENGTH_MS {
            true => self.end_ms = Some(end),
            false => tracing::warn!(at_ms = at_ms(), audio_ms = end, asked_ms = self.asked_ms, "sync page audio is not as long as the track"),
        }
    }

    /// Once the page's end of the track is known, and all that comes before it is there, in whatever order
    /// it came, the page has given the song.
    fn whole(&mut self) {
        if let Some(end) = self.end_ms.filter(|&end| self.track.ms().holds(0, end)) {
            tracing::info!(at_ms = at_ms(), audio_ms = end, downloading = self.download.is_some(), "sync page gave all the audio");
            (self.page, self.download, self.sure) = (None, None, true);
        }
    }

    fn downloaded(&mut self, downloaded: Result<Pcm16k, Failure>) {
        self.download = None;
        match downloaded {
            Ok(pcm) => {
                // It has all of it: the page is read no more.
                self.page = None;
                if self.track.is_empty() {
                    return self.replace(pcm);
                }
                let track = self.track.clone();
                self.work = Some(tokio::task::spawn_blocking(move || {
                    let times = track.times_in(&pcm);
                    Done::Compared { pcm, times }
                }));
            }
            Err(failure) => {
                if self.page.is_some() {
                    tracing::info!(at_ms = at_ms(), step = failure.step, error = failure.error, "sync goes on with the page's audio alone");
                }
                self.failure = Some(failure);
            }
        }
    }

    /// The whole audio, downloaded, takes the place of what the page gave.
    fn take(&mut self, pcm: Pcm16k, times: Times) {
        match times {
            Times::Same { seconds } => tracing::info!(at_ms = at_ms(), seconds, "sync page audio is where the download has it"),
            Times::Differ { out, seconds, at_s } => {
                tracing::warn!(at_ms = at_ms(), out, seconds, at_s, "sync page audio is not where the download has it: the download is used, and heard anew");
                self.turn += 1;
            }
            Times::Unknown { seconds } => {
                tracing::info!(at_ms = at_ms(), seconds, "sync page audio too short to compare with the download, which is heard anew");
                self.turn += 1;
            }
        }
        self.replace(pcm);
    }

    fn replace(&mut self, pcm: Pcm16k) {
        self.end_ms = Some(pcm.0.len() as u64 * 1000 / SAMPLE_RATE);
        self.track = Arc::new(Track::whole(pcm));
        self.sure = true;
    }
}

/// `part` decoded by the stream's decoder, or by a new one for `another` stream, which ends the one before.
fn decode_part(audio: Option<Box<PlacedAudio>>, another: bool, part: &PagePart, placed: &mut Vec<Placed>) -> Result<Box<PlacedAudio>, AudioError> {
    let mut audio = match (audio, another) {
        (Some(audio), false) => audio,
        (before, _) => {
            before.map_or(Ok(()), |mut before| before.finish(placed))?;
            Box::new(PlacedAudio::new()?)
        }
    };
    if part.restart {
        audio.restart(placed)?;
    }
    placed.extend(audio.push(&part.bytes, part.offset_ms)?);
    Ok(audio)
}
