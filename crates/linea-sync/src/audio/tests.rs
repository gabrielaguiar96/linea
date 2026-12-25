use super::*;
use crate::fakes::fake_page::{element, Webm};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn decode_fixture(name: &str) -> Pcm16k {
    decode(&fixture(name)).unwrap()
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
    assert_eq!(kept(16_000, None, &[&samples]).unwrap(), samples);
}

/// What is kept of a stream decoded in `pieces`.
fn kept(rate: u32, trim: Option<EditTrim>, pieces: &[&[f32]]) -> Result<Vec<f32>, AudioError> {
    let (mut kept, mut out) = (Kept::new(rate, trim.as_ref())?, Vec::new());
    for piece in pieces {
        kept.push(piece, &mut out)?;
    }
    kept.finish(&mut out)?;
    Ok(out)
}

#[test]
fn an_edit_list_cuts_the_same_however_the_stream_is_decoded() {
    let samples: Vec<f32> = (0..16_000).map(|i| i as f32).collect();
    let trim = || Some(EditTrim { skip_secs: 0.25, keep_secs: 0.5 });
    let pieces: Vec<&[f32]> = samples.chunks(1024).collect();
    assert_eq!(kept(16_000, trim(), &pieces).unwrap(), samples[4_000..12_000]);
    let samples: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin()).collect();
    let pieces: Vec<&[f32]> = samples.chunks(1024).collect();
    let whole = kept(48_000, None, &[&samples[12_000..36_000]]).unwrap();
    assert_eq!(whole.len(), 8_000);
    assert_eq!(kept(48_000, trim(), &pieces).unwrap(), whole);
}

