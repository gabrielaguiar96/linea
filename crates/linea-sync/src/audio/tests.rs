use super::*;
use std::path::Path;

fn tone() -> Pcm16k {
    decode_m4a(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone-440.m4a"))).unwrap()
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

#[test]
fn decodes_aac_to_16k_mono() {
    let pcm = tone();
    assert!(pcm.0.len().abs_diff(32_000) <= 160, "len {}", pcm.0.len());
    let peak = (300..=600)
        .map(|f| f as f32)
        .max_by(|a, b| energy_at(&pcm.0, *a).total_cmp(&energy_at(&pcm.0, *b)))
        .unwrap();
    assert!((peak - 440.0).abs() <= 10.0, "peak {peak}");
}

#[test]
fn silence_is_detected_and_tone_is_not() {
    let silence = Pcm16k(vec![0.0; 16_000]);
    assert!(is_silent(&silence, 0, 1000));
    assert!(is_silent(&silence, 5000, 6000), "empty range is silent");
    let pcm = tone();
    assert!(!is_silent(&pcm, 200, 1800));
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
    let path = std::env::temp_dir().join("linea-sync-garbage.m4a");
    std::fs::write(&path, b"this is not audio at all, just some text bytes").unwrap();
    assert!(decode_m4a(&path).is_err());
    assert!(matches!(decode_m4a(Path::new("/nonexistent/x.m4a")), Err(AudioError::Io(_))));
}
