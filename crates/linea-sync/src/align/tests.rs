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
    assert_eq!(line_times(&lines, &stray), line_times(&lines, &good));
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
    let times = line_times(&lines, &anchors).expect("sections trust");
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
    assert_eq!(line_times(&lines, &[]), None);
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
    let times = line_times(&lines, &anchors).expect("trusted");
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
    let times = line_times(&lines, &anchors).expect("whole-song gate trusts");
    assert_eq!(times, vec![Some(10_500), Some(50_500), Some(90_500), Some(130_500)]);
}

#[test]
fn line_times_are_none_when_nothing_trusts() {
    let lines = vec![line("line a", Some(10_000)), line("line b", Some(14_000))];
    assert_eq!(line_times(&lines, &[anchor(0, 10_000, 500)]), None);
}

#[test]
fn unsynced_lines_before_the_first_anchor_stay_none() {
    let lines = vec![line("mmm nnn", None), line("alpha bravo", None), line("echo foxtrot", None)];
    let words = vec![word("alpha", 10_000), word("bravo", 10_500), word("echo", 18_000), word("foxtrot", 18_500)];
    assert_eq!(align_unsynced(&lines, &words), vec![None, Some(10_000), Some(18_000)]);
}
