//! Synthetic texts only: no real lyrics.

use super::gate::{best_per_line, gate_of, occurrences};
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
        assert_eq!(linea_core::text::is_cjk(ch), re.is_match(ch.encode_utf8(&mut buf)), "U+{:04X}", ch as u32);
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

/// A word of the line heard alone, long before the line is sung, is not where the line starts.
#[test]
fn a_line_starts_where_its_words_are_sung_together() {
    let lines = vec![line("alpha bravo charlie delta echo", Some(80_000)), line("something else entirely here", Some(83_000))];
    let words =
        vec![word("alpha", 7_000), word("bravo", 80_600), word("charlie", 81_100), word("delta", 81_600), word("echo", 82_100)];
    let anchors = word_anchors(&lines, &words);
    assert_eq!(anchors.len(), 1);
    assert_eq!((anchors[0].line, anchors[0].audio_ms), (0, 80_100));
    // Too few of its words together: no anchor, however many were heard apart.
    let apart = vec![word("alpha", 7_000), word("bravo", 30_000), word("charlie", 81_100), word("delta", 110_000)];
    assert!(word_anchors(&lines, &apart).is_empty());
}

/// The line before a long solo is not sung slower for it: a word heard 7 s before stays apart.
#[test]
fn the_pause_after_a_line_does_not_slow_it() {
    let lines = vec![line("alpha bravo charlie delta echo", Some(60_000)), line("something else entirely here", Some(90_000))];
    let words =
        vec![word("alpha", 53_200), word("bravo", 60_600), word("charlie", 61_100), word("delta", 61_600), word("echo", 62_100)];
    let anchors = word_anchors(&lines, &words);
    assert_eq!((anchors.len(), anchors[0].audio_ms), (1, 60_100));
}

/// A second voice at the same time in the LRC, or right after it, does not make a line sung faster.
#[test]
fn a_line_that_shares_its_time_keeps_its_pace() {
    for second in [60_000, 60_010] {
        let lines = vec![
            line("alpha bravo charlie delta echo foxtrot", Some(60_000)),
            line("something else entirely here", Some(second)),
            line("another one after them", Some(64_000)),
        ];
        // Three words between the first and the next one heard, at 600 ms a word.
        let words = vec![word("alpha", 60_000), word("echo", 62_400), word("foxtrot", 63_000)];
        let anchors: Vec<_> = word_anchors(&lines, &words).iter().map(|a| (a.line, a.audio_ms)).collect();
        assert_eq!(anchors, [(0, 60_000)], "second voice at {second}");
    }
}

/// Two pairs of its words heard apart: the first one is the line only where the lines around it are,
/// whatever scene moved them. Elsewhere, or with none around to tell, there is no anchor.
#[test]
fn a_tie_goes_with_the_lines_around() {
    let lines = vec![line("alpha bravo charlie delta", Some(80_000)), line("golf hotel india juliet", Some(84_000))];
    let first = |at: u64| [word("alpha", at), word("bravo", at + 500)];
    let last = |at: u64| [word("charlie", at + 1_000), word("delta", at + 1_500)];
    let anchors = |words: Vec<Word>| word_anchors(&lines, &words).iter().map(|a| (a.line, a.audio_ms)).collect::<Vec<_>>();
    for scene in [0, 60_000] {
        let (here, next) = (80_000 + scene, 84_000 + scene);
        let around = || [word("golf", next), word("hotel", next + 500), word("india", next + 1_000)];
        let before: Vec<Word> = first(10_000).into_iter().chain(last(here)).chain(around()).collect();
        assert_eq!(anchors(before), [(1, next)], "scene of {scene} ms, its first words 70 s before");
        // Cut in the middle by a word held longer than the pace allows.
        let held: Vec<Word> = first(here).into_iter().chain(last(here + 2_700)).chain(around().map(|w| Word { start_ms: w.start_ms + 700, ..w })).collect();
        assert_eq!(anchors(held), [(0, here), (1, next + 700)], "scene of {scene} ms, all of it there");
    }
    assert!(anchors(first(10_000).into_iter().chain(last(80_000)).collect()).is_empty(), "nothing tells");
}

/// A line held in the middle: its second half says the same place as the first, if a neighbour's offset is
/// nearer to it.
#[test]
fn a_line_held_in_the_middle_starts_with_its_first_words() {
    let lines = vec![line("alpha bravo charlie delta", Some(80_000)), line("golf hotel india juliet", Some(84_000))];
    let heard = [("alpha", 80_000), ("bravo", 80_500), ("charlie", 83_100), ("delta", 84_200), ("golf", 84_600), ("hotel", 85_100), ("india", 85_600)];
    let words: Vec<Word> = heard.iter().map(|&(w, at)| word(w, at)).collect();
    let anchors: Vec<_> = word_anchors(&lines, &words).iter().map(|a| (a.line, a.audio_ms)).collect();
    assert_eq!(anchors, [(0, 80_000), (1, 84_600)]);
}

