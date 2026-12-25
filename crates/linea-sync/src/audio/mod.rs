//! Decodes downloaded audio to 16 kHz mono PCM and cuts it into WAV slices. YouTube format 251 is
//! Opus in WebM (what browsers play, and what the spike measured); format 140 is AAC in MP4/M4A.

use std::path::Path;

use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

mod placed;
#[cfg(test)]
mod tests;
mod webm;

pub use placed::{Placed, PlacedAudio};

const TARGET_RATE: u32 = 16_000;
/// Opus always decodes at 48 kHz.
const OPUS_RATE: u32 = 48_000;
/// The longest Opus packet: 120 ms at 48 kHz.
const OPUS_MAX_FRAME: usize = 5_760;
/// More Opus packets than this that do not decode make the file broken (10 packets are 200 ms of
/// a YouTube stream, which uses 20 ms packets).
const MAX_CONCEALED: usize = 10;
const SILENCE_DBFS: f32 = -50.0;
const RESAMPLE_CHUNK: usize = 1024;
/// The sample rates AAC has.
const AAC_RATES: std::ops::RangeInclusive<u32> = 7_350..=96_000;
/// The level of a track is measured over frames this long.
pub(crate) const FRAME_MS: usize = 50;
/// This far below the track's loud parts (the level a tenth of it is over) the sound almost
/// vanishes: what is left is an echo or a room, not a song.
const QUIET_DB: f32 = 20.0;
/// Shorter quiet stretches are part of any song.
const QUIET_MIN_MS: usize = 2_000;

/// Mono samples in [-1, 1] at 16 kHz.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pcm16k(pub Vec<f32>);

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("cannot read audio file: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot decode audio: {0}")]
    Decode(String),
    #[error("cannot resample audio: {0}")]
    Resample(String),
}

fn decode_err(e: impl std::fmt::Display) -> AudioError {
    AudioError::Decode(e.to_string())
}

/// The containers `decode` reads, told apart by their first bytes, not the file name.
#[derive(Debug, PartialEq)]
enum Container {
    WebM,
    Mp4,
}

fn container(bytes: &[u8]) -> Option<Container> {
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some(Container::WebM) // the EBML header
    } else if bytes.get(4..8) == Some(b"ftyp") {
        Some(Container::Mp4)
    } else {
        None
    }
}

/// Decodes a downloaded file to 16 kHz mono: Opus in WebM (format 251) or AAC in MP4/M4A (format
/// 140). Anything else, or a file that does not decode, is a typed error.
pub fn decode(path: &Path) -> Result<Pcm16k, AudioError> {
    let bytes = std::fs::read(path)?;
    match container(&bytes) {
        Some(Container::WebM) => decode_webm(bytes),
        Some(Container::Mp4) => decode_mp4(bytes),
        None => Err(decode_err("neither WebM nor MP4")),
    }
}

/// The pre-skip of an Opus stream (samples at 48 kHz to drop at the start), from its `OpusHead`.
fn opus_pre_skip(head: &[u8]) -> Result<usize, AudioError> {
    match head.get(..12) {
        Some(h) if h.starts_with(b"OpusHead") => Ok(u16::from_le_bytes([h[10], h[11]]) as usize),
        _ => Err(decode_err("no OpusHead")),
    }
}

/// Opus in WebM (YouTube format 251) to 16 kHz mono. libopus decodes every packet straight to
/// mono; the encoder pre-skip from `OpusHead` is dropped, as ffmpeg does.
fn decode_webm(bytes: Vec<u8>) -> Result<Pcm16k, AudioError> {
    let track = webm::opus_track(&bytes).map_err(decode_err)?;
    let mut to_16k = To16k::new(OPUS_RATE)?;
    let mut pcm = Vec::new();
    opus_mono(opus_pre_skip(track.head)?, &track.packets, |mono| to_16k.push(mono, &mut pcm))?;
    to_16k.finish(&mut pcm)?;
    Ok(Pcm16k(pcm))
}

