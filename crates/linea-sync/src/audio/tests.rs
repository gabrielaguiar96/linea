use super::*;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn decode_fixture(name: &str) -> Pcm16k {
    decode_m4a(&fixture(name)).unwrap()
}

fn tone() -> Pcm16k {
    decode_fixture("tone-440.m4a")
}

/// Energy at `freq` over the samples (Goertzel).
fn energy_at(samples: &[f32], freq: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * freq / 16_000.0;
    let coeff = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &x in samples {
        let s0 = x + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - coeff * s1 * s2
}

fn spectrum_peak(samples: &[f32]) -> f32 {
    (300..=600)
        .map(|f| f as f32)
        .max_by(|a, b| energy_at(samples, *a).total_cmp(&energy_at(samples, *b)))
        .unwrap()
}

fn assert_tone(pcm: &Pcm16k, expected_len: usize, tolerance: usize) {
    assert!(pcm.0.len().abs_diff(expected_len) <= tolerance, "len {}", pcm.0.len());
    let peak = spectrum_peak(&pcm.0);
    assert!((peak - 440.0).abs() <= 10.0, "peak {peak}");
}

#[test]
fn decodes_aac_to_16k_mono() {
    assert_tone(&tone(), 32_000, 160);
}

#[test]
fn edit_list_trims_priming_and_padding() {
    // 2 s exactly: the edit list drops the 1024-frame priming and the padding.
    assert_tone(&decode_fixture("tone-440.m4a"), 32_000, 16);
}

#[test]
fn without_an_edit_list_the_priming_is_kept() {
    // Real YouTube format 140 has no edit list: 88 packets x 1024 frames at 44.1 kHz -> 32693 samples.
    assert_tone(&decode_fixture("tone-440-noelst.m4a"), 32_693, 8);
}

#[test]
fn decodes_48k_stereo() {
    assert_tone(&decode_fixture("tone-440-48k.m4a"), 32_000, 160);
}

#[test]
fn decodes_mono() {
    assert_tone(&decode_fixture("tone-440-mono.m4a"), 32_000, 160);
}

#[test]
fn sixteen_khz_input_passes_through() {
    let samples: Vec<f32> = (0..5000).map(|i| (i as f32 * 0.01).sin()).collect();
    assert_eq!(resample(samples.clone(), 16_000).unwrap(), samples);
}

#[test]
fn silence_is_detected_and_tone_is_not() {
    let silence = Pcm16k(vec![0.0; 16_000]);
    assert!(is_silent(&silence, 0, 1000));
    assert!(is_silent(&silence, 5000, 6000), "empty range is silent");
    assert!(is_silent(&silence, 800, 200), "inverted range is silent");
    let pcm = tone();
    assert!(!is_silent(&pcm, 200, 1800));
}

#[test]
fn silence_threshold_sits_at_minus_50_dbfs() {
    let level = |dbfs: f32| Pcm16k(vec![10f32.powf(dbfs / 20.0); 16_000]);
    assert!(!is_silent(&level(-45.0), 0, 1000));
    assert!(is_silent(&level(-55.0), 0, 1000));
}

#[test]
fn wav_slice_has_the_requested_length() {
    let pcm = tone();
    let bytes = wav_bytes(&pcm, 500, 1500);
    let reader = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
    let spec = reader.spec();
    assert_eq!((spec.channels, spec.sample_rate, spec.bits_per_sample), (1, 16_000, 16));
    assert_eq!(reader.len(), 16_000);
    let clamped = wav_bytes(&pcm, 1500, 99_000);
    let reader = hound::WavReader::new(std::io::Cursor::new(clamped)).unwrap();
    assert_eq!(reader.len() as usize, pcm.0.len() - 24_000);
}

#[test]
fn garbage_is_an_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("garbage.m4a");
    std::fs::write(&path, b"this is not audio at all, just some text bytes").unwrap();
    assert!(decode_m4a(&path).is_err());
    assert!(matches!(decode_m4a(&dir.path().join("missing.m4a")), Err(AudioError::Io(_))));
}

#[test]
fn truncated_mp4_is_an_error_not_a_panic() {
    let bytes = std::fs::read(fixture("tone-440.m4a")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for cut in [8, 40, 2000, bytes.len() / 2, bytes.len() - 100] {
        let path = dir.path().join(format!("cut-{cut}.m4a"));
        std::fs::write(&path, &bytes[..cut]).unwrap();
        match decode_m4a(&path) {
            Err(_) => {}
            Ok(pcm) => assert!(!pcm.0.is_empty(), "cut {cut}: Ok must carry samples"),
        }
    }
    let path = dir.path().join("cut-2000.m4a");
    assert!(matches!(decode_m4a(&path), Err(AudioError::Decode(_))));
}

#[test]
fn edit_past_the_end_of_the_audio_is_an_error() {
    let mut bytes = std::fs::read(fixture("tone-440.m4a")).unwrap();
    let tag = bytes.windows(4).position(|w| w == b"elst").unwrap();
    assert_eq!(bytes[tag + 4], 0, "version 0 elst");
    // media_time sits at payload offset 12 (after version/flags, count and duration).
    bytes[tag + 16..tag + 20].copy_from_slice(&10_000_000i32.to_be_bytes());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("past-end.m4a");
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(decode_m4a(&path), Err(AudioError::Decode(_))));
}