/// Between two sections, each half of the line where one of its neighbours says: nothing tells which.
#[test]
fn a_tie_each_neighbour_settles_its_own_way_is_no_anchor() {
    let text = ["golf hotel india juliet", "alpha bravo charlie delta", "kilo lima mike november"];
    let lines: Vec<LyricLine> = text.iter().zip([76_000, 80_000, 84_000]).map(|(t, at)| line(t, Some(at))).collect();
    let heard = [
        ("golf", 76_000), ("hotel", 76_500), ("india", 77_000), ("alpha", 80_000), ("bravo", 80_500),
        ("charlie", 141_000), ("delta", 141_500), ("kilo", 144_000), ("lima", 144_500), ("mike", 145_000),
    ];
    let words: Vec<Word> = heard.iter().map(|&(w, at)| word(w, at)).collect();
    let anchors: Vec<_> = word_anchors(&lines, &words).iter().map(|a| (a.line, a.audio_ms)).collect();
    assert_eq!(anchors, [(0, 76_000), (2, 144_000)]);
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
fn lyrics_no_song_has_are_not_compared_and_a_long_one_is() {
    // Six minutes of a word every 200 ms, sung as written: each line is where it was heard.
    let text = |i: usize| (0..6).map(|w| format!("w{}x{}", (i * 6 + w) % 997, w)).collect::<Vec<_>>().join(" ");
    let lines: Vec<LyricLine> = (0..300).map(|i| line(&text(i), Some(i as u64 * 1_200))).collect();
    let words: Vec<Word> = (0..300)
        .flat_map(|i| text(i).split(' ').map(str::to_string).enumerate().map(|(w, t)| word(&t, (i * 1_200 + w * 200) as u64 + 500)).collect::<Vec<_>>())
        .collect();
    let anchors = word_anchors(&lines, &words);
    assert_eq!(anchors.len(), 300);
    assert!(anchors.iter().all(|a| a.audio_ms == a.lyric_ms + 500));
    // A file of no song: 72 thousand words.
    let endless: Vec<LyricLine> = (0..40).flat_map(|_| lines.clone()).collect();
    assert!(word_anchors(&endless, &words).is_empty());
}

fn gate_over(anchors: &[Anchor], lines: &[LyricLine]) -> Gate {
    gate_of(&best_per_line(anchors, lines.len()), &occurrences(lines))
}

#[test]
fn early_gate_needs_three_inliers_and_two_unique_lines() {
    let lines = vec![
        line("first unique line", Some(10_000)),
        line("second unique line", Some(14_000)),
        line("third unique line", Some(18_000)),
    ];
    let anchors = vec![anchor(0, 10_000, 1_000), anchor(1, 14_000, 1_100), anchor(2, 18_000, 900)];
    let gate = gate_over(&anchors, &lines);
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
    let gate = gate_over(&anchors, &repeated);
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
    assert_eq!(gate_over(&stray, &lines), gate_over(&good, &lines));
    assert_eq!(line_times(&lines, &stray, &HeardAudio::default(), None), line_times(&lines, &good, &HeardAudio::default(), None));
}

#[test]
fn small_offset_is_applied() {
    let lines = vec![line("aa bb", Some(10_000)), line("cc dd", Some(14_000)), line("ee ff", Some(18_000))];
    let anchors = vec![anchor(0, 10_000, -120), anchor(1, 14_000, -120), anchor(2, 18_000, -120)];
    let gate = gate_over(&anchors, &lines);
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
    let times = line_times(&lines, &anchors, &HeardAudio::default(), None).expect("sections trust");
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
    assert_eq!(line_times(&lines, &[], &HeardAudio::default(), None), None);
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
    let times = line_times(&lines, &anchors, &HeardAudio::default(), None).expect("trusted");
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
    let times = line_times(&lines, &anchors, &HeardAudio::default(), None).expect("whole-song gate trusts");
    assert_eq!(times, vec![Some(10_500), Some(50_500), Some(90_500), Some(130_500)]);
}

#[test]
fn line_times_are_none_when_nothing_trusts() {
    let lines = vec![line("line a", Some(10_000)), line("line b", Some(14_000))];
    assert_eq!(line_times(&lines, &[anchor(0, 10_000, 500)], &HeardAudio::default(), None), None);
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
    times_after(lines, words, covered, None)
}

/// The answer that follows `shown`.
fn times_after(lines: &[LyricLine], words: &[Word], covered: &[(u64, u64)], shown: Option<&[Option<u64>]>) -> Option<Vec<Option<u64>>> {
    let words = heard_in(words, covered);
    line_times(lines, &word_anchors(lines, &words), &HeardAudio { duration_ms: 230_000, covered, words: &words, quiet: &[] }, shown)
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
    assert_eq!(Some(times), line_times(&lines, &anchors, &HeardAudio::default(), None));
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
        let audio = HeardAudio { duration_ms: 230_000, covered: WHOLE, words: &words, quiet: &[] };
        let times = line_times(&lines, &anchors, &audio, None);
        assert_near(&offsets(&lines, &times.unwrap()), 0..16, 740);
    }
}