/// The packets of an Opus stream decoded to 48 kHz mono and given to `sink`, without the first
/// `pre_skip` samples. A stream with no packet that decodes is an error, as in [`OpusMono`].
fn opus_mono(pre_skip: usize, packets: &[&[u8]], mut sink: impl FnMut(&[f32]) -> Result<(), AudioError>) -> Result<(), AudioError> {
    let mut opus = OpusMono::new()?;
    let (mut skip, mut any) = (pre_skip, false);
    for &packet in packets {
        let mono = opus.decode(packet)?;
        let from = skip.min(mono.len());
        skip -= from;
        any |= from < mono.len();
        sink(&mono[from..])?;
    }
    if opus.last.is_none() {
        return Err(decode_err("no Opus packet decodes"));
    }
    any.then_some(()).ok_or_else(|| decode_err("no audio samples"))
}

/// An Opus stream decoded packet by packet to 48 kHz mono.
///
/// A packet that does not decode is concealed (libopus packet-loss concealment) for its own length:
/// the length its TOC byte states, else the last decoded packet's, else 20 ms. So the audio after
/// it stays in place. More than `MAX_CONCEALED` such packets is `AudioError::Decode`: the stream is
/// broken, not a few packets.
struct OpusMono {
    decoder: opus::Decoder,
    frame: Vec<f32>,
    concealed: usize,
    /// The length of the last packet that decoded.
    last: Option<usize>,
}

impl OpusMono {
    fn new() -> Result<Self, AudioError> {
        let decoder = opus::Decoder::new(OPUS_RATE, opus::Channels::Mono).map_err(decode_err)?;
        Ok(Self { decoder, frame: vec![0f32; OPUS_MAX_FRAME], concealed: 0, last: None })
    }

    /// The next packet does not follow the last one.
    fn restart(&mut self) -> Result<(), AudioError> {
        self.decoder.reset_state().map_err(decode_err)
    }

    fn decode(&mut self, packet: &[u8]) -> Result<&[f32], AudioError> {
        // An empty input would ask libopus to conceal a whole `frame` (120 ms): it is a lost packet.
        let result = match packet {
            [] => Err("empty packet".to_string()),
            _ => self.decoder.decode_float(packet, &mut self.frame, false).map_err(|e| e.to_string()),
        };
        let decoded = match result {
            Ok(n) => {
                self.last = Some(n);
                n
            }
            Err(error) => {
                self.concealed += 1;
                if self.concealed > MAX_CONCEALED {
                    return Err(decode_err(format!("more than {MAX_CONCEALED} Opus packets do not decode: {error}")));
                }
                let own = opus::packet::get_nb_samples(packet, OPUS_RATE).ok().filter(|&n| n > 0);
                let n = own.or(self.last).unwrap_or(OPUS_RATE as usize / 50).min(OPUS_MAX_FRAME);
                self.decoder.decode_float(&[], &mut self.frame[..n], false).map_err(decode_err)?
            }
        };
        Ok(&self.frame[..decoded.min(self.frame.len())])
    }
}

/// Decodes an AAC-LC M4A file of any sample rate and channel count to 16 kHz mono.
///
/// Trimming rule: when the audio track carries an MP4 edit list (`elst`), the encoder priming and
/// padding it excludes are dropped. When there is no edit list, nothing is trimmed and the decoded
/// priming (about 1024 frames, a few tens of ms) stays at the head. Real YouTube format 140 files have no
/// edit list (ffmpeg keeps the priming of such files too).
/// Recoverable per-packet decode errors skip the packet; anything else is a typed error.
fn decode_mp4(bytes: Vec<u8>) -> Result<Pcm16k, AudioError> {
    let trim = edit_list(&bytes);
    let stream = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("m4a");
    let mut format = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(decode_err)?
        .format;
    let track = format.default_track().ok_or_else(|| decode_err("no audio track"))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(decode_err)?;

    let mut stream: Option<(u32, usize)> = None;
    let mut kept: Option<Kept> = None;
    let mut pcm = Vec::new();
    let mut buf: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(decode_err(e)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(e) => return Err(decode_err(e)),
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        check_stream(&mut stream, spec.rate, channels)?;
        let frames = decoded.capacity();
        if buf.as_ref().is_none_or(|b| b.capacity() < frames * channels) {
            buf = Some(SampleBuffer::<f32>::new(frames as u64, spec));
        }
        if let Some(sb) = buf.as_mut() {
            sb.copy_interleaved_ref(decoded);
            let mono: Vec<f32> = sb.samples().chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect();
            let kept = match kept.as_mut() {
                Some(kept) => kept,
                None => kept.insert(Kept::new(spec.rate, trim.as_ref())?),
            };
            kept.push(&mono, &mut pcm)?;
        }
    }
    if let Some(kept) = kept.as_mut() {
        kept.finish(&mut pcm)?;
    }
    if pcm.is_empty() {
        return Err(decode_err("no audio samples"));
    }
    Ok(Pcm16k(pcm))
}