#[test]
fn a_mid_stream_format_change_is_rejected() {
    let mut first = None;
    assert!(check_stream(&mut first, 44_100, 2).is_ok());
    assert!(check_stream(&mut first, 44_100, 2).is_ok());
    assert!(matches!(check_stream(&mut first, 48_000, 2), Err(AudioError::Decode(_))));
    assert!(matches!(check_stream(&mut first, 44_100, 1), Err(AudioError::Decode(_))));
    // AAC-LC streams from format 140 never change rate or channels, so this cannot be built from a
    // real file; the comparison is what decode_m4a calls for every packet.
}

// ---- edit-list parser, on small in-memory boxes ----

fn mk(name: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut v = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(name);
    v.extend_from_slice(payload);
    v
}

fn header(version: u8, scale: u32) -> Vec<u8> {
    // mvhd/mdhd: version+flags, creation, modification, timescale, duration (version 0 layout).
    let mut v = vec![version, 0, 0, 0];
    if version == 1 {
        v.extend_from_slice(&[0; 16]);
    } else {
        v.extend_from_slice(&[0; 8]);
    }
    v.extend_from_slice(&scale.to_be_bytes());
    v.extend_from_slice(&[0; 8]);
    v
}

fn hdlr(handler: &[u8; 4]) -> Vec<u8> {
    let mut v = vec![0; 8];
    v.extend_from_slice(handler);
    v.extend_from_slice(&[0; 12]);
    mk(b"hdlr", &v)
}

fn elst_v0(duration: u32, media_time: i32) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 0, 0, 0, 0, 1];
    v.extend_from_slice(&duration.to_be_bytes());
    v.extend_from_slice(&media_time.to_be_bytes());
    v.extend_from_slice(&[0, 1, 0, 0]);
    mk(b"elst", &v)
}

fn elst_v1(duration: u64, media_time: i64) -> Vec<u8> {
    let mut v = vec![1, 0, 0, 0, 0, 0, 0, 1];
    v.extend_from_slice(&duration.to_be_bytes());
    v.extend_from_slice(&media_time.to_be_bytes());
    v.extend_from_slice(&[0, 1, 0, 0]);
    mk(b"elst", &v)
}

fn trak(handler: &[u8; 4], media_scale: u32, elst: Option<Vec<u8>>) -> Vec<u8> {
    let mut mdia = hdlr(handler);
    mdia.extend(mk(b"mdhd", &header(0, media_scale)));
    let mut body = mk(b"mdia", &mdia);
    if let Some(elst) = elst {
        body.extend(mk(b"edts", &elst));
    }
    mk(b"trak", &body)
}

fn file(movie_scale: u32, traks: &[Vec<u8>]) -> Vec<u8> {
    let mut moov = mk(b"mvhd", &header(0, movie_scale));
    for t in traks {
        moov.extend(t);
    }
    let mut f = mk(b"ftyp", b"M4A \0\0\0\0");
    f.extend(mk(b"moov", &moov));
    f
}

#[test]
fn elst_v0_uses_each_timescale() {
    let f = file(1000, &[trak(b"soun", 48_000, Some(elst_v0(2000, 1024)))]);
    assert_eq!(edit_list(&f), Some(EditTrim { skip_secs: 1024.0 / 48_000.0, keep_secs: 2.0 }));
}

#[test]
fn elst_v1_is_parsed() {
    let f = file(44_100, &[trak(b"soun", 44_100, Some(elst_v1(88_200, 1024)))]);
    assert_eq!(edit_list(&f), Some(EditTrim { skip_secs: 1024.0 / 44_100.0, keep_secs: 2.0 }));
}

#[test]
fn empty_edit_means_no_trim() {
    let f = file(1000, &[trak(b"soun", 44_100, Some(elst_v0(2000, -1)))]);
    assert_eq!(edit_list(&f), None);
}

#[test]
fn no_edit_list_means_no_trim() {
    let f = file(1000, &[trak(b"soun", 44_100, None)]);
    assert_eq!(edit_list(&f), None);
}

#[test]
fn the_audio_track_is_chosen_by_handler() {
    let video = trak(b"vide", 90_000, Some(elst_v0(5000, 3000)));
    let audio = trak(b"soun", 44_100, Some(elst_v0(2000, 1024)));
    let f = file(1000, &[video.clone(), audio]);
    assert_eq!(edit_list(&f), Some(EditTrim { skip_secs: 1024.0 / 44_100.0, keep_secs: 2.0 }));
    assert_eq!(edit_list(&file(1000, &[video])), None, "no audio track, no trim");
}

#[test]
fn enormous_largesize_never_panics() {
    for big in [u64::MAX, u64::MAX - 7, 1 << 62, 17] {
        let mut crafted = vec![0, 0, 0, 1];
        crafted.extend_from_slice(b"moov");
        crafted.extend_from_slice(&big.to_be_bytes());
        assert_eq!(edit_list(&crafted), None);
        // A malformed box right after a valid one, and inside moov.
        let mut f = file(1000, &[trak(b"soun", 44_100, Some(elst_v0(2000, 0)))]);
        f.extend_from_slice(&crafted);
        let _ = edit_list(&f);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.m4a");
        std::fs::write(&path, &crafted).unwrap();
        assert!(decode_m4a(&path).is_err());
    }
}

#[test]
fn zero_timescale_means_no_trim() {
    let f = file(0, &[trak(b"soun", 44_100, Some(elst_v0(2000, 0)))]);
    assert_eq!(edit_list(&f), None);
}
