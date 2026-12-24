//! SPIKE (docs/spikes/ytmusic/audio-da-pagina.md): what the YouTube Music page appended to its audio buffer, decoded two
//! ways and compared with the file yt-dlp downloads. All of it comes by stdin and stays in memory.
//!
//! stdin: the header's length (u32, little endian), the header (JSON, `Header`), the appends one after the other, and
//! the reference file (`reference` bytes, 0 for none). stdout: one JSON object.
//!
//! - `joined`: the appends back to back through the sync's own decoder (`audio::decode_bytes`), which goes by the file's
//!   order and not by its times: right only for a stream with no hole, no repeat and no second start.
//! - `placed`: each packet where its own time says (the Cluster's and the block's, plus `timestampOffset`).
use std::io::Read;
use std::time::Instant;

use linea_sync::audio::decode_bytes;
use serde::Deserialize;
use serde_json::json;

const RATE: usize = 16_000;
/// A packet further than this from where the one before it ended starts a new run.
const GAP_S: f64 = 0.015;

#[derive(Deserialize)]
struct Header {
    appends: Vec<Append>,
    reference: usize,
}

#[derive(Deserialize)]
struct Append {
    bytes: usize,
    /// The buffer's `timestampOffset` when it was appended.
    offset_s: f64,
    /// The buffer was aborted just before: what was left of the parsing is dropped.
    #[serde(default)]
    reset: bool,
}

/// The Opus packets of appended WebM, as they come: an element may be cut anywhere by an append's end. Only leaves are waited
/// for whole: a Segment, a Cluster and a BlockGroup are walked into, whatever size they say.
#[derive(Default)]
struct Webm {
    pending: Vec<u8>,
    cluster_ms: u64,
    pre_skip: usize,
    starts: usize,
    encrypted: bool,
}

struct Packet {
    at_s: f64,
    data: Vec<u8>,
}

fn vint(b: &[u8], keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.first()?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || b.len() < len {
        return None;
    }
    let head = if keep_marker { u64::from(first) } else { u64::from(first) & (0xFF >> len) };
    Some((b[1..len].iter().fold(head, |v, &x| (v << 8) | u64::from(x)), len))
}

impl Webm {
    fn take(&mut self, bytes: &[u8], offset_s: f64) -> Vec<Packet> {
        self.pending.extend_from_slice(bytes);
        let (mut at, mut out) = (0, Vec::new());
        while let Some((id, id_len)) = vint(&self.pending[at..], true) {
            let Some((size, size_len)) = vint(&self.pending[at + id_len..], false) else { break };
            let data = at + id_len + size_len;
            if matches!(id, 0x1853_8067 | 0x1F43_B675 | 0xA0) {
                at = data;
                continue;
            }
            let end = data + size as usize;
            if end > self.pending.len() {
                break;
            }
            let body = &self.pending[data..end];
            match id {
                0x1A45_DFA3 => self.starts += 1,
                0xE7 => self.cluster_ms = body.iter().fold(0, |v, &x| (v << 8) | u64::from(x)),
                0x1654_AE6B => {
                    self.encrypted |= body.windows(2).any(|w| w == [0x50, 0x35]); // ContentEncryption
                    if let Some(head) = body.windows(8).position(|w| w == b"OpusHead") {
                        self.pre_skip = usize::from(u16::from_le_bytes([body[head + 10], body[head + 11]]));
                    }
                }
                0xA3 | 0xA1 => {
                    if let Some((_, n)) = vint(body, false) {
                        let own = i16::from_be_bytes([body[n], body[n + 1]]);
                        let at_s = (self.cluster_ms as f64 + f64::from(own)) / 1000.0 + offset_s;
                        assert_eq!(body[n + 2] & 0x06, 0, "laced");
                        out.push(Packet { at_s, data: body[n + 3..].to_vec() });
                    }
                }
                _ => {}
            }
            at = end;
        }
        self.pending.drain(..at);
        out
    }
}

/// Mono samples at 16 kHz by their time, with what was filled, and how it came.
#[derive(Default)]
struct Placed {
    pcm: Vec<f32>,
    /// (from, to) of each run without a hole, in the order it came.
    runs: Vec<(f64, f64)>,
    repeated_s: f64,
    filled: Vec<bool>,
    undecoded: usize,
}

struct Placer {
    decoder: opus::Decoder,
    /// Where the next sample goes, and the time the next packet should have.
    next: Option<(i64, f64)>,
    out: Placed,
}

impl Placer {
    fn put(&mut self, packet: &Packet, pre_skip: usize) {
        let gap = self.next.is_none_or(|(_, due)| (packet.at_s - due).abs() > GAP_S);
        if gap {
            let _ = self.decoder.reset_state();
            self.next = Some((((packet.at_s - pre_skip as f64 / 48_000.0) * RATE as f64).round() as i64, packet.at_s));
            self.out.runs.push((packet.at_s, packet.at_s));
        }
        let Some((at, due)) = self.next else { return };
        let mut frame = [0f32; 1920];
        let Ok(n) = self.decoder.decode_float(&packet.data, &mut frame, false) else {
            self.out.undecoded += 1;
            return;
        };
        for (i, &sample) in frame[..n].iter().enumerate() {
            let Ok(i) = usize::try_from(at + i as i64) else { continue };
            if i >= self.out.pcm.len() {
                self.out.pcm.resize(i + 1, 0.0);
                self.out.filled.resize(i + 1, false);
            }
            if self.out.filled[i] {
                self.out.repeated_s += 1.0 / RATE as f64;
            }
            self.out.pcm[i] = sample;
            self.out.filled[i] = true;
        }
        let due = due + n as f64 / RATE as f64;
        self.next = Some((at + n as i64, due));
        if let Some(run) = self.out.runs.last_mut() {
            run.1 = due;
        }
    }
}