/// What the edit list keeps of a stream, brought to 16 kHz as it is decoded: its whole length is in memory only at 16 kHz.
struct Kept {
    /// Frames still to drop, and then still to keep.
    skip: usize,
    keep: usize,
    /// `None` for a stream already at 16 kHz.
    to_16k: Option<To16k>,
}

impl Kept {
    fn new(rate: u32, trim: Option<&EditTrim>) -> Result<Self, AudioError> {
        if !AAC_RATES.contains(&rate) {
            return Err(decode_err(format!("a stream of {rate} Hz")));
        }
        let frames = |secs: f64| (secs * f64::from(rate)).round() as usize;
        let (skip, keep) = trim.map_or((0, usize::MAX), |trim| (frames(trim.skip_secs), frames(trim.keep_secs)));
        Ok(Self { skip, keep, to_16k: (rate != TARGET_RATE).then(|| To16k::new(rate)).transpose()? })
    }

    fn push(&mut self, mono: &[f32], out: &mut Vec<f32>) -> Result<(), AudioError> {
        let dropped = self.skip.min(mono.len());
        self.skip -= dropped;
        let mono = &mono[dropped..];
        let mono = &mono[..self.keep.min(mono.len())];
        self.keep -= mono.len();
        match self.to_16k.as_mut() {
            Some(to_16k) => to_16k.push(mono, out)?,
            None => out.extend_from_slice(mono),
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), AudioError> {
        self.to_16k.as_mut().map_or(Ok(()), |to_16k| to_16k.finish(out))
    }
}

/// Remembers the first packet's (rate, channels) and rejects any later packet that differs.
/// Format 140 never changes mid-stream; failing loudly beats mixing rates.
fn check_stream(first: &mut Option<(u32, usize)>, rate: u32, channels: usize) -> Result<(), AudioError> {
    match *first {
        None => {
            *first = Some((rate, channels));
            Ok(())
        }
        Some(seen) if seen == (rate, channels) => Ok(()),
        Some((r, c)) => Err(decode_err(format!(
            "stream changed from {r} Hz/{c} ch to {rate} Hz/{channels} ch"
        ))),
    }
}

/// First edit of the audio track's MP4 edit list, in seconds.
#[derive(Debug, PartialEq)]
struct EditTrim {
    skip_secs: f64,
    keep_secs: f64,
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The boxes laid out back to back in `b`, as (type, payload). A malformed box ends the list.
fn children(b: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while b.len() - at >= 8 {
        let Some(size32) = be32(b, at) else { break };
        let (header, size) = match size32 {
            0 => (8, b.len() - at),
            1 => match be64(b, at + 8).and_then(|s| usize::try_from(s).ok()) {
                Some(s) => (16, s),
                None => break,
            },
            n => (8, n as usize),
        };
        if size < header || size > b.len() - at {
            break;
        }
        out.push((&b[at + 4..at + 8], &b[at + header..at + size]));
        at += size;
    }
    out
}

/// Payload of the first box named `name` among the boxes in `b`.
fn find_box<'a>(b: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    children(b).into_iter().find(|(t, _)| *t == &name[..]).map(|(_, p)| p)
}

/// Timescale of an `mvhd` or `mdhd` payload (the field sits at the same place in both).
fn timescale(header: &[u8]) -> Option<u32> {
    let at = if *header.first()? == 1 { 20 } else { 12 };
    be32(header, at).filter(|&t| t != 0)
}

fn is_audio_track(trak: &[u8]) -> bool {
    find_box(trak, b"mdia")
        .and_then(|mdia| find_box(mdia, b"hdlr"))
        .and_then(|hdlr| hdlr.get(8..12))
        .is_some_and(|handler| handler == b"soun")
}

/// Reads the first edit of the audio track (`trak` whose `hdlr` is `soun`): `elst` for the edit and the
/// `mvhd`/`mdhd` timescales. No edit list, an empty edit or any malformed box means no trim.
fn edit_list(file: &[u8]) -> Option<EditTrim> {
    let moov = find_box(file, b"moov")?;
    let movie_scale = timescale(find_box(moov, b"mvhd")?)?;
    let trak = children(moov)
        .into_iter()
        .filter(|(t, _)| *t == &b"trak"[..])
        .map(|(_, p)| p)
        .find(|trak| is_audio_track(trak))?;
    let media_scale = timescale(find_box(find_box(trak, b"mdia")?, b"mdhd")?)?;
    let elst = find_box(find_box(trak, b"edts")?, b"elst")?;
    if be32(elst, 4)? == 0 {
        return None;
    }
    let (duration, media_time) = if *elst.first()? == 1 {
        (be64(elst, 8)?, be64(elst, 16)? as i64)
    } else {
        (be32(elst, 8)? as u64, be32(elst, 12)? as i32 as i64)
    };
    if media_time < 0 || duration == 0 {
        return None;
    }
    Some(EditTrim { skip_secs: media_time as f64 / media_scale as f64, keep_secs: duration as f64 / movie_scale as f64 })
}

/// Mono audio of one rate brought to 16 kHz as it comes: the same samples however it was cut. After
/// [`To16k::finish`] it begins another audio, as new.
struct To16k {
    resampler: FftFixedIn<f32>,
    rate: u32,
    /// Less than one `RESAMPLE_CHUNK`, waiting for the rest of it.
    pending: Vec<f32>,
    /// The filter's delay still to drop from the head of the output.
    delay: usize,
    taken: u64,
    given: u64,
}

fn resample_err(e: impl std::fmt::Display) -> AudioError {
    AudioError::Resample(e.to_string())
}

impl To16k {
    fn new(rate: u32) -> Result<Self, AudioError> {
        let resampler = FftFixedIn::<f32>::new(rate as usize, TARGET_RATE as usize, RESAMPLE_CHUNK, 2, 1).map_err(resample_err)?;
        let delay = resampler.output_delay();
        Ok(Self { resampler, rate, pending: Vec::with_capacity(RESAMPLE_CHUNK), delay, taken: 0, given: 0 })
    }