#[test]
fn a_rate_no_aac_has_is_an_error_not_a_panic() {
    for rate in [0, 1, 7_000, 1_000_000, u32::MAX] {
        assert!(matches!(kept(rate, None, &[&[0.0; 64]]), Err(AudioError::Decode(_))), "{rate}");
    }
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
fn quiet_spans_are_where_the_sound_almost_vanishes_against_the_track_itself() {
    // (seconds, dBFS): the same track at two volumes.
    for volume in [0.0, -25.0] {
        let track = [(10.0, -10.0), (3.0, -33.0), (5.0, -9.0), (1.5, -60.0), (6.0, -25.0), (2.0, -80.0), (4.0, -10.0), (3.0, -80.0)];
        let pcm = Pcm16k(track.iter().flat_map(|&(s, db)| vec![10f32.powf((db + volume) / 20.0); (s * 16_000.0) as usize]).collect());
        // 1.5 s is too short, 16 dB below is a soft verse, and the sound does not return from the
        // last one.
        assert_eq!(quiet_in(&pcm), vec![(10_000, 13_000), (25_500, 27_500)]);
    }
    assert_eq!(quiet_in(&Pcm16k(vec![0.0; 160_000])), vec![]);
    assert_eq!(quiet_in(&Pcm16k(Vec::new())), vec![]);
}

fn quiet_in(pcm: &Pcm16k) -> Vec<(u64, u64)> {
    let mut levels = Levels::new();
    add_levels(&mut levels, pcm, &[(0, pcm.0.len() as u64)]);
    quiet_spans(&levels)
}

/// A hole is no silence, and a silence that runs into one is not known to end.
#[test]
fn quiet_is_said_only_where_there_was_audio() {
    let track = [(10.0, -10.0), (6.0, -60.0), (10.0, -10.0)];
    let pcm = Pcm16k(track.iter().flat_map(|&(s, db)| vec![10f32.powf(db / 20.0); (s * 16_000.0) as usize]).collect());
    let quiet = |have: &[(u64, u64)]| {
        let mut levels = Levels::new();
        add_levels(&mut levels, &pcm, &have.iter().map(|&(s, e)| (s * 16_000, e * 16_000)).collect::<Vec<_>>());
        quiet_spans(&levels)
    };
    assert_eq!(quiet(&[(0, 26)]), vec![(10_000, 16_000)]);
    assert_eq!(quiet(&[(0, 14)]), vec![], "the audio ends in it");
    assert_eq!(quiet(&[(0, 9), (13, 26)]), vec![(13_000, 16_000)], "from where there is audio again");
    assert_eq!(quiet(&[(0, 8), (20, 26)]), vec![], "a hole");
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
    assert!(decode(&path).is_err());
    assert!(matches!(decode(&dir.path().join("missing.m4a")), Err(AudioError::Io(_))));
}

#[test]
fn truncated_mp4_is_an_error_not_a_panic() {
    let bytes = std::fs::read(fixture("tone-440.m4a")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for cut in [8, 40, 2000, bytes.len() / 2, bytes.len() - 100] {
        let path = dir.path().join(format!("cut-{cut}.m4a"));
        std::fs::write(&path, &bytes[..cut]).unwrap();
        match decode(&path) {
            Err(_) => {}
            Ok(pcm) => assert!(!pcm.0.is_empty(), "cut {cut}: Ok must carry samples"),
        }
    }
    let path = dir.path().join("cut-2000.m4a");
    assert!(matches!(decode(&path), Err(AudioError::Decode(_))));
}

#[test]
fn decodes_opus_webm_to_16k_mono() {
    // 2 s after the pre-skip; the last 20 ms frame may carry padding.
    assert_tone(&decode_fixture("tone-440.webm"), 32_000, 400);
    assert_tone(&decode_fixture("tone-440-mono.webm"), 32_000, 400);
}

#[test]
fn the_container_decides_not_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let renamed = dir.path().join("audio.m4a");
    std::fs::copy(fixture("tone-440.webm"), &renamed).unwrap();
    assert_tone(&decode(&renamed).unwrap(), 32_000, 400);
    assert_eq!(container(&std::fs::read(fixture("tone-440.m4a")).unwrap()), Some(Container::Mp4));
    assert_eq!(container(b"RIFF....WAVE"), None);
}

#[test]
fn opus_pre_skip_comes_from_opus_head() {
    let mut head = b"OpusHead".to_vec();
    head.extend_from_slice(&[1, 2, 0x38, 0x01, 0x80, 0xBB, 0, 0, 0, 0, 0]);
    assert_eq!(opus_pre_skip(&head).unwrap(), 312);
    assert!(matches!(opus_pre_skip(b"OpusTags...."), Err(AudioError::Decode(_))));
    assert!(matches!(opus_pre_skip(b""), Err(AudioError::Decode(_))));
}

#[test]
fn garbage_webm_is_an_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("garbage.webm");
    let mut bytes = vec![0x1A, 0x45, 0xDF, 0xA3];
    bytes.extend_from_slice(b"not really a matroska file, only text after the magic");
    std::fs::write(&path, bytes).unwrap();
    assert!(matches!(decode(&path), Err(AudioError::Decode(_))));
}

