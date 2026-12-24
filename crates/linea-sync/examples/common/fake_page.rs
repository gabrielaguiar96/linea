//! A page that plays made-up audio: a [`PageAudio`] that gives the pieces it was told to, when it was
//! told to, cut as the YouTube Music page cuts them (WebM/Opus, 20 ms packets, a cluster every 10 s, the
//! start of the stream apart).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, Notify};

use super::page::{PageAudio, PagePart, PARTS, PART_BYTES};

const FRAME_MS: u64 = 20;
const FRAME: usize = 320;

/// A WebM/Opus stream: its start and its clusters, each with the ms it begins at.
#[derive(Clone)]
pub struct Webm {
    pub start: Vec<u8>,
    pub clusters: Vec<(u64, Vec<u8>)>,
}

/// An EBML element: its id, its size in 8 bytes and `data`.
pub fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
    let mut size = (data.len() as u64).to_be_bytes();
    size[0] = 1;
    [id, &size, data].concat()
}

impl Webm {
    /// `pcm` (16 kHz mono) encoded, in clusters of `cluster_ms`.
    pub fn encode(pcm: &[f32], cluster_ms: u64) -> Self {
        let mut encoder = opus::Encoder::new(16_000, opus::Channels::Mono, opus::Application::Audio).expect("an Opus encoder");
        encoder.set_bitrate(opus::Bitrate::Bits(64_000)).expect("a bitrate");
        let mut frame = [0f32; FRAME];
        let packets: Vec<Vec<u8>> = pcm
            .chunks(FRAME)
            .map(|chunk| {
                frame.fill(0.0);
                frame[..chunk.len()].copy_from_slice(chunk);
                encoder.encode_vec_float(&frame, 4_000).expect("a packet")
            })
            .collect();
        Self { start: Self::start(Some((packets.len() as u64 * FRAME_MS) as f64)), clusters: Self::clusters(&packets, cluster_ms) }
    }

    pub fn start(duration_ms: Option<f64>) -> Vec<u8> {
        // Pre-skip 312, as YouTube's.
        let head = b"OpusHead\x01\x01\x38\x01\x80\xBB\x00\x00\x00\x00\x00";
        let entry = [element(&[0xD7], &[1]), element(&[0x86], b"A_OPUS"), element(&[0x63, 0xA2], head)].concat();
        let duration = duration_ms.map(|d| element(&[0x44, 0x89], &d.to_be_bytes())).unwrap_or_default();
        let info = [element(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()), duration].concat();
        [
            element(&[0x1A, 0x45, 0xDF, 0xA3], &element(&[0x42, 0x82], b"webm")),
            vec![0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], // of unknown size
            element(&[0x15, 0x49, 0xA9, 0x66], &info),
            element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &entry)),
        ]
        .concat()
    }

    fn clusters(packets: &[Vec<u8>], cluster_ms: u64) -> Vec<(u64, Vec<u8>)> {
        let each = (cluster_ms / FRAME_MS) as usize;
        packets
            .chunks(each)
            .enumerate()
            .map(|(n, packets)| {
                let from = n as u64 * cluster_ms;
                let mut body = element(&[0xE7], &from.to_be_bytes());
                for (i, packet) in packets.iter().enumerate() {
                    let own = (i as u64 * FRAME_MS) as i16;
                    body.extend(element(&[0xA3], &[&[0x81][..], &own.to_be_bytes(), &[0x80], packet].concat()));
                }
                (from, element(&[0x1F, 0x43, 0xB6, 0x75], &body))
            })
            .collect()
    }

    pub fn file(&self) -> Vec<u8> {
        std::iter::once(&self.start).chain(self.clusters.iter().map(|(_, c)| c)).flatten().copied().collect()
    }

    /// The clusters that begin in `[from_ms, to_ms)`.
    pub fn between(&self, from_ms: u64, to_ms: u64) -> Vec<u8> {
        self.clusters.iter().filter(|(at, _)| (from_ms..to_ms).contains(at)).flat_map(|(_, c)| c).copied().collect()
    }
}

/// One thing the page does, `after` the one before it.
#[derive(Clone)]
pub struct Step {
    pub after: Duration,
    pub part: PagePart,
}

/// The page: what it does once it is listened to, and whether it then stays open or closes.
pub struct FakePage {
    pub video_id: String,
    pub steps: Vec<Step>,
    pub stays_open: bool,
    /// How many times it was listened to.
    pub listened: Mutex<usize>,
    /// The session stopped listening.
    pub left: Arc<Notify>,
}

impl FakePage {
    pub fn new(video_id: &str, steps: Vec<Step>, stays_open: bool) -> Self {
        Self { video_id: video_id.into(), steps, stays_open, listened: Mutex::new(0), left: Arc::default() }
    }

    /// `webm` as a page loads it: at each `(s, loaded)` of `pace`, in seconds since it was listened to,
    /// the clusters up to `loaded` seconds of the song are there.
    pub fn paced(video_id: &str, webm: &Webm, pace: &[(f64, f64)]) -> Self {
        let mut steps = part(video_id, 1, &webm.start, 0.0);
        let (mut at, mut have) = (0.0, 0);
        for &(when, loaded) in pace {
            let to = (loaded * 1000.0) as u64;
            steps.extend(part(video_id, 1, &webm.between(have, to), (when - at).max(0.0)));
            (at, have) = (when, to);
        }
        Self::new(video_id, steps, true)
    }
}

/// `bytes` of the stream `stream` of `video_id`, `after` seconds, in pieces of at most [`PART_BYTES`].
pub fn part(video_id: &str, stream: u32, bytes: &[u8], after: f64) -> Vec<Step> {
    let piece = |(n, bytes): (usize, &[u8])| Step {
        after: Duration::from_secs_f64(if n == 0 { after } else { 0.0 }),
        part: PagePart { stream, video_id: video_id.into(), ad: false, offset_ms: 0.0, restart: false, bytes: bytes.to_vec() },
    };
    bytes.chunks(PART_BYTES).enumerate().map(piece).collect()
}

impl PageAudio for FakePage {
    fn listen(&self, video_id: &str) -> Option<mpsc::Receiver<PagePart>> {
        if video_id != self.video_id {
            return None;
        }
        *self.listened.lock().expect("the count") += 1;
        let (tx, rx) = mpsc::channel(PARTS);
        let (steps, stays_open, left) = (self.steps.clone(), self.stays_open, self.left.clone());
        tokio::spawn(async move {
            let give = async {
                for step in steps {
                    // Even an empty sleep waits for the clock.
                    if !step.after.is_zero() {
                        tokio::time::sleep(step.after).await;
                    }
                    if tx.send(step.part).await.is_err() {
                        return;
                    }
                }
                if stays_open {
                    tx.closed().await;
                }
            };
            tokio::select! {
                () = give => {}
                () = tx.closed() => {}
            }
            if tx.is_closed() {
                left.notify_one();
            }
        });
        Some(rx)
    }
}
