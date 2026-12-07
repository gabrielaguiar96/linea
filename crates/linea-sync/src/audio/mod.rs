//! Decodes downloaded AAC (MP4/M4A) audio to 16 kHz mono PCM and cuts it into WAV slices.

use std::path::Path;

use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[cfg(test)]
mod tests;

const TARGET_RATE: u32 = 16_000;
const SILENCE_DBFS: f32 = -50.0;
const RESAMPLE_CHUNK: usize = 1024;

/// Mono samples in [-1, 1] at 16 kHz.
#[derive(Debug, Clone, PartialEq)]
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

/// Decodes an AAC-LC M4A file of any sample rate and channel count to 16 kHz mono.
pub fn decode_m4a(path: &Path) -> Result<Pcm16k, AudioError> {
    let bytes = std::fs::read(path)?;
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

    let mut rate = track.codec_params.sample_rate;
    let mut mono: Vec<f32> = Vec::new();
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
        let decoded = decoder.decode(&packet).map_err(decode_err)?;
        let spec = *decoded.spec();
        rate = Some(spec.rate);
        let channels = spec.channels.count().max(1);
        let sb = buf.get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        sb.copy_interleaved_ref(decoded);
        mono.extend(sb.samples().chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
    }
    let rate = rate.ok_or_else(|| decode_err("unknown sample rate"))?;
    if mono.is_empty() {
        return Err(decode_err("no audio samples"));
    }
    if let Some(trim) = trim {
        // Drop the encoder priming and padding that the MP4 edit list excludes.
        let keep = (trim.keep_secs * rate as f64).round() as usize;
        let start = trim.skip_frames.min(mono.len());
        mono = mono[start..(start + keep).min(mono.len())].to_vec();
    }
    resample(mono, rate).map(Pcm16k)
}

/// First edit of the MP4 edit list: audio frames to skip and seconds to keep.
struct EditTrim {
    skip_frames: usize,
    keep_secs: f64,
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// Payload of the first box named `name` among the boxes laid out back to back in `b`.
fn find_box<'a>(b: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0;
    while at + 8 <= b.len() {
        let size = be32(b, at)? as usize;
        let (header, size) = match size {
            0 => (8, b.len() - at),
            1 => (16, be64(b, at + 8)? as usize),
            n => (8, n),
        };
        if size < header || at + size > b.len() {
            return None;
        }
        if &b[at + 4..at + 8] == name {
            return Some(&b[at + header..at + size]);
        }
        at += size;
    }
    None
}

/// Reads `moov/mvhd` (movie timescale) and `moov/trak/edts/elst` (first edit). Absent or odd lists mean no trim.
fn edit_list(file: &[u8]) -> Option<EditTrim> {
    let moov = find_box(file, b"moov")?;
    let mvhd = find_box(moov, b"mvhd")?;
    let timescale = if *mvhd.first()? == 1 { be32(mvhd, 20)? } else { be32(mvhd, 12)? };
    let trak = find_box(moov, b"trak")?;
    let elst = find_box(find_box(trak, b"edts")?, b"elst")?;
    if be32(elst, 4)? == 0 {
        return None;
    }
    let (duration, media_time) = if *elst.first()? == 1 {
        (be64(elst, 8)?, be64(elst, 16)? as i64)
    } else {
        (be32(elst, 8)? as u64, be32(elst, 12)? as i32 as i64)
    };
    if media_time < 0 || timescale == 0 || duration == 0 {
        return None;
    }
    Some(EditTrim { skip_frames: media_time as usize, keep_secs: duration as f64 / timescale as f64 })
}

fn resample(mono: Vec<f32>, rate: u32) -> Result<Vec<f32>, AudioError> {
    if rate == TARGET_RATE {
        return Ok(mono);
    }
    let err = |e: &dyn std::fmt::Display| AudioError::Resample(e.to_string());
    let mut rs = FftFixedIn::<f32>::new(rate as usize, TARGET_RATE as usize, RESAMPLE_CHUNK, 2, 1)
        .map_err(|e| err(&e))?;
    let expected = (mono.len() as u64 * TARGET_RATE as u64 / rate as u64) as usize;
    let mut out: Vec<f32> = Vec::with_capacity(expected + RESAMPLE_CHUNK);
    for chunk in mono.chunks(RESAMPLE_CHUNK) {
        let produced = if chunk.len() == RESAMPLE_CHUNK {
            rs.process(&[chunk], None)
        } else {
            rs.process_partial(Some(&[chunk]), None)
        };
        out.extend(produced.map_err(|e| err(&e))?[0].iter());
    }
    // Flush the filter tail, then drop the filter delay at the head.
    out.extend(rs.process_partial(None::<&[&[f32]]>, None).map_err(|e| err(&e))?[0].iter());
    let delay = rs.output_delay().min(out.len());
    out.drain(..delay);
    out.truncate(expected);
    Ok(out)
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
    let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
    20.0 * rms.max(f32::MIN_POSITIVE).log10() < SILENCE_DBFS
}