#[test]
fn truncated_webm_is_an_error_not_a_panic() {
    let bytes = std::fs::read(fixture("tone-440.webm")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for cut in [4, 40, 200, 2000, bytes.len() / 2, bytes.len() - 100] {
        let path = dir.path().join(format!("cut-{cut}.webm"));
        std::fs::write(&path, &bytes[..cut]).unwrap();
        match decode(&path) {
            Err(AudioError::Decode(_)) => {}
            Err(other) => panic!("cut {cut}: {other}"),
            Ok(pcm) => assert!(!pcm.0.is_empty(), "cut {cut}: Ok must carry samples"),
        }
    }
    // Before the first audio packet there is nothing to decode.
    let path = dir.path().join("cut-200.webm");
    assert!(matches!(decode(&path), Err(AudioError::Decode(_))));
}

/// An EBML element with a 1-byte size (data under 127 bytes) or, with `None`, an unknown size.
fn el(id: &[u8], data: Option<&[u8]>) -> Vec<u8> {
    let mut v = id.to_vec();
    match data {
        Some(d) => {
            v.push(0x80 | d.len() as u8);
            v.extend_from_slice(d);
        }
        None => v.push(0xFF),
    }
    v
}

#[test]
fn webm_reader_handles_every_lacing_and_unknown_sizes() {
    let head: &[u8] = b"OpusHead\x01\x02\x38\x01";
    let entry = [el(&[0xD7], Some(&[2])), el(&[0x86], Some(b"A_OPUS")), el(&[0x63, 0xA2], Some(head))].concat();
    let tracks = el(&[0x16, 0x54, 0xAE, 0x6B], Some(&el(&[0xAE], Some(&entry))));
    // Track 2, timecode 0, flags. Xiph lacing: 2 frames, of 3 and 2 bytes.
    let xiph = el(&[0xA3], Some(&[0x82, 0, 0, 0x02, 1, 3, 1, 2, 3, 4, 5]));
    // EBML lacing: 3 frames, of 2, then 2 - 1 = 1, then the rest (1).
    let ebml = el(&[0xA1], Some(&[0x82, 0, 0, 0x06, 2, 0x82, 0xBE, 6, 7, 8, 9]));
    // Fixed lacing: 2 frames of 2.
    let fixed = el(&[0xA3], Some(&[0x82, 0, 0, 0x04, 1, 10, 11, 12, 13]));
    // Another track's block is left out.
    let other = el(&[0xA3], Some(&[0x81, 0, 0, 0, 99]));
    let open_cluster = [el(&[0x1F, 0x43, 0xB6, 0x75], None), el(&[0xE7], Some(&[0])), xiph, other].concat();
    let cluster = el(&[0x1F, 0x43, 0xB6, 0x75], Some(&[el(&[0xA0], Some(&ebml)), fixed].concat()));
    let segment = [vec![0x18, 0x53, 0x80, 0x67, 0xFF], tracks, open_cluster, cluster].concat();
    let file = [el(&[0x1A, 0x45, 0xDF, 0xA3], Some(&el(&[0x42, 0x82], Some(b"webm")))), segment].concat();

    let track = webm::opus_track(&file).unwrap();
    assert_eq!(track.head, head);
    let expected: [&[u8]; 7] = [&[1, 2, 3], &[4, 5], &[6, 7], &[8], &[9], &[10, 11], &[12, 13]];
    assert_eq!(track.packets, expected);
    // Every cut of it reads or fails, and never panics.
    for cut in 0..file.len() {
        let _ = webm::opus_track(&file[..cut]);
    }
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
    assert!(matches!(decode(&path), Err(AudioError::Decode(_))));
}

#[test]
fn a_mid_stream_format_change_is_rejected() {
    let mut first = None;
    assert!(check_stream(&mut first, 44_100, 2).is_ok());
    assert!(check_stream(&mut first, 44_100, 2).is_ok());
    assert!(matches!(check_stream(&mut first, 48_000, 2), Err(AudioError::Decode(_))));
    assert!(matches!(check_stream(&mut first, 44_100, 1), Err(AudioError::Decode(_))));
    // AAC-LC streams from format 140 never change rate or channels, so this cannot be built from a
    // real file; the comparison is what decode_mp4 calls for every packet.
}

// ---- Opus packets that do not decode ----

/// The pre-skip and the packets of the stereo WebM fixture, each one 20 ms (960 samples at 48 kHz).
fn fixture_packets() -> (usize, Vec<Vec<u8>>) {
    let bytes = std::fs::read(fixture("tone-440.webm")).unwrap();
    let track = webm::opus_track(&bytes).unwrap();
    let packets: Vec<Vec<u8>> = track.packets.iter().map(|p| p.to_vec()).collect();
    for p in &packets {
        assert_eq!(opus::packet::get_nb_samples(p, OPUS_RATE).unwrap(), 960);
    }
    (opus_pre_skip(track.head).unwrap(), packets)
}

/// A 20 ms packet that libopus rejects: one frame (TOC code 0) longer than the 1275 bytes a frame
/// can hold, with the configuration of `like`.
fn corrupt_packet(like: &[u8]) -> Vec<u8> {
    let mut packet = vec![like[0] & 0xFC];
    packet.resize(1 + 1300, 0);
    assert_eq!(opus::packet::get_nb_samples(&packet, OPUS_RATE).unwrap(), 960);
    let mut decoder = opus::Decoder::new(OPUS_RATE, opus::Channels::Mono).unwrap();
    assert!(decoder.decode_float(&packet, &mut [0f32; OPUS_MAX_FRAME], false).is_err(), "libopus rejects it");
    packet
}

/// The 48 kHz mono samples of `packets`.
fn mono_of(pre_skip: usize, packets: &[&[u8]]) -> Result<Vec<f32>, AudioError> {
    let mut mono = Vec::new();
    opus_mono(pre_skip, packets, |samples| {
        mono.extend_from_slice(samples);
        Ok(())
    })?;
    Ok(mono)
}

#[test]
fn a_lost_opus_packet_is_concealed_with_its_own_length() {
    let (pre_skip, mut packets) = fixture_packets();
    let mid = packets.len() / 2;
    packets[mid] = corrupt_packet(&packets[0]);
    let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
    let mono = mono_of(pre_skip, &refs).unwrap();
    // The timeline after the lost packet does not move.
    assert_eq!(mono.len(), packets.len() * 960 - pre_skip);
    // An empty packet (no TOC byte) is lost too, for the length of the packet before it.
    packets[mid + 10].clear();
    let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
    assert_eq!(mono_of(pre_skip, &refs).unwrap().len(), packets.len() * 960 - pre_skip);
}

#[test]
fn an_opus_stream_that_does_not_decode_is_an_error() {
    let (pre_skip, packets) = fixture_packets();
    let bad = corrupt_packet(&packets[0]);
    let decode = |lost: &dyn Fn(usize) -> bool, count: usize| {
        let stream: Vec<&[u8]> = (0..count).map(|i| if lost(i) { bad.as_slice() } else { packets[i].as_slice() }).collect();
        mono_of(pre_skip, &stream)
    };
    // No packet decodes, in a long or in a short stream.
    assert!(matches!(decode(&|_| true, packets.len()), Err(AudioError::Decode(_))));
    assert!(matches!(decode(&|_| true, 3), Err(AudioError::Decode(_))));
    // One packet in three lost: up to MAX_CONCEALED is concealment, one more is a broken file.
    let every_third = |limit: usize| move |i: usize| i.is_multiple_of(3) && i / 3 < limit;
    assert!(decode(&every_third(MAX_CONCEALED), packets.len()).is_ok());
    assert!(matches!(decode(&every_third(MAX_CONCEALED + 1), packets.len()), Err(AudioError::Decode(_))));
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
        assert!(decode(&path).is_err());
    }
}