/// 15 s chunks with 2 s of overlap, from `start` to `duration`.
fn chunks(duration: u64, start: u64) -> Vec<(u64, u64)> {
    let starts = (start..duration).step_by(13_000).take_while(|&at| at == start || at + 2_000 < duration);
    starts.map(|at| (at, duration.min(at + 15_000))).collect()
}

/// The answers of a session that starts at `from` and transcribes ahead, then what is before.
fn answers(lines: &[LyricLine], words: &[Word], duration: u64, from: u64) -> Vec<Vec<Option<u64>>> {
    let mut plan = chunks(duration, from);
    plan.extend(chunks(from + 2_000, 0).into_iter().filter(|_| from > 0));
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
        if let Some(times) = times_after(lines, words, &covered, answers.last().map(Vec::as_slice)) {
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

/// Lines each 4 s from 4 s on, sung from `offset`; `of` are the ones the clip has.
fn sung_every_4s(of: std::ops::Range<u64>, offset: i64) -> Vec<Word> {
    of.flat_map(|i| sung(i as usize, (4_000 * i as i64 + 4_000 + offset) as u64)).collect()
}

fn lines_every_4s(count: u64) -> Vec<LyricLine> {
    lyrics(&(0..count).map(|i| (4_000 * i + 4_000, i as usize)).collect::<Vec<_>>())
}

#[test]
fn a_lost_chunk_does_not_move_the_change_a_pause_explains() {
    // Lines 9 to 11 are sung in a chunk the speech server lost; then a scene of 20 s, in silence.
    let lines = lines_every_4s(20);
    let mut words = sung_every_4s(0..12, 48_500);
    words.extend(misheard(98_500));
    words.extend(sung_every_4s(12..20, 68_500));
    let covered = &[(0, 86_500), (98_000, 230_000)];
    for shown in [None, Some(lines.iter().map(|l| l.timestamp_ms.map(|t| t + 68_500)).collect::<Vec<_>>())] {
        let offsets = offsets(&lines, &times_after(&lines, &words, covered, shown.as_deref()).unwrap());
        assert_near(&offsets, 0..12, 48_500);
        assert_near(&offsets, 12..20, 68_500);
    }
}

#[test]
fn over_audio_not_transcribed_the_lines_stay_as_they_were() {
    // A scene talked through somewhere in lines 9 to 13, which were not heard yet.
    let lines = lines_every_4s(20);
    let mut words = sung_every_4s(0..9, 48_500);
    words.extend(sung_every_4s(14..20, 68_500));
    let covered = &[(0, 88_000), (126_000, 230_000)];
    let at = |offset: u64| lines.iter().map(|l| l.timestamp_ms.map(|t| t + offset)).collect::<Vec<_>>();
    // A seek ahead: they had the first offset. A start past the scene: they had the second one.
    let after_a_seek = offsets(&lines, &times_after(&lines, &words, covered, Some(&at(48_500))).unwrap());
    let after_the_scene = offsets(&lines, &times_after(&lines, &words, covered, Some(&at(68_500))).unwrap());
    assert_near(&after_a_seek, 0..14, 48_500);
    assert_near(&after_a_seek, 14..20, 68_500);
    assert_near(&after_the_scene, 0..9, 48_500);
    assert_near(&after_the_scene, 9..20, 68_500);
}

#[test]
fn a_change_at_the_end_of_the_audio_needs_no_audio_past_it() {
    // An opening scene of 25 s, and 15 s cut before a last chorus of five lines: with the first
    // offset they would start after the audio ends, which is no audio left to transcribe.
    let mut of: Vec<(u64, usize)> = (0..20).map(|i| (4_000 * i as u64 + 4_000, i)).collect();
    of.extend((0..5).map(|i| (176_000 + 3_000 * i as u64, i)));
    let lines = lyrics(&of);
    let anchors: Vec<Anchor> =
        (0..25).map(|i| anchor(i, lines[i].timestamp_ms.unwrap(), if i < 20 { 25_000 } else { 10_000 })).collect();
    let audio = HeardAudio { duration_ms: 200_000, covered: &[(0, 200_000)], ..Default::default() };
    let offsets = offsets(&lines, &line_times(&lines, &anchors, &audio, None).unwrap());
    assert_near(&offsets, 0..20, 25_000);
    assert_near(&offsets, 20..25, 10_000);
}

#[test]
fn a_cut_needs_no_more_lines_after_it_than_a_scene() {
    // A verse of `cut` lines is gone, and only `left` lines follow, each sung up to 0.1 s off.
    for (cut, left) in [(4, 3), (8, 5), (10, 5)] {
        let (from, count) = (10 + cut, 10 + cut + left);
        let lines = lines_every_4s(count);
        let mut words = sung_every_4s(0..10, 1_000);
        for i in from..count {
            words.extend(sung_every_4s(i..i + 1, 1_000 - 4_000 * cut as i64 + [0, 100, -100][i as usize % 3]));
        }
        let offsets = offsets(&lines, &times_of(&lines, &words, WHOLE).unwrap());
        assert_near(&offsets, 0..10, 1_000);
        assert_near(&offsets, from as usize..count as usize, 1_000 - 4_000 * cut as i64);
    }
}

/// `offset_of(line)` as anchors over `lines`, one each; none where it is `None`.
fn anchors_at(lines: &[LyricLine], offset_of: impl Fn(usize) -> Option<i64>) -> Vec<Anchor> {
    (0..lines.len())
        .filter_map(|i| {
            let stamp = lines[i].timestamp_ms.unwrap();
            offset_of(i).map(|o| Anchor { line: i, audio_ms: (stamp as i64 + o) as u64, lyric_ms: stamp, score: 1.0 })
        })
        .collect()
}

fn offsets_from(lines: &[LyricLine], anchors: &[Anchor], pauses: &[(u64, u64)], covered: &[(u64, u64)]) -> Vec<i64> {
    // A word at each end of each pause.
    let words: Vec<Word> = pauses
        .iter()
        .flat_map(|&(from, to)| [(from - 300, from), (to, to + 300)].map(|(s, e)| Word { text: "zzz".into(), start_ms: s, end_ms: e }))
        .collect();
    let audio = HeardAudio { duration_ms: 230_000, covered, words: &words, quiet: &[] };
    offsets(lines, &line_times(lines, anchors, &audio, None).unwrap())
}

#[test]
fn a_tie_keeps_one_section_whichever_way_the_offset_goes() {
    // Three anchors at the end that cost as much to leave out as a change to them does.
    let lines = lyrics(&(0..9).map(|i| (20_000 * i as u64 + 4_000, i)).collect::<Vec<_>>());
    for (first, second, last) in [(20_000, 0, 1_200), (0, 20_000, 18_800)] {
        let anchors = anchors_at(&lines, |i| Some(if i < 6 { first } else if i < 8 { second } else { last }));
        assert_near(&offsets_from(&lines, &anchors, &[], WHOLE), 0..9, first);
    }
}

#[test]
fn every_section_has_an_anchor_of_its_own() {
    // Two pauses, one stray anchor whose offset fits between them, and a second of audio missing.
    let mut stamps: Vec<(u64, usize)> = (0..5).map(|i| (10_000 + 4_000 * i as u64, i)).collect();
    stamps.extend([(30_000, 5), (48_000, 6)]);
    stamps.extend((7..15).map(|i| (52_000 + 4_000 * (i as u64 - 7), i)));
    let lines = lyrics(&stamps);
    let anchors = anchors_at(&lines, |i| match i {
        0..=4 => Some(0),
        5 | 6 => None,
        12 => Some(30_000),
        _ => Some(60_000),
    });
    let offsets = offsets_from(&lines, &anchors, &[(28_000, 60_000), (77_000, 108_000)], &[(0, 75_000), (76_000, 230_000)]);
    assert!(offsets.iter().all(|&o| o == 0 || o == 60_000), "{offsets:?}");
}

#[test]
fn a_line_the_voice_returns_with_stays_after_the_pause_when_the_offset_drifts() {
    // The first line after a scene of 20 s has no anchor, the next is on time, the others 0.6 s late.
    let lines = lines_every_4s(17);
    let anchors = anchors_at(&lines, |i| match i {
        0..=8 => Some(0),
        9 => None,
        10 => Some(20_000),
        _ => Some(20_600),
    });
    let offsets = offsets_from(&lines, &anchors, &[(37_500, 60_000)], WHOLE);
    assert_near(&offsets, 0..9, 0);
    assert!(offsets[9] >= 20_000, "{offsets:?}");
}

#[test]
fn a_pause_starts_where_the_last_word_ends() {
    // The words come by start: the second one is inside the first. What is left is not a pause long
    // enough for the scene.
    let word_of = |s, e| Word { text: "zzz".into(), start_ms: s, end_ms: e };
    let words = [word_of(10_000, 12_000), word_of(10_500, 10_800), word_of(20_000, 20_500)];
    let voice = super::sections::Voice::new(&HeardAudio { duration_ms: 30_000, covered: &[(0, 15_000), (15_000, 30_000)], words: &words, quiet: &[] });
    assert_eq!(voice.pause_before(20_000), 8_000);
    let past = super::sections::Voice::new(&HeardAudio { duration_ms: 30_000, covered: &[(u64::MAX - 10, u64::MAX)], words: &words, quiet: &[] });
    assert_eq!(past.pause_before(20_000), 0);
}

/// The clip with two scenes, whose last line is sung alone after a third, silent one: 201.2 to
/// 206 s, when it would be at 201.4 s. The recogniser heard nothing after line 24.
fn clip_that_ends_after_a_silence() -> (Vec<LyricLine>, Vec<Word>) {
    let (mut lines, mut words) = clip_with_two_scenes();
    lines.truncate(25);
    words.retain(|w| w.start_ms < 200_500);
    lines[24].timestamp_ms = Some(138_000);
    (lines, words)
}

const THIRD_SCENE: &[(u64, u64)] = &[(201_200, 206_000)];

fn times_with(lines: &[LyricLine], words: &[Word], covered: &[(u64, u64)], quiet: &[(u64, u64)]) -> Vec<i64> {
    let words = heard_in(words, covered);
    let audio = HeardAudio { duration_ms: 230_000, covered, words: &words, quiet };
    offsets(lines, &line_times(lines, &word_anchors(lines, &words), &audio, None).unwrap())
}

#[test]
fn a_last_line_nothing_was_heard_of_waits_for_the_sound() {
    let (lines, words) = clip_that_ends_after_a_silence();
    let without = times_with(&lines, &words, WHOLE, &[]);
    assert_near(&without, 20..25, 63_400);
    let offsets = times_with(&lines, &words, WHOLE, THIRD_SCENE);
    assert_eq!(offsets[..24], without[..24]);
    assert_eq!(138_000 + offsets[24], 206_000);
    // Until the return of the sound was transcribed too, it says nothing.
    assert_eq!(times_with(&lines, &words, &[(0, 206_000)], THIRD_SCENE), times_with(&lines, &words, &[(0, 206_000)], &[]));
    // An empty line may mark where the pause begins.
    let mut marked = lines.clone();
    marked[24].text = "♪".into();
    assert_eq!(times_with(&marked, &words, WHOLE, THIRD_SCENE), times_with(&marked, &words, WHOLE, &[]));
}

#[test]
fn a_silence_the_lyrics_have_moves_nothing() {
    let (lines, words) = song_with_an_interlude();
    let quiet: &[(u64, u64)] = &[(35_000, 64_500)];
    assert_eq!(times_with(&lines, &words, WHOLE, quiet), times_with(&lines, &words, WHOLE, &[]));
    // Nor with a line stamped too early, inside it, when the next ones keep their offset.
    let mut early = lines.clone();
    early[8].timestamp_ms = Some(40_000);
    let words: Vec<Word> = words.into_iter().filter(|w| !(66_000..68_000).contains(&w.start_ms)).collect();
    assert_eq!(times_with(&early, &words, WHOLE, quiet), times_with(&early, &words, WHOLE, &[]));
}

#[test]
fn long_lyrics_are_split_in_no_time() {
    // 20 minutes, 2,000 lines, and as many offsets as lines; each once, or half of them twice. Some 20 ms
    // optimised; the bound is for a slow machine and an unoptimised build, and what grew with the cube of
    // the lines is far past it.
    for texts in [2_000, 1_500] {
        long_lyrics_of(texts);
    }
}

fn long_lyrics_of(texts: usize) {
    let lines = lyrics(&(0..2_000).map(|i| (500 * i as u64 + 1_000, i % texts)).collect::<Vec<_>>());
    let anchors = anchors_at(&lines, |i| Some(45 * i as i64));
    let words: Vec<Word> = anchors.iter().map(|a| word("zzz", a.audio_ms)).collect();
    let audio = HeardAudio { duration_ms: 1_200_000, covered: &[(0, 1_200_000)], words: &words, quiet: &[] };
    let started = std::time::Instant::now();
    assert!(line_times(&lines, &anchors, &audio, None).is_some());
    assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
}

#[test]
fn lines_between_two_anchors_do_not_follow_what_was_heard_before_them() {
    // Three lines with another offset, too few for a section of their own while what follows them
    // was not transcribed: the lines nobody heard do not take it on the way.
    let lines = lines_every_4s(24);
    let mut words = sung_every_4s(0..3, 14_000);
    words.extend(sung_every_4s(12..24, 20_300));
    let covered = &[(0, 32_000), (70_000, 230_000)];
    let shown: Vec<Option<u64>> = lines.iter().map(|l| l.timestamp_ms.map(|t| t + 20_300)).collect();
    let offsets = offsets(&lines, &times_after(&lines, &words, covered, Some(&shown)).unwrap());
    assert_near(&offsets, 0..3, 14_000);
    assert_near(&offsets, 3..24, 20_300);
}

#[test]
fn a_line_stamped_out_of_order_hides_no_scene() {
    // Line 18 is stamped at the start: it takes no line's place away.
    let mut lines = lines_every_4s(24);
    let anchors = anchors_at(&lines, |i| (i < 15).then_some(if i < 12 { 0 } else { 20_000 }));
    let whole = offsets_from(&lines, &anchors, &[], &[(0, 200_000)]);
    assert_near(&whole, 12..15, 20_000);
    lines[18].timestamp_ms = Some(0);
    let offsets = offsets_from(&lines, &anchors, &[], &[(0, 200_000)]);
    assert_eq!(offsets[..18], whole[..18]);
}

#[test]
fn a_quiet_span_is_a_pause_as_long_as_it_is_and_as_was_heard() {
    let voice = |covered, quiet| super::sections::Voice::new(&HeardAudio { duration_ms: 80_000, covered, words: &[], quiet });
    let whole = voice(&[(0, 80_000)], &[(40_000, 42_000)]);
    assert_eq!(whole.pause_before(42_000), 2_000);
    // A line that would start just before it has no time to be sung: it returns with the sound too.
    assert!(whole.returns(42_000, 39_600) && !whole.returns(42_000, 39_400));
    // Only its last 1.2 s were transcribed: less than any scene.
    let late = voice(&[(40_800, 80_000)], &[(30_000, 42_000)]);
    assert_eq!(late.pause_before(42_000), 1_200);
    assert!((30_000..42_000).step_by(100).all(|at| !late.returns(42_000, at)));
}

/// `line_times` over `anchors` with nothing heard but where it is quiet, all of it transcribed.
fn offsets_in_quiet(lines: &[LyricLine], anchors: &[Anchor], quiet: &[(u64, u64)]) -> Vec<i64> {
    let audio = HeardAudio { duration_ms: 230_000, covered: WHOLE, words: &[], quiet };
    offsets(lines, &line_times(lines, anchors, &audio, None).unwrap())
}

#[test]
fn a_line_just_before_the_silence_returns_with_the_sound() {
    // Line 9 would start 0.3 s before a silence of 4 s; the lines after it are heard 4.3 s late.
    let lines = lines_every_4s(20);
    let anchors = anchors_at(&lines, |i| (i != 9).then_some(if i < 9 { 0 } else { 4_300 }));
    assert_near(&offsets_in_quiet(&lines, &anchors, &[(40_300, 44_300)]), 9..20, 4_300);
}

#[test]
fn the_sound_returns_only_for_a_line_that_would_start_in_the_silence() {
    // A stray anchor (line 3) has line 10 start in the silence; the offset of its section does not.
    // The return of the sound at 64 s says nothing of the scene the last lines were heard after.
    let lines = lines_every_4s(24);
    let anchors = anchors_at(&lines, |i| match i {
        3 => Some(17_000),
        0..=8 => Some(0),
        9..=13 => None,
        _ => Some(20_000 + if i % 2 == 0 { 100 } else { -100 }),
    });
    let quiet: &[(u64, u64)] = &[(60_000, 64_000)];
    assert_eq!(offsets_in_quiet(&lines, &anchors, quiet), offsets_in_quiet(&lines, &anchors, &[]));
}

#[test]
fn an_anchor_that_disagrees_with_its_section_holds_no_line() {
    // Lines 9 to 13 were not heard, but for a stray anchor at line 10. They were shown with the
    // second offset, and stay there.
    let lines = lines_every_4s(20);
    let anchors = anchors_at(&lines, |i| match i {
        0..=8 => Some(0),
        10 => Some(9_000),
        9..=13 => None,
        _ => Some(20_000),
    });
    let shown: Vec<Option<u64>> = lines.iter().map(|l| l.timestamp_ms.map(|t| t + 20_000)).collect();
    let audio = HeardAudio { duration_ms: 230_000, covered: &[(0, 37_000), (52_000, 54_000), (79_000, 230_000)], ..Default::default() };
    let offsets = offsets(&lines, &line_times(&lines, &anchors, &audio, Some(&shown)).unwrap());
    assert_near(&offsets, 0..9, 0);
    assert_near(&offsets, 9..20, 20_000);
}

/// Three lines of a chorus heard again past the end of the lyrics, and not where they have it: only the
/// song repeats it, and no line comes after them to tell.
#[test]
fn a_chorus_repeated_past_the_lyrics_makes_no_section() {
    let text = |i: u64| if i >= 15 { i - 12 } else { i } as usize;
    let lines = lyrics(&(0..18).map(|i| (4_000 * i, text(i))).collect::<Vec<_>>());
    let anchors = anchors_at(&lines, |i| match i { ..=12 => Some(0), 15.. => Some(26_500), _ => None });
    assert_near(&offsets_from(&lines, &anchors, &[], WHOLE), 0..18, 0);
}

/// Three lines of a chorus sung in a scene of their own, between two others: the texts are repeated, but
/// no other line with them is sung there by the offsets around.
#[test]
fn a_chorus_nothing_else_explains_makes_a_section() {
    let text = |i: u64| if (8..11).contains(&i) { i - 6 } else { i } as usize;
    let lines = lyrics(&(0..18).map(|i| (4_000 * i, text(i))).collect::<Vec<_>>());
    let anchors = anchors_at(&lines, |i| Some(match i { 0..8 => 0, 8..11 => 30_000, _ => 60_000 }));
    let offsets = |covered: &[(u64, u64)]| offsets_from(&lines, &anchors, &[], covered);
    let all = offsets(WHOLE);
    assert_near(&all, 0..8, 0);
    assert_near(&all, 8..11, 30_000);
    assert_near(&all, 11..18, 60_000);
    // Until everything was heard, what would explain it may still come.
    assert!(offsets(&[(0, 200_000)])[8..11].iter().all(|o| *o != 30_000));
}

/// Eight lines of a chorus heard where others with their words are sung: another repetition of it, line by
/// line or two lines in one.
#[test]
fn a_chorus_another_line_explains_makes_no_section() {
    let text = |of: &[usize]| of.iter().map(|&t| made_up(t).join(" ")).collect::<Vec<_>>().join(" ");
    let one_by_one = |from: u64| (0..8).map(|i| line(&text(&[i]), Some(from + 2_000 * i as u64))).collect::<Vec<_>>();
    let in_pairs = |from: u64| (0..4).map(|i| line(&text(&[2 * i, 2 * i + 1]), Some(from + 4_000 * i as u64))).collect::<Vec<_>>();
    let verse = |of: usize, at: u64| vec![line(&text(&[of]), Some(at)), line(&text(&[of + 1]), Some(at + 4_000))];
    for again in [one_by_one(24_000), in_pairs(24_000)] {
        let lines = [one_by_one(0), verse(10, 16_000), again, one_by_one(40_000), verse(20, 56_000)].concat();
        let last = lines.len() - 10;
        // Each line of the last repetition was taken for the one before, 16 s earlier.
        let anchors = anchors_at(&lines, |i| (!(10..last).contains(&i)).then_some(if (last..last + 8).contains(&i) { -16_000 } else { 0 }));
        assert_near(&offsets_from(&lines, &anchors, &[], WHOLE), 0..lines.len(), 0);
    }
}

/// A verse of eight lines sung twice, at 10 s and, with one more word in each line, at 58 s, and four other
/// lines after each.
fn a_verse_sung_twice() -> Vec<LyricLine> {
    let mut lines = lyrics(&(0..24).map(|i| (10_000 + 4_000 * i, if (12..20).contains(&i) { i - 12 } else { i } as usize)).collect::<Vec<_>>());
    for (i, line) in lines[12..20].iter_mut().enumerate() {
        line.text += &format!(" {}", made_up(100 + i)[0]);
    }
    lines
}

/// Each line `by(line)` ms after its LRC time.
fn shown_by(lines: &[LyricLine], by: impl Fn(usize) -> u64) -> Vec<Option<u64>> {
    lines.iter().enumerate().map(|(i, l)| l.timestamp_ms.map(|t| t + by(i))).collect()
}

fn offsets_after(lines: &[LyricLine], anchors: &[Anchor], covered: &[(u64, u64)], shown: &[Option<u64>]) -> Vec<i64> {
    let audio = HeardAudio { duration_ms: 230_000, covered, ..Default::default() };
    offsets(lines, &line_times(lines, anchors, &audio, Some(shown)).unwrap())
}

/// The second time was taken for the first: both are sung where it was heard, one as shown and one 48 s
/// later.
#[test]
fn a_verse_that_explains_two_places_leaves_the_lines_as_shown() {
    let lines = a_verse_sung_twice();
    let covered: &[(u64, u64)] = &[(56_000, 120_000)];
    let shown = shown_by(&lines, |_| 0);
    let verse = anchors_at(&lines, |i| (i < 8).then_some(48_000));
    assert_near(&offsets_after(&lines, &verse, covered, &shown), 0..24, 0);
    // A line heard where neither place has it tells nothing.
    let and_a_stray = anchors_at(&lines, |i| match i { ..=7 => Some(48_000), 9 => Some(30_000), _ => None });
    assert_near(&offsets_after(&lines, &and_a_stray, covered, &shown), 0..24, 0);
    // The line after it, heard after it, is one more, and only the other place has it.
    let and_a_line = anchors_at(&lines, |i| (i < 9).then_some(48_000));
    assert_near(&offsets_after(&lines, &and_a_line, covered, &shown), 0..24, 48_000);
    // With the whole track heard, what was shown tells nothing.
    assert_eq!(offsets_after(&lines, &verse, WHOLE, &shown), offsets_from(&lines, &verse, &[], WHOLE));
}

#[test]
fn a_verse_after_a_scene_moves_only_what_is_after_it() {
    // 30 s of a scene before the second time, which nothing sung as shown explains.
    let lines = a_verse_sung_twice();
    let anchors = anchors_at(&lines, |i| if i < 12 { Some(0) } else { (i < 20).then_some(30_000) });
    let offsets = offsets_after(&lines, &anchors, &[(0, 124_000)], &shown_by(&lines, |_| 0));
    assert_near(&offsets, 0..12, 0);
    assert_near(&offsets, 12..24, 30_000);
}

/// The first answer had cut lines 8 to 11, all shown where line 7 is, and put a chorus sung twice one time
/// too early: each line of it was heard where the other time is shown.
#[test]
fn lines_shown_one_on_top_of_the_other_hold_no_place() {
    let lines = lyrics(&(0..20).map(|i| (4_000 + 4_000 * i, if i >= 16 { i - 4 } else { i } as usize)).collect::<Vec<_>>());
    let shown: Vec<Option<u64>> = lines.iter().map(|l| l.timestamp_ms.map(|t| if t < 52_000 { t.min(32_000) } else { t - 16_000 })).collect();
    let anchors = anchors_at(&lines, |i| (i < 8 || (12..16).contains(&i)).then_some(0));
    assert_near(&offsets_after(&lines, &anchors, &[(0, 70_000)], &shown), 0..20, 0);
    // A line without a time between them changes nothing.
    let with_empty = |i: usize| [Some(i), None];
    let all: Vec<Option<usize>> = (0..20).flat_map(with_empty).collect();
    let lines: Vec<LyricLine> = all.iter().map(|i| i.map_or(line("", None), |i| lines[i].clone())).collect();
    let shown: Vec<Option<u64>> = all.iter().map(|i| shown[(*i)?]).collect();
    let anchors: Vec<Anchor> = anchors.iter().map(|a| Anchor { line: a.line * 2, ..a.clone() }).collect();
    let audio = HeardAudio { duration_ms: 230_000, covered: &[(0, 70_000)], ..Default::default() };
    let times = line_times(&lines, &anchors, &audio, Some(&shown)).unwrap();
    assert_eq!(times, lines.iter().map(|l| l.timestamp_ms).collect::<Vec<_>>());
}

#[test]
fn a_last_line_shown_in_the_silence_waits_for_the_sound() {
    let (lines, words) = clip_that_ends_after_a_silence();
    let shown = times_of(&lines, &words, &[(100_000, 200_000)]).unwrap();
    let covered: &[(u64, u64)] = &[(100_000, 230_000)];
    let words = heard_in(&words, covered);
    let audio = HeardAudio { duration_ms: 230_000, covered, words: &words, quiet: THIRD_SCENE };
    let times = line_times(&lines, &word_anchors(&lines, &words), &audio, Some(&shown)).unwrap();
    assert_eq!((shown[24].map(|t| t / 1_000), times[24]), (Some(201), Some(206_000)));
}

/// Lines 9 on were shown 20 s late, where nothing was heard, and the only anchor there agrees with no place.
#[test]
fn an_anchor_of_no_place_does_not_hold_the_shown_one() {
    let lines = lines_every_4s(20);
    let anchors = anchors_at(&lines, |i| match i { 0..=8 => Some(0), 10 => Some(9_000), _ => None });
    let shown = shown_by(&lines, |i| if i < 9 { 0 } else { 20_000 });
    assert_near(&offsets_after(&lines, &anchors, &[(0, 100_000)], &shown), 0..20, 0);
}

/// Two runs of lines would move: the verse, heard where the second time is shown, stays; the lines after it,
/// heard where nothing is, go. The audio between line 3 and the end of the verse may not have been heard yet.
#[test]
fn each_run_of_lines_stays_or_goes_on_its_own() {
    let mut lines = lyrics(&(0..28).map(|i| (10_000 + 4_000 * i, if (16..24).contains(&i) { i - 8 } else { i } as usize)).collect::<Vec<_>>());
    for (i, line) in lines[16..24].iter_mut().enumerate() {
        line.text += &format!(" {}", made_up(100 + i)[0]);
    }
    let anchors = anchors_at(&lines, |i| match i { 0..=3 => Some(0), 8..=15 => Some(57_000), 24.. => Some(80_000), _ => None });
    let shown = shown_by(&lines, |i| if i < 8 { 0 } else { 25_000 });
    for covered in [&[(0, 200_000)][..], &[(0, 30_000), (70_000, 200_000)]] {
        let offsets = offsets_after(&lines, &anchors, covered, &shown);
        assert_near(&offsets, 0..8, 0);
        assert_near(&offsets, 8..20, 25_000);
        assert_near(&offsets, 20..28, 80_000);
    }
}

/// The line shown where another was heard has two of its five words.
#[test]
fn a_shown_line_explains_only_what_was_heard_of_the_other() {
    let mut lines = lines_every_4s(24);
    for (i, line) in lines[12..20].iter_mut().enumerate() {
        let (own, other) = (made_up(12 + i), made_up(i));
        line.text = [&other[0], &own[1], &other[2], &own[3], &own[4]].map(String::as_str).join(" ");
    }
    let shown = shown_by(&lines, |_| 0);
    let mut anchors = anchors_at(&lines, |i| (i < 8).then_some(48_000));
    let covered: &[(u64, u64)] = &[(46_000, 120_000)];
    assert_near(&offsets_after(&lines, &anchors, covered, &shown), 0..24, 48_000);
    // Only two words were heard: they may be of either.
    anchors.iter_mut().for_each(|a| a.score = 0.4);
    assert_near(&offsets_after(&lines, &anchors, covered, &shown), 0..24, 0);
}

/// Times that are not of these lines tell nothing.
#[test]
fn shown_times_that_lack_a_line_are_of_other_lyrics() {
    let lines = a_verse_sung_twice();
    let verse = anchors_at(&lines, |i| (i < 8).then_some(48_000));
    let mut shown = shown_by(&lines, |_| 0);
    shown[5] = None;
    assert_near(&offsets_after(&lines, &verse, &[(56_000, 120_000)], &shown), 0..24, 48_000);
}
