//! Synthetic texts only: no real lyrics.

use super::*;

fn line(text: &str, ts: Option<u64>) -> LyricLine {
    LyricLine { id: text.to_string(), text: text.to_string(), timestamp_ms: ts }
}

fn word(text: &str, start_ms: u64) -> Word {
    Word { text: text.to_string(), start_ms, end_ms: start_ms + 300 }
}

fn anchor(line: usize, lyric_ms: u64, offset: i64) -> Anchor {
    Anchor { line, audio_ms: (lyric_ms as i64 + offset) as u64, lyric_ms, score: 1.0 }
}

#[test]
fn tokenize_strips_accents_and_splits_cjk() {
    assert_eq!(tokenize("Coração, don't"), vec!["coracao", "dont"]);
    // 頃 would fold to 顷 (it is in TSCharacters.txt), so the sample uses 空, which has no mapping.
    assert_eq!(tokenize("小さな空"), vec!["小", "さ", "な", "空"]);
    assert_eq!(tokenize("が"), vec!["が"]);
}

#[test]
fn traditional_matches_simplified() {
    assert_eq!(tokenize("愛"), tokenize("爱"));
}

#[test]
fn fold_also_applies_to_japanese_kanji_on_both_sides() {
    // 頃 is in TSCharacters.txt: it folds to 顷 wherever it appears, lyric or transcript alike.
    assert_eq!(tokenize("頃"), tokenize("顷"));
    assert_eq!(tokenize("頃"), vec!["顷"]);
}

#[test]
fn cjk_ranges_match_the_unicode_scripts() {
    let re = regex::Regex::new(r"^[\p{Han}\p{Hiragana}\p{Katakana}]$").unwrap();
    let mut buf = [0u8; 4];
    for ch in (0..=0x10FFFFu32).filter_map(char::from_u32) {
        assert_eq!(super::tokenize::is_cjk(ch), re.is_match(ch.encode_utf8(&mut buf)), "U+{:04X}", ch as u32);
    }
}

#[test]
fn close_enough_allows_one_edit_on_long_words() {
    let close = |a: &str, b: &str| {
        let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
        super::anchors::close_enough_units(&a, &b)
    };
    assert!(close("dreaming", "dreamin"));
    assert!(!close("dog", "dig"));
}

#[test]
fn anchor_starts_at_first_or_second_word() {
    let lines = vec![line("alpha bravo charlie delta echo", Some(10_000))];
    // Heard from the 3rd word on: not an anchor.
    let late = vec![word("charlie", 20_000), word("delta", 20_500), word("echo", 21_000)];
    assert!(word_anchors(&lines, &late).is_empty());
    // Heard from the 2nd word on: anchor extrapolated back by the median word step (500 ms).
    let ok = vec![word("bravo", 20_000), word("charlie", 20_500), word("delta", 21_000), word("echo", 21_500)];
    let anchors = word_anchors(&lines, &ok);
    assert_eq!(anchors.len(), 1);
    assert_eq!(anchors[0].line, 0);
    assert_eq!(anchors[0].audio_ms, 19_500);
    assert_eq!(anchors[0].lyric_ms, 10_000);
}

#[test]
fn repeated_chorus_picks_the_nearest_repetition() {
    let lines = vec![
        line("sing the chorus again", Some(10_000)),
        line("something else entirely here", Some(40_000)),
        line("sing the chorus again", Some(70_000)),
    ];
    let words = vec![word("sing", 70_200), word("the", 70_700), word("chorus", 71_200), word("again", 71_700)];
    let anchors = word_anchors(&lines, &words);
    assert_eq!(anchors.len(), 1);
    assert_eq!(anchors[0].line, 2);
    assert_eq!(anchors[0].audio_ms, 70_200);
}

#[test]
fn early_gate_needs_three_inliers_and_two_unique_lines() {
    let lines = vec![
        line("first unique line", Some(10_000)),
        line("second unique line", Some(14_000)),
        line("third unique line", Some(18_000)),
    ];
    let anchors = vec![anchor(0, 10_000, 1_000), anchor(1, 14_000, 1_100), anchor(2, 18_000, 900)];
    let gate = early_offset_gate(&anchors, &lines);
    assert!(gate.trusted);
    assert_eq!(gate.offset_ms, Some(1_000));
    assert_eq!(gate.inliers, 3);

    let repeated = vec![
        line("la la la", Some(10_000)),
        line("la la la", Some(14_000)),
        line("la la la", Some(18_000)),
        line("one real line", Some(22_000)),
    ];
    let anchors = vec![anchor(0, 10_000, 1_000), anchor(1, 14_000, 1_000), anchor(2, 18_000, 1_000)];
    let gate = early_offset_gate(&anchors, &repeated);
    assert!(!gate.trusted);
    assert_eq!(gate.reason, "repeated-lines-only");
}