#[test]
fn zero_timescale_means_no_trim() {
    let f = file(0, &[trak(b"soun", 44_100, Some(elst_v0(2000, 0)))]);
    assert_eq!(edit_list(&f), None);
}

// ---- audio that comes in pieces ----

/// 47 s whose pitch never repeats, so that a sample out of place shows.
fn song() -> &'static (Webm, Pcm16k) {
    static SONG: std::sync::OnceLock<(Webm, Pcm16k)> = std::sync::OnceLock::new();
    SONG.get_or_init(|| {
        let pcm: Vec<f32> = (0..47 * 16_000).map(|n| n as f32 / 16_000.0).map(|t| 0.3 * (t * (900.0 + 20.0 * t)).sin()).collect();
        let webm = Webm::encode(&pcm, 10_000);
        let whole = decode_webm(webm.file()).unwrap();
        (webm, whole)
    })
}

/// All that came, put in its place; `None` where nothing did.
fn put(placed: Vec<Placed>) -> Vec<Option<f32>> {
    let mut track = Vec::new();
    for Placed { at, samples } in placed {
        track.resize(track.len().max(at + samples.len()), None);
        for (slot, sample) in track[at..].iter_mut().zip(samples) {
            *slot = Some(sample);
        }
    }
    track
}

/// The ms ranges where something came.
fn spans(track: &[Option<f32>]) -> Vec<(usize, usize)> {
    let mut at = 0;
    let mut out = Vec::new();
    for run in track.chunk_by(|a, b| a.is_some() == b.is_some()) {
        if run[0].is_some() {
            out.push((at / 16, (at + run.len()) / 16));
        }
        at += run.len();
    }
    out
}