    fn give(&mut self, produced: &[Vec<f32>], out: &mut Vec<f32>) {
        let samples = produced.first().map(Vec::as_slice).unwrap_or_default();
        let late = self.delay.min(samples.len());
        self.delay -= late;
        self.given += (samples.len() - late) as u64;
        out.extend_from_slice(&samples[late..]);
    }

    /// What `mono` completes is added to `out`; the last few ms wait for what comes next.
    fn push(&mut self, mut mono: &[f32], out: &mut Vec<f32>) -> Result<(), AudioError> {
        self.taken += mono.len() as u64;
        while !mono.is_empty() {
            let (now, later) = mono.split_at(mono.len().min(RESAMPLE_CHUNK - self.pending.len()));
            self.pending.extend_from_slice(now);
            mono = later;
            if self.pending.len() == RESAMPLE_CHUNK {
                let produced = self.resampler.process(&[&self.pending], None).map_err(resample_err)?;
                self.pending.clear();
                self.give(&produced, out);
            }
        }
        Ok(())
    }

    /// The end of the audio: what still waited, and the filter's tail.
    fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), AudioError> {
        if !self.pending.is_empty() {
            let produced = self.resampler.process_partial(Some(&[&self.pending]), None).map_err(resample_err)?;
            self.give(&produced, out);
        }
        let produced = self.resampler.process_partial(None::<&[&[f32]]>, None).map_err(resample_err)?;
        self.give(&produced, out);
        let extra = self.given.saturating_sub(self.taken * u64::from(TARGET_RATE) / u64::from(self.rate));
        out.truncate(out.len().saturating_sub(extra as usize));
        self.resampler.reset();
        self.pending.clear();
        (self.delay, self.taken, self.given) = (self.resampler.output_delay(), 0, 0);
        Ok(())
    }
}