#[test]
fn anchors_of_lines_the_lyrics_do_not_have_are_ignored() {
    let lines = vec![
        line("first unique line", Some(10_000)),
        line("second unique line", Some(14_000)),
        line("third unique line", Some(18_000)),
    ];
    let good = vec![anchor(0, 10_000, 1_000), anchor(1, 14_000, 1_100), anchor(2, 18_000, 900)];
    let mut stray = good.clone();
    stray.push(anchor(7, 14_000, 1_000));
    assert_eq!(early_offset_gate(&stray, &lines), early_offset_gate(&good, &lines));
    assert_eq!(line_times(&lines, &stray, &[], &[]), line_times(&lines, &good, &[], &[]));
}

#[test]
fn small_offset_is_applied() {
    let lines = vec![line("aa bb", Some(10_000)), line("cc dd", Some(14_000)), line("ee ff", Some(18_000))];
    let anchors = vec![anchor(0, 10_000, -120), anchor(1, 14_000, -120), anchor(2, 18_000, -120)];
    let gate = early_offset_gate(&anchors, &lines);
    assert!(gate.trusted);
    assert_eq!(gate.offset_ms, Some(-120));
}

#[test]
fn line_times_carry_the_nearest_trusted_section() {
    let stamps = [10_000, 14_000, 18_000, 50_000, 80_000, 100_000, 104_000, 108_000];
    let texts = ["line a", "line b", "line c", "line d", "line e", "line f", "line g", "line h"];
    let lines: Vec<LyricLine> = texts.iter().zip(stamps).map(|(t, s)| line(t, Some(s))).collect();
    let anchors = vec![
        anchor(0, 10_000, 3_400),
        anchor(1, 14_000, 3_400),
        anchor(2, 18_000, 3_400),
        anchor(5, 100_000, 32_000),
        anchor(6, 104_000, 32_000),
        anchor(7, 108_000, 32_000),
    ];
    let times = line_times(&lines, &anchors, &[], &[]).expect("sections trust");
    assert_eq!(
        times,
        vec![
            Some(13_400),
            Some(17_400),
            Some(21_400),
            Some(53_400),  // no trusted section of its own: nearest trusted line is index 2
            Some(112_000), // nearest trusted line is index 5
            Some(132_000),
            Some(136_000),
            Some(140_000),
        ]
    );
    assert_eq!(line_times(&lines, &[], &[], &[]), None);
}

#[test]
fn unsynced_lines_are_interpolated_between_anchors() {
    let lines = vec![
        line("alpha bravo", None),
        line("mmm nnn", None),
        line("ooo ppp", None),
        line("qqq rrr", None),
        line("echo foxtrot", None),
        line("golf hotel", None),
    ];
    let words = vec![word("alpha", 10_000), word("bravo", 10_500), word("echo", 18_000), word("foxtrot", 18_500)];
    assert_eq!(
        align_unsynced(&lines, &words),
        vec![Some(10_000), Some(12_000), Some(14_000), Some(16_000), Some(18_000), None]
    );
}

#[test]
fn chunk_plan_starts_at_the_playhead() {
    assert_eq!(chunk_plan(60_000, 20_000), vec![(20_000, 35_000), (33_000, 48_000), (46_000, 60_000)]);
}

#[test]
fn merge_words_keeps_existing_before_the_cut() {
    let existing = vec![word("a", 1_000), word("b", 4_999), word("c", 5_000)];
    let incoming = vec![word("d", 4_000), word("e", 5_000), word("f", 6_000)];
    let merged = merge_words(&existing, &incoming, 5_000);
    let texts: Vec<&str> = merged.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, vec!["a", "b", "e", "f"]);
}

#[test]
fn negative_audio_time_is_clamped_to_zero() {
    let lines = vec![line("alpha bravo charlie", Some(100))];
    // Heard from the 2nd word at 200 ms with a 500 ms step: the line would start at -300 ms.
    let words = vec![word("bravo", 200), word("charlie", 700)];
    let anchors = word_anchors(&lines, &words);
    assert_eq!(anchors.len(), 1);
    assert_eq!(anchors[0].audio_ms, 0);
    assert_eq!(anchors[0].lyric_ms, 100);
}

