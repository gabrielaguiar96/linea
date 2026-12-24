//! The audio of one track that has come so far, wherever each piece of it came from.

use super::coverage::Coverage;
use crate::audio::{Pcm16k, Placed};

const RATE: u64 = 16_000;
/// Two pieces this close are one: a stream that takes over from another says its time in whole ms.
const JOIN: u64 = RATE / 20;
const MINUTE: usize = 60 * RATE as usize;

/// How many seconds of audio both suppliers must have in common, with sound in them, for their times to
/// be compared: with fewer, nothing is said of them.
pub(super) const COMMON_S: usize = 10;
/// How many of them are compared at most, spread over all there are: each takes some 3 ms.
const COMPARED: u64 = 60;
/// The same audio in two formats is this near in time: AAC keeps some 20 ms of the encoder's.
const APART_MS: usize = 50;
/// How alike a second of the same audio is at least, from 0 to 1, after a lossy format each. Measured on
/// all of 15 songs, Opus against AAC: 0.74 at the lowest of 3,948 seconds. In 387 stretches of 20 s of
/// them, 200 ms apart was always told and in place was never taken for out of it.
const ALIKE: f32 = 0.7;
/// Under this (the mean square: -40 dBFS) a second is not compared: what the formats leave of it differs.
const SOUND: f32 = 1e-4;
/// Fewer seconds than this out of place, or than one in ten, are not a supplier's times: a scratch, a cut.
const OUT: usize = 2;

#[derive(Debug, Clone, Default)]
pub(super) struct Track {
    /// Zeros where nothing came.
    pub pcm: Pcm16k,
    /// Where something came, in samples.
    have: Coverage,
}

/// What comparing the page's audio with the download's says of the page's times.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Times {
    /// Not enough audio in common to tell: only these `seconds`.
    Unknown { seconds: usize },
    Same { seconds: usize },
    /// `out` of the `seconds` compared are not where the download has them; the first is at `at_s`.
    Differ { out: usize, seconds: usize, at_s: usize },
}

impl Track {
    pub fn whole(pcm: Pcm16k) -> Self {
        let have = Coverage::from_spans(&[(0, pcm.0.len() as u64)]);
        Self { pcm, have }
    }

    /// Of audio that comes again, what came first stays.
    pub fn put(&mut self, Placed { at, samples }: Placed) {
        let end = at + samples.len();
        if self.pcm.0.len() < end {
            // A minute at a time: what a `Vec` takes ahead by itself is as much as it holds.
            let room = end.next_multiple_of(MINUTE);
            if self.pcm.0.capacity() < end {
                self.pcm.0.reserve_exact(room - self.pcm.0.len());
            }
            self.pcm.0.resize(end, 0.0);
        }
        let mut from = at;
        while let Some(gap) = self.have.first_gap(from as u64, end as u64).map(|gap| gap as usize) {
            let to = self.have.next_start(gap as u64).map_or(end, |next| end.min(next as usize));
            self.pcm.0[gap..to].copy_from_slice(&samples[gap - at..to - at]);
            from = to;
        }
        let (start, end) = (at as u64, end as u64);
        let before = self.have.spans().iter().map(|&(_, e)| e).filter(|&e| e < start && start - e <= JOIN).max();
        let after = self.have.next_start(end).filter(|&next| next - end <= JOIN);
        if start < end {
            self.have.add(before.unwrap_or(start), after.unwrap_or(end));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.have.spans().is_empty()
    }

    /// Where something came, in samples.
    pub fn samples(&self) -> &[(u64, u64)] {
        self.have.spans()
    }

    /// Where something came, in whole ms of it.
    pub fn ms(&self) -> Coverage {
        let spans: Vec<(u64, u64)> = self.have.spans().iter().map(|&(s, e)| ((s * 1000).div_ceil(RATE), e * 1000 / RATE)).collect();
        Coverage::from_spans(&spans)
    }

    /// Whether what came is where `whole` has it.
    pub fn times_in(&self, whole: &Pcm16k) -> Times {
        let second = RATE as usize;
        let end = whole.0.len() as u64;
        let (mut seconds, mut out, mut at_s) = (0, 0, 0);
        let margin = APART_MS * second / 1000;
        let common: u64 = self.have.spans().iter().map(|&(s, e)| e.min(end).saturating_sub(s) / RATE).sum();
        let step = second * common.div_ceil(COMPARED).max(1) as usize;
        for at in self.have.spans().iter().flat_map(|&(s, e)| (s..e.min(end)).step_by(step)).map(|at| at as usize) {
            let Some(heard) = self.pcm.0.get(at..at + second).filter(|_| self.have.holds(at as u64, (at + second) as u64)) else { continue };
            let from = at.saturating_sub(margin);
            // Not the end of `whole`: the second may be partly past it.
            let Some(there) = whole.0.get(from..at + second + margin) else { continue };
            match likeness(&fewer(heard), &fewer(there)) {
                None => {}
                Some(alike) => {
                    seconds += 1;
                    if alike < ALIKE {
                        at_s = if out == 0 { at / second } else { at_s };
                        out += 1;
                    }
                }
            }
        }
        match (seconds, out) {
            (0..COMMON_S, _) => Times::Unknown { seconds },
            _ if out < OUT || out * 10 < seconds => Times::Same { seconds },
            _ => Times::Differ { out, seconds, at_s },
        }
    }
}

/// At 4 kHz: enough to place a second of music to a quarter of a ms.
fn fewer(samples: &[f32]) -> Vec<f32> {
    samples.as_chunks::<4>().0.iter().map(|four| four.iter().sum::<f32>() / 4.0).collect()
}

/// The best correlation of `heard` with any stretch of `there` as long as it; `None` when `heard` has
/// too little sound.
fn likeness(heard: &[f32], there: &[f32]) -> Option<f32> {
    let energy = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>();
    let own = energy(heard);
    if own / (heard.len().max(1) as f32) < SOUND {
        return None;
    }
    let best = there.windows(heard.len()).map(|stretch| {
        let both: f32 = heard.iter().zip(stretch).map(|(x, y)| x * y).sum();
        both / (own * energy(stretch)).sqrt().max(f32::MIN_POSITIVE)
    });
    Some(best.fold(0.0, f32::max))
}