/// Every sample that came, but the first 100 ms of each run (the decoder starts again there), is the
/// one of the whole file at the same place: one sample off is 3% wrong at this pitch.
fn assert_in_place(track: &[Option<f32>], whole: &Pcm16k) {
    let mut at = 0;
    for run in track.chunk_by(|a, b| a.is_some() == b.is_some()) {
        if run[0].is_some() {
            let (mut wrong, mut all) = (0f64, 0f64);
            for (heard, there) in run.iter().zip(&whole.0[at..]).skip(1_600) {
                wrong += f64::from(heard.unwrap() - there).powi(2);
                all += f64::from(*there).powi(2);
            }
            assert!(wrong < all * 0.005, "from {} ms: {wrong} of {all}", at / 16);
        }
        at += run.len();
    }
}

#[test]
fn a_file_in_pieces_is_the_whole_file_sample_by_sample() {
    let (webm, whole) = song();
    let file = webm.file();
    for size in [file.len(), 256 * 1024, 10_007, 997] {
        let mut audio = PlacedAudio::new().unwrap();
        let mut placed = Vec::new();
        for piece in file.chunks(size) {
            assert!(!audio.ended(), "before the last piece of {size}");
            placed.extend(audio.push(piece, 0.0).unwrap());
        }
        assert!(audio.ended());
        assert_eq!(put(placed), whole.0.iter().copied().map(Some).collect::<Vec<_>>(), "pieces of {size}");
    }
}

#[test]
fn a_real_files_times_are_read_as_they_are() {
    for name in ["tone-440.webm", "tone-440-mono.webm"] {
        let mut audio = PlacedAudio::new().unwrap();
        let mut placed = audio.push(&std::fs::read(fixture(name)).unwrap(), 0.0).unwrap();
        assert!(audio.ended(), "{name}");
        audio.finish(&mut placed).unwrap();
        assert_eq!(put(placed), decode_fixture(name).0.into_iter().map(Some).collect::<Vec<_>>(), "{name}");
    }
}

/// A seek leaves a hole, a new start may come at any moment, and what comes again falls where it was.
#[test]
fn a_hole_a_repeat_and_a_new_start_leave_every_sample_in_its_place() {
    let (webm, whole) = song();
    let mut audio = PlacedAudio::new().unwrap();
    let mut placed = Vec::new();
    for (start, from, to) in [(true, 0, 10_000), (false, 30_000, 40_000), (true, 0, 20_000), (false, 40_000, 50_000)] {
        let bytes = [if start { webm.start.clone() } else { Vec::new() }, webm.between(from, to)].concat();
        placed.extend(audio.push(&bytes, 0.0).unwrap());
    }
    audio.finish(&mut placed).unwrap();
    let track = put(placed);
    let heard = spans(&track);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].0 == 0 && heard[0].1.abs_diff(20_000) <= 7 && heard[1].0.abs_diff(30_000) <= 7, "{heard:?}");
    assert_eq!(track.len(), whole.0.len());
    assert_in_place(&track, whole);
}