/// The lag of `heard` against `reference` around `at_s`, in ms, and how alike they are there (1: the same).
fn lag(heard: &[f32], reference: &[f32], at_s: f64) -> Option<(f64, f64)> {
    let score = |window: &[f32], other: &[f32]| {
        let (mut xy, mut xx, mut yy) = (0f64, 0f64, 0f64);
        for (&x, &y) in window.iter().zip(other) {
            xy += f64::from(x * y);
            xx += f64::from(x * x);
            yy += f64::from(y * y);
        }
        if xx * yy > 0.0 { xy / (xx * yy).sqrt() } else { 0.0 }
    };
    let fewer = |s: &[f32]| s.chunks_exact(4).map(|c| c.iter().sum::<f32>() / 4.0).collect::<Vec<_>>();
    let best = |window: &[f32], around: &[f32], lags: std::ops::Range<usize>| {
        lags.filter(|l| l + window.len() <= around.len()).map(|l| (l, score(window, &around[l..l + window.len()]))).max_by(|a, b| a.1.total_cmp(&b.1))
    };
    let (from, len, side) = ((at_s * RATE as f64) as usize / 4 * 4, 3 * RATE, RATE);
    let window = heard.get(from..from + len)?;
    let left = from.checked_sub(side)?;
    let around = reference.get(left..(from + len + side).min(reference.len()))?;
    let (rough, _) = best(&fewer(window), &fewer(around), 0..2 * side / 4)?;
    let (fine, alike) = best(window, around, (rough * 4).saturating_sub(8)..rough * 4 + 9)?;
    Some(((side as f64 - fine as f64) * 1000.0 / RATE as f64, alike))
}

fn against(heard: &[f32], filled: Option<&[bool]>, reference: &[f32]) -> serde_json::Value {
    let whole = reference.len() as f64 / RATE as f64;
    let points = [0.02, 0.1, 0.25, 0.4, 0.5, 0.6, 0.75, 0.9, 0.97].map(|part| (part * whole).max(2.0));
    points
        .iter()
        .filter(|at| filled.is_none_or(|f| f.get((**at * RATE as f64) as usize..((**at + 3.0) * RATE as f64) as usize).is_some_and(|f| f.iter().all(|x| *x))))
        .filter_map(|at| lag(heard, reference, *at).map(|(ms, alike)| json!({ "atS": (at * 10.0).round() / 10.0, "lagMs": (ms * 100.0).round() / 100.0, "alike": (alike * 10_000.0).round() / 10_000.0 })))
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    std::io::stdin().lock().read_to_end(&mut input)?;
    let len = u32::from_le_bytes(input[..4].try_into()?) as usize;
    let header: Header = serde_json::from_slice(&input[4..4 + len])?;
    let mut at = 4 + len;
    let mut appends = Vec::new();
    for append in &header.appends {
        appends.push(&input[at..at + append.bytes]);
        at += append.bytes;
    }
    let reference = &input[at..at + header.reference];

    let joined: Vec<u8> = appends.concat();
    let began = Instant::now();
    let whole = decode_bytes(joined.clone());
    let joined_ms = began.elapsed().as_millis() as u64;

    let began = Instant::now();
    let (mut webm, mut placer) = (Webm::default(), Placer { decoder: opus::Decoder::new(RATE as u32, opus::Channels::Mono)?, next: None, out: Placed::default() });
    let mut spans = Vec::new();
    for (append, bytes) in header.appends.iter().zip(&appends) {
        if append.reset {
            webm.pending.clear();
        }
        let packets = webm.take(bytes, append.offset_s);
        spans.push(packets.first().zip(packets.last()).map(|(first, last)| [first.at_s, last.at_s + 0.02]));
        for packet in &packets {
            placer.put(packet, webm.pre_skip);
        }
    }
    let placed_ms = began.elapsed().as_millis() as u64;
    let placed = placer.out;
    let heard_s = placed.filled.iter().filter(|x| **x).count() as f64 / RATE as f64;

    let reference = if reference.is_empty() { None } else { Some(decode_bytes(reference.to_vec())?.0) };
    let out = json!({
        "bytes": joined.len(),
        "container": joined.get(..4).map(|b| b.iter().map(|x| format!("{x:02x}")).collect::<String>()),
        "encrypted": webm.encrypted,
        "starts": webm.starts,
        "preSkip": webm.pre_skip,
        "joined": match &whole {
            Ok(pcm) => json!({ "durationS": pcm.0.len() as f64 / RATE as f64, "decodeMs": joined_ms, "against": reference.as_ref().map(|r| against(&pcm.0, None, r)) }),
            Err(error) => json!({ "error": error.to_string() }),
        },
        "placed": {
            "endS": placed.pcm.len() as f64 / RATE as f64, "heardS": heard_s, "repeatedS": placed.repeated_s, "undecoded": placed.undecoded,
            "decodeMs": placed_ms, "runs": placed.runs, "against": reference.as_ref().map(|r| against(&placed.pcm, Some(&placed.filled), r)),
        },
        "referenceS": reference.as_ref().map(|r| r.len() as f64 / RATE as f64),
        "spans": spans,
    });
    println!("{out}");
    Ok(())
}