#[test]
fn line_times_never_decrease() {
    let lines = vec![
        line("line a", Some(10_000)),
        line("line b", Some(14_000)),
        line("line c", Some(18_000)),
        line("line d", Some(12_000)), // out of order in the LRC
    ];
    let anchors = vec![anchor(0, 10_000, 1_000), anchor(1, 14_000, 1_000), anchor(2, 18_000, 1_000)];
    let times = line_times(&lines, &anchors, &[], &[]).expect("trusted");
    assert_eq!(times, vec![Some(11_000), Some(15_000), Some(19_000), Some(19_000)]);
}

#[test]
fn line_times_fall_back_to_the_whole_song_gate_when_no_section_trusts() {
    // Anchors 40 s apart: no line has 3 anchors within 25 s, but the whole song agrees on +500 ms.
    let lines = vec![
        line("line a", Some(10_000)),
        line("line b", Some(50_000)),
        line("line c", Some(90_000)),
        line("line d", Some(130_000)),
    ];
    let anchors = vec![anchor(0, 10_000, 500), anchor(1, 50_000, 500), anchor(2, 90_000, 500)];
    let times = line_times(&lines, &anchors, &[], &[]).expect("whole-song gate trusts");
    assert_eq!(times, vec![Some(10_500), Some(50_500), Some(90_500), Some(130_500)]);
}

#[test]
fn line_times_are_none_when_nothing_trusts() {
    let lines = vec![line("line a", Some(10_000)), line("line b", Some(14_000))];
    assert_eq!(line_times(&lines, &[anchor(0, 10_000, 500)], &[], &[]), None);
}

#[test]
fn unsynced_lines_before_the_first_anchor_stay_none() {
    let lines = vec![line("mmm nnn", None), line("alpha bravo", None), line("echo foxtrot", None)];
    let words = vec![word("alpha", 10_000), word("bravo", 10_500), word("echo", 18_000), word("foxtrot", 18_500)];
    assert_eq!(align_unsynced(&lines, &words), vec![None, Some(10_000), Some(18_000)]);
}

// Clips: the recording with scenes inserted or parts cut. The words are made up, so that no two
// texts are near each other; the times are those of a real clip.

/// The words of the made-up text number `text`.
fn made_up(text: usize) -> Vec<String> {
    (0..5usize)
        .map(|k| {
            let mut seed = (text * 5 + k + 1) as u64;
            (0..7)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    char::from(b'a' + ((seed >> 33) % 26) as u8)
                })
                .collect()
        })
        .collect()
}

/// Lines from `(LRC time, text number)`.
fn lyrics(of: &[(u64, usize)]) -> Vec<LyricLine> {
    of.iter().map(|&(stamp, text)| line(&made_up(text).join(" "), Some(stamp))).collect()
}

/// Text number `text` sung at `at`, one word each 400 ms.
fn sung(text: usize, at: u64) -> Vec<Word> {
    made_up(text).iter().zip(0..).map(|(w, k)| word(w, at + 400 * k)).collect()
}

/// Something sung at `at` that the recogniser heard as other words.
fn misheard(at: u64) -> Vec<Word> {
    sung(1_000 + at as usize, at)
}

fn heard_in(words: &[Word], covered: &[(u64, u64)]) -> Vec<Word> {
    words.iter().filter(|w| covered.iter().any(|&(s, e)| s <= w.start_ms && w.start_ms < e)).cloned().collect()
}

fn times_of(lines: &[LyricLine], words: &[Word], covered: &[(u64, u64)]) -> Option<Vec<Option<u64>>> {
    let words = heard_in(words, covered);
    line_times(lines, &word_anchors(lines, &words), &words, covered)
}

/// Each line's offset, in ms.
fn offsets(lines: &[LyricLine], times: &[Option<u64>]) -> Vec<i64> {
    lines.iter().zip(times).map(|(l, t)| t.unwrap() as i64 - l.timestamp_ms.unwrap() as i64).collect()
}

fn assert_near(offsets: &[i64], range: std::ops::Range<usize>, expected: i64) {
    for i in range {
        assert!((offsets[i] - expected).abs() <= 500, "line {i}: {} ms, not {expected} ({offsets:?})", offsets[i]);
    }
}

const WHOLE: &[(u64, u64)] = &[(0, 230_000)];