/// The page drops half a cluster and goes on elsewhere: what was cut is lost, and nothing moves.
#[test]
fn a_restart_drops_only_what_was_cut() {
    let (webm, whole) = song();
    let mut audio = PlacedAudio::new().unwrap();
    let mut placed = audio.push(&webm.start, 0.0).unwrap();
    let cut = webm.between(0, 10_000);
    placed.extend(audio.push(&cut[..cut.len() / 2], 0.0).unwrap());
    audio.restart(&mut placed).unwrap();
    placed.extend(audio.push(&webm.between(20_000, 30_000), 0.0).unwrap());
    audio.finish(&mut placed).unwrap();
    let track = put(placed);
    assert_eq!(spans(&track).len(), 2);
    assert_in_place(&track, whole);
}

#[test]
fn the_offset_of_the_buffer_moves_the_audio() {
    let (webm, whole) = song();
    let mut audio = PlacedAudio::new().unwrap();
    let mut placed = audio.push(&[webm.start.clone(), webm.between(10_000, 20_000)].concat(), -10_000.0).unwrap();
    audio.finish(&mut placed).unwrap();
    let moved: Vec<Option<f32>> = vec![None; 160_000].into_iter().chain(put(placed)).collect();
    // The encoder's 6.5 ms before the first sample are dropped, not played at 0.
    let (heard, there): (Vec<f32>, Vec<f32>) = (162_000..300_000).map(|n| (moved[n].unwrap(), whole.0[n])).unzip();
    let wrong: f32 = heard.iter().zip(&there).map(|(a, b)| (a - b).powi(2)).sum();
    assert!(wrong < there.iter().map(|x| x * x).sum::<f32>() * 0.001);
}

/// What it does not know gives nothing, never audio in the wrong place: MP4, text, an encrypted track,
/// audio with no start, times no track has.
#[test]
fn what_is_not_webm_opus_in_the_clear_is_an_error() {
    let (webm, _) = song();
    let encrypted = {
        let entry = [element(&[0xD7], &[1]), element(&[0x86], b"A_OPUS"), element(&[0x63, 0xA2], b"OpusHead\x01\x01\x38\x01"), element(&[0x6D, 0x80], &element(&[0x62, 0x40], &[]))];
        let tracks = element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &entry.concat()));
        [element(&[0x1A, 0x45, 0xDF, 0xA3], &[]), tracks].concat()
    };
    let vorbis = webm.start.windows(6).position(|w| w == b"A_OPUS").map(|at| {
        let mut start = webm.start.clone();
        start[at..at + 6].copy_from_slice(b"A_VORB");
        start
    });
    let huge = [webm.start.clone(), vec![0xA3, 0x08, 0xFF, 0xFF, 0xFF, 0xFF]].concat();
    for (what, bytes) in [
        ("mp4", std::fs::read(fixture("tone-440.m4a")).unwrap()),
        ("text", b"not audio at all".to_vec()),
        ("encrypted", encrypted),
        ("vorbis", vorbis.unwrap()),
        ("no start", webm.between(0, 10_000)),
        ("an element of 34 GB", huge),
    ] {
        assert!(matches!(PlacedAudio::new().unwrap().push(&bytes, 0.0), Err(AudioError::Decode(_))), "{what}");
    }
    let file = webm.file();
    for offset in [-60_000.0, 1e12, f64::NAN, f64::INFINITY] {
        assert!(matches!(PlacedAudio::new().unwrap().push(&file, offset), Err(AudioError::Decode(_))), "{offset}");
    }
}

/// Bytes from a page are never trusted: any of them may be wrong.
#[test]
fn broken_bytes_never_panic() {
    let (webm, _) = song();
    let file: Vec<u8> = [webm.start.clone(), webm.between(0, 10_000)[..6_000].to_vec()].concat();
    let mut seed = 7u32;
    for _ in 0..400 {
        let mut broken = file.clone();
        for _ in 0..4 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = seed as usize % broken.len();
            broken[at] = (seed >> 24) as u8;
        }
        let mut audio = PlacedAudio::new().unwrap();
        for piece in broken.chunks(700) {
            if audio.push(piece, 0.0).is_err() {
                break;
            }
        }
    }
}