fn slice(pcm: &Pcm16k, start_ms: u64, end_ms: u64) -> &[f32] {
    let to_idx = |ms: u64| ((ms.saturating_mul(TARGET_RATE as u64) / 1000) as usize).min(pcm.0.len());
    let (s, e) = (to_idx(start_ms), to_idx(end_ms));
    if s >= e {
        &[]
    } else {
        &pcm.0[s..e]
    }
}

/// 16-bit PCM mono 16 kHz WAV of `[start_ms, end_ms)`, clamped to the buffer.
pub fn wav_bytes(pcm: &Pcm16k, start_ms: u64, end_ms: u64) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        // Writing to a Vec cannot fail; an error here would only yield an empty WAV.
        let Ok(mut writer) = hound::WavWriter::new(&mut cursor, spec) else {
            return Vec::new();
        };
        for &x in slice(pcm, start_ms, end_ms) {
            let _ = writer.write_sample((x.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
        }
        let _ = writer.finalize();
    }
    cursor.into_inner()
}

/// True when the range's RMS is below -50 dBFS. An empty range counts as silent.
pub fn is_silent(pcm: &Pcm16k, start_ms: u64, end_ms: u64) -> bool {
    let s = slice(pcm, start_ms, end_ms);
    if s.is_empty() {
        return true;
    }
    level_db(s) < SILENCE_DBFS
}

/// The RMS of `samples`, in dBFS.
fn level_db(samples: &[f32]) -> f32 {
    let rms = (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
    20.0 * rms.max(f32::MIN_POSITIVE).log10()
}

/// The level of each 50 ms of a track, in hundredths of a dBFS; `None` where its audio did not all come.
pub type Levels = Vec<Option<i16>>;

/// Puts in `levels` the ones of `pcm`, whose audio is in `have` (ranges of samples), that it does not have.
pub fn add_levels(levels: &mut Levels, pcm: &Pcm16k, have: &[(u64, u64)]) {
    const FRAME: usize = FRAME_MS * TARGET_RATE as usize / 1000;
    let there = |start: usize| have.iter().any(|&(s, e)| s <= start as u64 && (start + FRAME) as u64 <= e);
    let frames = pcm.0.as_chunks::<FRAME>().0;
    levels.resize(levels.len().max(frames.len()), None);
    for (n, (level, frame)) in levels.iter_mut().zip(frames).enumerate() {
        if level.is_none() && there(n * FRAME) {
            *level = Some((level_db(frame) * 100.0).round().max(-32_000.0) as i16);
        }
    }
}

/// The stretches `[start, end)`, in ms, where the sound almost vanishes for 2 s or more, against
/// the level of the track itself, and then returns: the end of the track is not one, and neither is the
/// end of the audio there is. With part of the audio, the level is that part's, and only what is in it is
/// quiet.
pub fn quiet_spans(levels: &[Option<i16>]) -> Vec<(u64, u64)> {
    let mut sorted: Vec<i16> = levels.iter().copied().flatten().collect();
    sorted.sort_unstable();
    let Some(&loud) = sorted.get(sorted.len() * 9 / 10) else { return Vec::new() };
    let quiet = |level: Option<i16>| level.map(|level| i32::from(level) < i32::from(loud) - (QUIET_DB * 100.0) as i32);
    let mut at = 0;
    levels
        .chunk_by(|&a, &b| quiet(a) == quiet(b))
        .filter_map(|frames| {
            let start = at;
            at += frames.len();
            let returns = levels.get(at).copied().flatten().is_some();
            (quiet(frames[0]) == Some(true) && returns).then_some((start * FRAME_MS, at * FRAME_MS))
        })
        .filter(|&(start, end)| end - start >= QUIET_MIN_MS)
        .map(|(start, end)| (start as u64, end as u64))
        .collect()
}