/// A clip 230 s long: +48.5 s at first; the voice stops from 105 to 111.3 s and comes back at
/// +51 s, with three lines misheard; it stops again from 168 to 188 s and comes back at +63.4 s,
/// with only two lines heard, and a third taken for a later repetition of the chorus.
fn clip_with_two_scenes() -> (Vec<LyricLine>, Vec<Word>) {
    let chorus = 500;
    #[rustfmt::skip]
    let lines = lyrics(&[
        (2_100, 0), (5_900, 1), (10_100, 2), (13_900, 3), (28_200, 4), (32_400, 5), (45_100, 6), (49_000, 7), (52_900, 8),
        (60_300, 0), (64_100, 1), (68_100, 2), (71_900, 9), (78_300, 10), (82_500, 11), (91_300, 12), (95_200, 13),
        (98_900, 14), (106_300, 15), (114_200, 16),
        (124_700, chorus), (128_700, 17), (132_600, 18), (136_300, chorus), (139_700, 19), (143_600, 20), (152_000, chorus),
    ]);
    let mut words = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let stamp = line.timestamp_ms.unwrap();
        let text: usize = [0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 1, 2, 9, 10, 11, 12, 13, 14, 15, 16, chorus, 17, 18, chorus, 19, 20, chorus][i];
        words.extend(match i {
            0 | 3 => misheard(stamp + 48_500),
            1..=8 => sung(text, stamp + 48_500),
            9..=11 => misheard(stamp + 51_000),
            12..=19 => sung(text, stamp + 51_000),
            20 | 22 => sung(text, stamp + 63_400),
            21 | 23 | 24 => misheard(stamp + 63_400),
            // The last chorus is not in the clip; its words are heard where another line is sung.
            25 => sung(chorus, 205_050),
            _ => Vec::new(),
        });
    }
    (lines, words)
}

#[test]
fn a_scene_ends_where_the_voice_returns() {
    let (lines, words) = clip_with_two_scenes();
    let anchored: Vec<usize> = word_anchors(&lines, &words).iter().map(|a| a.line).collect();
    assert!((9..12).all(|i| !anchored.contains(&i)), "nothing anchors the lines after the first scene: {anchored:?}");
    let last: Vec<usize> = anchored.into_iter().filter(|&i| i >= 20).collect();
    assert_eq!(last, vec![20, 22, 26], "two good anchors after the second scene, and a false one");

    let offsets = offsets(&lines, &times_of(&lines, &words, WHOLE).unwrap());
    assert_near(&offsets, 0..9, 48_500);
    assert_near(&offsets, 9..20, 51_000);
    assert_near(&offsets, 20..27, 63_400);
}

/// Measured on the real clip, against the studio recording: a chant the recogniser did not hear is
/// sung after the last word heard, and the scene only starts after it.
#[test]
fn a_line_sung_unheard_before_a_scene_stays_before_it() {
    let (mut lines, words) = clip_with_two_scenes();
    lines.insert(20, line(&made_up(21).join(" "), Some(121_700)));
    let offsets = offsets(&lines, &times_of(&lines, &words, WHOLE).unwrap());
    assert_near(&offsets, 9..21, 51_000);
    assert_near(&offsets, 21..28, 63_400);
}

#[test]
fn two_anchors_make_no_scene_where_the_silence_was_not_transcribed() {
    let (lines, words) = clip_with_two_scenes();
    let covered = &[(0, 175_000), (185_000, 230_000)];
    let offsets = offsets(&lines, &times_of(&lines, &words, covered).unwrap());
    assert_near(&offsets, 9..27, 51_000);
}

#[test]
fn a_scene_with_speech_is_found_by_its_anchors() {
    // A scene of 20 s, talked through: no pause explains it, the lines after it do.
    let lines = lyrics(&(0..16).map(|i| (4_000 * i as u64 + 4_000, i)).collect::<Vec<_>>());
    let mut words: Vec<Word> = (0..8).flat_map(|i| sung(i, 4_000 * i as u64 + 5_000)).collect();
    words.extend((0..10).flat_map(|k| misheard(36_500 + 2_000 * k)));
    words.extend((8..16).flat_map(|i| sung(i, 4_000 * i as u64 + 25_000)));
    let offsets = offsets(&lines, &times_of(&lines, &words, WHOLE).unwrap());
    assert_near(&offsets, 0..8, 1_000);
    assert_near(&offsets, 8..16, 21_000);
}

