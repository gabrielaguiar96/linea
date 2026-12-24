//! Audio that comes in pieces, each put where its own times say: what a page gives its media source,
//! with holes (a seek), repeats (a seek back, another quality) and new starts. [`decode`](super::decode)
//! joins the packets of a file in the file's order, which is right for a whole file and wrong here.

use super::webm::{Item, Reader, Start};
use super::{decode_err, opus_pre_skip, AudioError, OpusMono, To16k, OPUS_RATE, TARGET_RATE};

/// A packet this far from where the one before it ended does not follow it. Times are whole ms, and a
/// packet is 20 ms.
const FOLLOWS_MS: f64 = 15.0;
/// No packet is put after this: 20 minutes, the longest track synced, and a minute. Audio is kept by
/// its time, so this bounds the memory a wrong time could ask for.
const LAST_MS: f64 = 21.0 * 60.0 * 1000.0;
/// A stream says its length to within this of where its last packet ends.
const END_MS: f64 = 100.0;
/// Within this when its last cluster does not say where it ends: less than a packet.
const LAST_PACKET_MS: f64 = 15.0;

/// Samples at 16 kHz and the index of the first one in the track.
#[derive(Debug, PartialEq)]
pub struct Placed {
    pub at: usize,
    pub samples: Vec<f32>,
}

/// Packets that follow each other.
struct Run {
    /// Where the next sample goes.
    at: usize,
    /// When the next packet should begin.
    due_ms: f64,
    /// Samples at 48 kHz still to drop: the encoder's, before the track's first one.
    skip: usize,
}

/// One stream of WebM/Opus decoded as it comes. An error is final: what it is given is not
/// WebM/Opus in the clear, or its times are not a track's.
pub struct PlacedAudio {
    reader: Reader,
    opus: OpusMono,
    to_16k: To16k,
    pre_skip: usize,
    duration_ms: Option<f64>,
    /// How far the last piece's times are moved.
    offset_ms: f64,
    ended: bool,
    run: Option<Run>,
}

impl PlacedAudio {
    pub fn new() -> Result<Self, AudioError> {
        Ok(Self { reader: Reader::new(), opus: OpusMono::new()?, to_16k: To16k::new(OPUS_RATE)?, pre_skip: 0, duration_ms: None, offset_ms: 0.0, ended: false, run: None })
    }

    /// The end of the track came with the last piece, or with the [`close`](Self::close) after it: where the
    /// stream says it is, with nothing of its cluster left out.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// The buffer dropped what it was reading (`SourceBuffer.abort`): the run ends here, and the next piece
    /// begins a new element.
    pub fn restart(&mut self, out: &mut Vec<Placed>) -> Result<(), AudioError> {
        self.reader.restart();
        self.finish(out)
    }

    /// The samples `bytes` completes; every time in them is moved by `offset_ms`. The last few ms of
    /// a run come with what follows it, or with [`PlacedAudio::finish`].
    pub fn push(&mut self, bytes: &[u8], offset_ms: f64) -> Result<Vec<Placed>, AudioError> {
        let mut out = Vec::new();
        (self.offset_ms, self.ended) = (offset_ms, false);
        for item in self.reader.push(bytes).map_err(decode_err)? {
            match item {
                Item::Start(Start { head, duration_ms }) => {
                    self.finish(&mut out)?;
                    self.pre_skip = opus_pre_skip(&head)?;
                    self.duration_ms = duration_ms.or(self.duration_ms);
                }
                Item::Packets { at_ms, packets } => {
                    let at_ms = at_ms + offset_ms;
                    if self.run.as_ref().is_none_or(|run| (at_ms - run.due_ms).abs() > FOLLOWS_MS) {
                        self.finish(&mut out)?;
                        self.run = Some(self.begin(at_ms)?);
                    }
                    for packet in &packets {
                        self.put(packet, &mut out)?;
                    }
                }
            }
        }
        let near = match self.reader.cluster_ended() {
            Some(true) => END_MS,
            Some(false) => f64::NEG_INFINITY,
            None => LAST_PACKET_MS,
        };
        if self.within(near) {
            self.finish(&mut out)?;
            self.ended = true;
        }
        Ok(out)
    }

    /// The run being decoded is within `near` ms of the end the stream says.
    fn within(&self, near: f64) -> bool {
        self.run.as_ref().zip(self.duration_ms).is_some_and(|(run, end)| run.due_ms >= end + self.offset_ms - near)
    }

    /// No more of the stream will come, so a cluster that does not say where it ends, ends here.
    pub fn close(&mut self, out: &mut Vec<Placed>) -> Result<(), AudioError> {
        let ended = self.reader.cluster_ended().is_none() && self.within(END_MS);
        self.finish(out)?;
        self.ended = ended;
        Ok(())
    }

    /// The end of the run being decoded: its last few ms.
    pub fn finish(&mut self, out: &mut Vec<Placed>) -> Result<(), AudioError> {
        let Some(run) = self.run.take() else { return Ok(()) };
        let mut samples = Vec::new();
        self.to_16k.finish(&mut samples)?;
        add(out, run.at, samples);
        Ok(())
    }

    fn begin(&mut self, at_ms: f64) -> Result<Run, AudioError> {
        if !(-FOLLOWS_MS..=LAST_MS).contains(&at_ms) {
            return Err(decode_err(format!("a packet at {at_ms} ms")));
        }
        self.opus.restart()?;
        let first = (at_ms * f64::from(OPUS_RATE) / 1000.0).round() as i64 - self.pre_skip as i64;
        let step = i64::from(OPUS_RATE / TARGET_RATE);
        let at = ((first.max(0) + step / 2) / step) as usize;
        Ok(Run { at, due_ms: at_ms, skip: (-first).max(0) as usize })
    }

    fn put(&mut self, packet: &[u8], out: &mut Vec<Placed>) -> Result<(), AudioError> {
        let Some(run) = self.run.as_mut() else { return Ok(()) };
        let mono = self.opus.decode(packet)?;
        run.due_ms += mono.len() as f64 * 1000.0 / f64::from(OPUS_RATE);
        if run.due_ms > LAST_MS {
            return Err(decode_err("audio past the longest track"));
        }
        let from = run.skip.min(mono.len());
        run.skip -= from;
        let mut samples = Vec::new();
        self.to_16k.push(&mono[from..], &mut samples)?;
        let at = run.at;
        run.at += samples.len();
        add(out, at, samples);
        Ok(())
    }
}

/// `samples` at `at`, with the piece before them when they follow it.
fn add(out: &mut Vec<Placed>, at: usize, mut samples: Vec<f32>) {
    match out.last_mut() {
        _ if samples.is_empty() => {}
        Some(last) if last.at + last.samples.len() == at => last.samples.append(&mut samples),
        _ => out.push(Placed { at, samples }),
    }
}
