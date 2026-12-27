use super::*;

/// Invented names, one for each script, and the words they are made of.
const NAMES: [(&str, &[&str]); 12] = [
    ("Coração d'Água", &["coracao", "dagua"]),
    ("푸른 바다의 노래", &["푸른", "바다의", "노래"]),
    ("青いガラスの海", &["青いガラスの海"]),
    ("ブルー・スカイ 2", &["ブルー", "スカイ", "2"]),
    ("藍色的海", &["蓝色的海"]),
    ("Стеклянный ёж", &["стеклянныи", "еж"]),
    ("أُغنيةُ البحرِ", &["اغنيه", "البحر"]),
    ("Γυάλινος Ήλιος", &["γυαλινοσ", "ηλιοσ"]),
    ("שִׁיר הַיָּם", &["שיר", "הים"]),
    ("ทะเลแก้ว", &["ทะเลแก้ว"]),
    ("नीला सागर ज़िंदगी", &["नीला", "सागर", "जिंदगी"]),
    ("Smørrebrød Łódź STRASSE straße", &["smorrebrod", "lodz", "strasse", "strasse"]),
];

#[test]
fn a_name_has_its_words_in_any_script() {
    for (name, expected) in NAMES {
        // Hindi's dot below is dropped, and Thai's marks are written as Unicode takes them apart.
        let expected: Vec<String> = expected.iter().map(|word| fold(word)).collect();
        assert_eq!(words(name), expected, "{name}");
    }
}

#[test]
fn letters_with_marks_are_never_cut() {
    // The virama and the tone marks are no letters, and are inside of the words.
    assert_eq!(words("हिन्दी").len(), 1);
    assert_eq!(tokens("แก้ว"), ["แ", "ก้", "ว"]);
    // Hangul comes back whole, and the kana keep their voicing.
    assert_eq!(words("노래"), ["노래"]);
    assert_eq!(tokens("がぎ"), ["が", "ぎ"]);
    assert_ne!(words("かき"), words("がき"));
    // Decomposed (as a Mac writes file names) is the same as composed.
    assert_eq!(words(&"노래 が é".nfd().collect::<String>()), words("노래 が é"));
}

#[test]
fn a_script_with_no_spaces_is_one_word_and_a_token_a_letter() {
    assert_eq!(words("YOASOBI「夜の海」MV"), ["yoasobi", "夜の海", "mv"]);
    assert_eq!(tokens("夜の海 blue"), ["夜", "の", "海", "blue"]);
}

#[test]
fn the_same_name_however_it_is_written() {
    for (left, right) in [
        ("푸른 바다", "푸른바다"), ("藍色的海", "蓝色的海"), ("青い ガラス", "青いガラス"), ("ﾌﾞﾙｰ", "ブルー"), ("ＢＬＵＥ", "blue"), ("Tate Mc Rae", "Tate McRae"),
        ("ΉΛΙΟΣ", "ήλιος"), ("ЁЖ", "еж"), ("شَمس", "شمس"), ("Işık", "ISIK"), ("!!!", "!!!"), ("\u{202b}شمس\u{202c}", "شمس"),
    ] {
        assert!(same_name(left, right), "{left} {right}");
    }
    for (left, right) in [("", ""), ("!!!", "???"), ("푸른 바다", "푸른 하늘"), ("か", "が"), ("海", "")] {
        assert!(!same_name(left, right), "{left} {right}");
    }
}

#[test]
fn names_are_about_the_same_by_whole_words() {
    for (left, right) in [("藍海樂隊 Blue Sea", "蓝海乐队"), ("青いガラスの海 (MV)", "青いガラスの海"), ("Madonna & Sabrina - Bring Your Love", "Bring Your Love"), ("푸른밤 (BlueNight)", "BlueNight")] {
        assert!(names_overlap(left, right) && names_overlap(right, left), "{left} {right}");
    }
    // Two singers with a surname in common, two songs with a letter in common, and two words within others.
    for (left, right) in [("王海", "王月"), ("海の歌", "山の声"), ("海", "海の歌"), ("ทะเล", "ภูเขา"), ("Море", "Горе"), ("", "Blue")] {
        assert!(!names_overlap(left, right) && !names_overlap(right, left), "{left} {right}");
    }
}