#[test]
fn a_cut_brings_the_next_lines_forward() {
    // Lines 8 to 11 were cut out, 16 s with them: they have no time of their own, and must not hold
    // the lines after them.
    let lines = lyrics(&(0..20).map(|i| (4_000 * i as u64 + 4_000, i)).collect::<Vec<_>>());
    let mut words: Vec<Word> = (0..8).flat_map(|i| sung(i, 4_000 * i as u64 + 5_000)).collect();
    words.extend((12..20).flat_map(|i| sung(i, 4_000 * i as u64 - 11_000)));
    let times = times_of(&lines, &words, WHOLE).unwrap();
    let offsets = offsets(&lines, &times);
    assert_near(&offsets, 0..8, 1_000);
    assert_near(&offsets, 12..20, -15_000);
    assert!(times[8..12].iter().all(|t| *t >= times[7] && *t <= times[12]), "{times:?}");
}

/// A song with a verse, 30 s without voice, and another verse.
fn song_with_an_interlude() -> (Vec<LyricLine>, Vec<Word>) {
    let stamp = |i: u64| 4_000 * i + if i < 8 { 4_000 } else { 34_000 };
    let lines = lyrics(&(0..16).map(|i| (stamp(i as u64), i)).collect::<Vec<_>>());
    let words = (0..16).flat_map(|i| sung(i, stamp(i as u64) + 700 + 40 * (i as u64 % 3))).collect();
    (lines, words)
}

#[test]
fn an_interlude_the_lyrics_have_is_no_scene() {
    let (lines, words) = song_with_an_interlude();
    let anchors = word_anchors(&lines, &words);
    let times = times_of(&lines, &words, WHOLE).unwrap();
    assert_near(&offsets(&lines, &times), 0..16, 740);
    // One section: what was heard changes nothing.
    assert_eq!(Some(times), line_times(&lines, &anchors, &[], &[]));
}

#[test]
fn stray_anchors_make_no_section() {
    let (lines, words) = song_with_an_interlude();
    let good = word_anchors(&lines, &words);
    // Alone, in a pair that disagrees, and in a pair that agrees with no pause to explain it.
    for strays in [vec![(3, 9_000)], vec![(3, 9_000), (4, -6_000)], vec![(11, -2_500), (12, -2_700)], vec![(14, 5_000), (15, 5_100)]] {
        let mut anchors = good.clone();
        for &(i, offset) in &strays {
            anchors[i].audio_ms = (anchors[i].lyric_ms as i64 + offset) as u64;
        }
        let times = line_times(&lines, &anchors, &words, WHOLE);
        assert_near(&offsets(&lines, &times.unwrap()), 0..16, 740);
    }
}

/// The answers of a session that starts at `from` and transcribes ahead, then what is before.
fn answers(lines: &[LyricLine], words: &[Word], duration: u64, from: u64) -> Vec<Vec<Option<u64>>> {
    let mut plan = chunk_plan(duration, from);
    plan.extend(chunk_plan(from + 2_000, 0).into_iter().filter(|_| from > 0));
    let mut covered: Vec<(u64, u64)> = Vec::new();
    let mut answers: Vec<Vec<Option<u64>>> = Vec::new();
    for (start, end) in plan {
        covered.push((start, end));
        covered.sort_unstable();
        covered = covered.iter().fold(Vec::new(), |mut spans: Vec<(u64, u64)>, &(s, e)| {
            match spans.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => spans.push((s, e)),
            }
            spans
        });
        if let Some(times) = times_of(lines, words, &covered) {
            if answers.last() != Some(&times) {
                answers.push(times);
            }
        }
    }
    answers
}

#[test]
fn chunks_settle_on_the_same_sections_from_any_start() {
    let (lines, words) = clip_with_two_scenes();
    let whole = times_of(&lines, &words, WHOLE).unwrap();
    for from in [0, 45_000, 90_000, 115_000, 150_000, 190_000] {
        let answers = answers(&lines, &words, 230_000, from);
        assert_eq!(answers.last(), Some(&whole), "from {from}");
        // How many times each line moved by over a second.
        let moves: Vec<usize> = (0..lines.len())
            .map(|i| answers.windows(2).filter(|a| a[0][i].unwrap().abs_diff(a[1][i].unwrap()) > 1_000).count())
            .collect();
        assert!(moves.iter().all(|&n| n <= 2), "from {from}: {moves:?}");
    }
}

#[test]
fn lines_sung_right_do_not_move_while_what_is_before_them_arrives() {
    let (lines, words) = clip_with_two_scenes();
    for (k, times) in answers(&lines, &words, 230_000, 115_000).iter().enumerate() {
        let offsets = offsets(&lines, times);
        assert!((9..20).all(|i| (offsets[i] - 51_000).abs() <= 500), "answer {k}: {offsets:?}");
    }
}