/// A stream whose clusters do not say their size.
fn of_unknown_size(cluster: &[u8]) -> Vec<u8> {
    [&cluster[..4], &[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], &cluster[12..]].concat()
}

#[test]
fn a_last_cluster_of_unknown_size_ends_with_its_last_packet() {
    let (webm, whole) = song();
    let mut file = webm.start.clone();
    webm.clusters.iter().for_each(|(_, cluster)| file.extend(of_unknown_size(cluster)));
    // Cut in the last packets.
    for back in [1, 200, 700] {
        let mut audio = PlacedAudio::new().unwrap();
        let mut placed = audio.push(&file[..file.len() - back], 0.0).unwrap();
        assert!(!audio.ended(), "{back} bytes before the end");
        placed.extend(audio.push(&file[file.len() - back..], 0.0).unwrap());
        assert!(audio.ended());
        assert_eq!(put(placed), whole.0.iter().copied().map(Some).collect::<Vec<_>>(), "{back}");
    }
}

/// The start of a stream again (another quality), or an `abort`, ends what was being decoded: its last ms
/// come then, and not with what follows.
#[test]
fn a_new_start_and_a_restart_end_the_run() {
    let (webm, whole) = song();
    let first = [webm.start.clone(), webm.between(0, 10_000)].concat();
    // This one does not say how long it is.
    let start = Webm::start(None);
    for restart in [false, true] {
        let mut audio = PlacedAudio::new().unwrap();
        let mut placed = audio.push(&first, 0.0).unwrap();
        if restart {
            audio.restart(&mut placed).unwrap();
        } else {
            placed.extend(audio.push(&start, 0.0).unwrap());
        }
        let track = put(placed.iter().map(|p| Placed { at: p.at, samples: p.samples.clone() }).collect());
        assert_eq!(spans(&track), [(0, 9_993)], "restart {restart}");
        placed.extend(audio.push(&webm.between(10_000, 50_000), 0.0).unwrap());
        assert!(audio.ended(), "the length said before still counts, restart {restart}");
        let track = put(placed);
        assert_eq!(track.len(), whole.0.len());
        assert_in_place(&track, whole);
    }
}

/// Back with no new start, and packets in blocks of a group.
#[test]
fn a_seek_back_and_grouped_blocks_are_read() {
    let (webm, whole) = song();
    let mut audio = PlacedAudio::new().unwrap();
    let mut placed = audio.push(&[webm.start.clone(), webm.between(20_000, 30_000), webm.between(0, 10_000)].concat(), 0.0).unwrap();
    // The third cluster again, each block in a group of its own.
    let cluster = &webm.clusters[1].1;
    let mut body = cluster[12..12 + 17].to_vec();
    let mut at = 12 + 17;
    while at < cluster.len() {
        let size = u64::from_be_bytes([0, cluster[at + 2], cluster[at + 3], cluster[at + 4], cluster[at + 5], cluster[at + 6], cluster[at + 7], cluster[at + 8]]) as usize;
        body.extend(element(&[0xA0], &element(&[0xA1], &cluster[at + 9..at + 9 + size])));
        at += 9 + size;
    }
    placed.extend(audio.push(&element(&[0x1F, 0x43, 0xB6, 0x75], &body), 0.0).unwrap());
    audio.finish(&mut placed).unwrap();
    let track = put(placed);
    assert_eq!(spans(&track).first().map(|s| s.0), Some(0));
    assert_eq!(track.len() / 16, 29_993);
    assert_in_place(&track, whole);
}

#[test]
fn a_unit_of_time_of_nothing_is_an_error() {
    let (webm, _) = song();
    let mut file = webm.file();
    let at = file.windows(3).position(|w| w == [0x2A, 0xD7, 0xB1]).unwrap() + 11;
    file[at..at + 4].fill(0);
    assert!(matches!(PlacedAudio::new().unwrap().push(&file, 0.0), Err(AudioError::Decode(_))));
}