#[test]
fn only_names_that_share_a_script_can_be_told_apart() {
    for (left, right) in [("BlueNight", "푸른밤"), ("Kenji Aoi", "青井健二"), ("Vera", "Вера"), ("Ήλιος", "Ilios"), ("푸른밤", "青い夜")] {
        assert!(!comparable(left, right), "{left} {right}");
    }
    for (left, right) in [("BlueNight", "RedDay"), ("青井", "アオイ"), ("푸른밤 (BlueNight)", "RedDay"), ("311", "푸른밤")] {
        assert!(comparable(left, right), "{left} {right}");
    }
}

#[test]
fn a_title_is_found_in_what_is_sung() {
    // With an ending glued on, inside a line with no spaces, by its words.
    for (title, text) in [("바다", "푸른 바다를 봐"), ("ガラスの海", "君とガラスの海へ行く"), ("ทะเล", "ฉันรักทะเลสีคราม"), ("Glass Sea", "a glass\nsea of mine"), ("10:35", "nothing")] {
        assert_eq!(recall(title, text), 1.0, "{title}");
    }
    // Most kana are in any Japanese text.
    assert_eq!(recall("海の声", "山のうえで空を見る"), 0.0);
    assert_eq!(recall("Glass Sea", "vidro e mar"), 0.0);
    assert_eq!(recall("Море", "горе луковое"), 0.0);
}

#[test]
fn two_songs_of_one_language_do_not_share_their_text() {
    let (one, other) = ("君の声が聞こえる夜に\n僕は海を見ていた", "空のうえで鳥が歌う\n朝の光を待っている");
    assert!(overlap(one, other) < 0.1, "{}", overlap(one, other));
    assert_eq!(overlap(one, one), 1.0);
    assert_eq!(overlap("藍色的海", "蓝色的海"), 1.0);
    assert_eq!(overlap(one, ""), 0.0);
}

#[test]
fn a_name_is_in_a_text_by_its_whole_words() {
    assert!(has_name("RAYE - Click Clack Symphony.", "raye"));
    assert!(has_name("青井健二「夜」", "青井健二"));
    assert!(!has_name("Genius of Love", "IU"));
    assert!(!has_name("Anything", "!!!"));
}

#[test]
fn only_the_marks_a_script_may_leave_out_are_taken_off() {
    assert_eq!(without_marks("أنتِ في حياتي").as_deref(), Some("انت في حياتي"));
    assert_eq!(without_marks("שָׁלוֹם").as_deref(), Some("שלום"));
    for title in ["Déjà Vu", "Мой край", "ガラス", "밤편지", "انت"] {
        assert_eq!(without_marks(title), None, "{title}");
    }
}

#[test]
fn a_text_is_in_the_script_of_most_of_its_words() {
    assert_eq!(main_script("夜の海へ oh yeah"), main_script("藍色"));
    assert_eq!(main_script("oh yeah 夜"), main_script("blue"));
    assert_ne!(main_script("푸른밤"), main_script("夜"));
    assert_eq!(main_script("12:30 …"), None);
}

/// "rebecca" is written so by YouTube Music (2026-12-27), with three characters nobody sees.
#[test]
fn what_nobody_sees_is_no_part_of_a_name() {
    for (name, seen) in [
        ("rebecca\u{2063}\u{2064}\u{2063}", "rebecca"), ("\u{FEFF}Mara\u{200B} Vale\u{2060} ", "Mara Vale"), ("Mara\u{200D}Vale\u{200C}", "MaraVale"), ("co\u{AD}op", "coop"), ("\u{2063}", ""),
        ("하늘\u{200B}소년", "하늘소년"),
    ] {
        assert_eq!(visible(name), seen, "{name:?}");
    }
}

#[test]
fn a_joiner_that_shapes_what_is_written_stays() {
    // An emoji of several, a flag, a colour; Persian, Hindi, Sinhala; and the marks of direction.
    for name in ["👩\u{200D}🚀 Mara", "🏳\u{FE0F}\u{200D}🌈", "🏴\u{E0067}\u{E0062}\u{E007F}", "👍🏽", "❤\u{FE0F}\u{200D}🔥", "می\u{200C}خواهم", "क्\u{200D}ष", "ක්\u{200D}රි", "\u{200F}أغنية\u{200F}"] {
        assert_eq!(visible(name), name, "{name:?}");
    }
}

#[test]
fn two_texts_share_the_same_however_hangul_is_spaced() {
    let (one, other) = ("푸른 바다 위를 걸어가는 너의 노래 소리가 들려", "푸른바다 위를걸어가는 너의노래 소리가들려");
    assert_eq!(overlap(one, other), 1.0);
    assert!(overlap(one, "비누 가게 앞에 초콜릿을 파는 사람과 세탁소의 불빛") < 0.1);
}
