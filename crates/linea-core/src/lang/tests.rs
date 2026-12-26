use super::language_of;
use super::romanize::{applies, romanize_line, romanize_lines};
use crate::types::LyricLine;

#[test]
fn language_from_lyrics() {
    let cases: [(&[&str], &str); 7] = [
        (&["너를 처음 만난 그날 밤", "내 마음은 하늘을 날았어"], "ko"),
        (&["君と見た夜空を忘れない", "あの日の約束を"], "ja"),
        // More kanji than kana: still Japanese.
        (&["永遠不変愛情世界時間空中", "夢の"], "ja"),
        (&["我们一起走过的那些年", "月光照亮回家的路"], "zh"),
        (&["Eu sei que vou te amar por toda a minha vida", "Não há saudade que não passe com você aqui"], "pt"),
        (&["Quiero bailar contigo toda la noche", "Y olvidar que el mundo se acaba mañana"], "es"),
        (&["I will always remember the night we met", "When the stars were shining over the town"], "en"),
    ];
    for (texts, expected) in cases {
        assert_eq!(language_of(texts), Some(expected), "{texts:?}");
    }
    // A song has the language of most of it, whatever it borrows.
    let english = "I will always remember the night we met when the stars were shining over the town";
    let chinese = ["我们一起走过的那些年", "月光照亮回家的路", "风吹过你的长发", "我还在原地等你"];
    let korean = ["너를 처음 만난 그날 밤", "내 마음은 하늘을 날았어"];
    assert_eq!(language_of(&[english, english, english, "사랑해"]), Some("en"), "one Korean line");
    assert_eq!(language_of(&[english, english, english, "愛してる"]), Some("en"), "one Japanese line");
    assert_eq!(language_of(&[&chinese[..], &["鮮の味"]].concat()), Some("zh"), "a の in Chinese");
    assert_eq!(language_of(&[korean[0], korean[1], english, "忘れない"]), Some("ko"), "Korean, with a chorus in English");
    assert_eq!(language_of(&["Eu sei que vou te amar por toda a minha vida", "Não há saudade que não passe com você aqui", "東京"]), Some("pt"));
    assert_eq!(language_of(&["Szeretlek téged, mint a nap a földet és az éjszaka csendes"]), None);
}

/// Each line as `language`'s lyrics have it.
fn reads(language: &str, cases: &[(&str, &str)]) {
    for (line, expected) in cases {
        assert_eq!(romanize_line(Some(language), line).as_deref(), Some(*expected), "{line}");
    }
}

#[test]
fn japanese_reads_with_the_dictionary() {
    reads("ja", &[
        ("今日は雨です", "kyou wa ame desu"),
        ("東京", "toukyou"),
        ("夜に走る", "yoru ni hashiru"),
        // One kanji, two readings.
        ("人が三人いる", "hito ga san nin iru"),
        ("二人で", "futari de"),
        ("一人きり", "hitori kiri"),
        ("3月の風", "sangatsu no kaze"),
        ("10年", "10 nen"),
    ]);
}

#[test]
fn japanese_particles_read_as_spoken() {
    reads("ja", &[("はな", "hana"), ("海へ行く", "umi e iku"), ("歌を歌う", "uta o utau"), ("こんにちは", "konnichiwa"), ("それでは", "soredewa"), ("部屋", "heya")]);
}

#[test]
fn japanese_endings_go_with_their_verb() {
    reads("ja", &[
        ("走った", "hashitta"),
        ("待って", "matte"),
        ("雨でした", "ame deshita"),
        ("食べませんでした", "tabemasen deshita"),
        ("行かなくちゃ", "ikanakucha"),
        ("愛してる", "aishiteru"),
        ("愛してるって言えなかった", "aishiteru tte ienakatta"),
        ("歌っている", "utatte iru"),
        ("飲んだ", "nonda"),
        ("行こう", "ikou"),
        ("忘れられない", "wasurerarenai"),
        ("高いです", "takai desu"),
        ("君なら", "kimi nara"),
        ("母さん", "kaasan"),
    ]);
}

#[test]
fn kana_reads_by_itself() {
    reads("ja", &[
        ("サラン", "saran"),
        ("ラーメン", "raamen"),
        ("コーヒー", "koohii"),
        ("ファンタジー", "fantajii"),
        ("マッチ", "matchi"),
        ("ねぇ", "nee"),
        ("あっ", "a"),
        ("ｶﾞﾗｽ", "garasu"),
        ("今夜", "kon'ya"),
        ("ちゃんと", "chanto"),
    ]);
}

/// A mark is of the kana before it, past other marks; after a number, or anything else, it is a dash.
#[test]
fn a_long_mark_after_a_number_is_a_dash() {
    for line in ["1ー2ー3", "3ー", "ー3", "3ﾞ", "12ｰー", "ーー"] {
        assert_eq!(romanize_line(Some("ja"), line), None, "{line}");
    }
    reads("ja", &[("3ーあ", "3ー a"), ("あーー3", "aaa 3"), ("東京ー", "toukyouu"), ("3ー月", "3ー tsuki")]);
}

/// A cry cut short has no sound of its own: with nothing else in the line, there is no reading under it.
#[test]
fn a_line_with_no_sound_has_no_reading() {
    for line in ["っ", "っ!", "ッ", "(っ)", "っ…っ", "oh っ"] {
        assert_eq!(romanize_line(Some("ja"), line), None, "{line}");
    }
    // Neither has one whose characters no table has.
    assert_eq!(romanize_line(Some("zh"), "\u{323AF}"), None);
    reads("ja", &[("あっ!", "a!"), ("っ、愛", "、ai")]);
}

/// Every short text of what tells a reader from another, in the lyrics of each language, and the longest lines.
#[test]
fn any_text_is_read_to_its_end() {
    let pieces = ["あ", "ッ", "愛", "3", "３", "ー", "ｰ", "ﾞ", "ﾟ", "a", "밟", "ㅋ", " "];
    let mut texts = vec![String::new()];
    let mut last = texts.clone();
    for _ in 0..3 {
        last = last.iter().flat_map(|text| pieces.iter().map(move |piece| format!("{text}{piece}"))).collect();
        texts.extend(last.iter().cloned());
    }
    for language in [Some("ja"), Some("zh"), None] {
        for text in &texts {
            romanize_line(language, text);
        }
    }
    const LONG: usize = 200_000;
    let began = std::time::Instant::now();
    for piece in ["1", "ー", "1ー", "ﾞ1"] {
        assert_eq!(romanize_line(Some("ja"), &piece.repeat(LONG)), None, "{piece}");
    }
    for (line, end) in [("あ".to_string() + &"ー".repeat(LONG), "aaa"), ("1".repeat(LONG) + "月", "gatsu"), ("っ".repeat(LONG) + "か", "kka")] {
        assert!(romanize_line(Some("ja"), &line).is_some_and(|read| read.ends_with(end)), "{end}");
    }
    assert!(began.elapsed().as_secs() < 20, "the time grows with the line, not with its square: {:?}", began.elapsed());
}

#[test]
fn han_reads_by_the_lyrics_language() {
    assert_eq!(romanize_line(Some("ja"), "永遠").as_deref(), Some("eien"), "a line of kanji alone, in Japanese lyrics");
    assert_eq!(romanize_line(Some("zh"), "永远").as_deref(), Some("yǒng yuǎn"));
    assert_eq!(romanize_line(Some("ko"), "愛 사랑").as_deref(), Some("愛 sarang"), "neither Japanese nor Chinese");
    assert_eq!(romanize_line(None, "愛"), None);
}

#[test]
fn hangul_and_kana_read_as_they_are_in_any_lyrics() {
    assert_eq!(romanize_line(Some("ja"), "サラン 사랑").as_deref(), Some("saran sarang"));
    assert_eq!(romanize_line(Some("en"), "I said 사랑").as_deref(), Some("I said sarang"));
    assert_eq!(romanize_line(Some("zh"), "鲜の味").as_deref(), Some("xiān no wèi"));
    assert_eq!(romanize_line(None, "사랑").as_deref(), Some("sarang"), "a language nobody knows");
}

#[test]
fn chinese_gets_toned_pinyin() {
    reads("zh", &[("你好世界", "nǐ hǎo shì jiè"), ("你好，世界", "nǐ hǎo，shì jiè"), ("爱", "ài"), ("愛", "ài"), ("3月", "3 yuè"), ("绿色", "lǜ sè")]);
}

#[test]
fn a_chinese_character_reads_as_its_phrase_does() {
    reads("zh", &[
        ("我走了", "wǒ zǒu le"),
        ("你了解我", "nǐ liǎo jiě wǒ"),
        ("忘不了", "wàng bù liǎo"),
        ("他在银行", "tā zài yín háng"),
        ("我们行走", "wǒ men xíng zǒu"),
        ("孩子长大了", "hái zi zhǎng dà le"),
        ("很长的路", "hěn cháng de lù"),
        ("我觉得快乐", "wǒ jué de kuài lè"),
        ("听音乐", "tīng yīn yuè"),
        ("慢慢地走", "màn màn de zǒu"),
        ("睡不着觉", "shuì bù zháo jiào"),
        ("大地", "dà dì"),
    ]);
    reads("zh", &[("看著你", "kàn zhe nǐ"), ("看着你", "kàn zhe nǐ"), ("長大", "zhǎng dà"), ("長髮", "cháng fà")]);
}

/// One list for both ways of writing: a phrase is found however the lyrics have it.
#[test]
fn a_phrase_is_found_in_traditional_characters_too() {
    reads("zh", &[
        ("哪吒", "né zhā"),
        ("乾坤", "qián kūn"),
        ("朗朗乾坤", "lǎng lǎng qián kūn"),
        ("扭轉乾坤", "niǔ zhuǎn qián kūn"),
        ("睡不著", "shuì bù zháo"),
        ("睡不着", "shuì bù zháo"),
        ("別著急", "bié zháo jí"),
        ("著名", "zhù míng"),
        // What only the traditional one was there for, with a rarer reading, says nothing of the simplified one.
        ("应征", "yìng zhēng"),
        ("應徵", "yìng zhēng"),
        ("特徵", "tè zhēng"),
        ("拚命", "pīn mìng"),
        ("拼命", "pīn mìng"),
    ]);
}

#[test]
fn korean_applies_the_sound_rules() {
    reads("ko", &[
        ("한국어", "hangugeo"),
        ("종로", "jongno"),
        ("신라", "silla"),
        ("좋고", "joko"),
        ("너로", "neoro"),
        ("가득해", "gadeukae"),
        ("백마", "baengma"),
        ("왕십리", "wangsimni"),
        ("별내", "byeollae"),
        ("해돋이", "haedoji"),
        ("같이", "gachi"),
        ("굳히다", "guchida"),
        ("놓다", "nota"),
        ("잡혀", "japyeo"),
        ("낳지", "nachi"),
        ("압구정", "apgujeong"),
        ("좋아", "joa"),
        ("많아", "mana"),
        ("싫어", "sireo"),
        ("없어", "eopseo"),
        ("있는", "inneun"),
        ("읽고", "ilgo"),
        ("읽는", "ingneun"),
        ("앉아", "anja"),
        ("못해", "motae"),
        ("밖에", "bakke"),
        ("설날", "seollal"),
        ("꽃잎", "kkonnip"),
        ("사랑을", "sarangeul"),
        ("전화", "jeonhwa"),
        ("밝히다", "balkida"),
        // 밟다 alone says the ㅂ of its ㄼ, and only before a consonant.
        ("밟아", "balba"),
        ("밟으면", "balbeumyeon"),
        ("밟다", "bapda"),
        ("밟고", "bapgo"),
        ("밟는", "bamneun"),
        ("밟히다", "balpida"),
        ("짓밟", "jitbap"),
        ("넓다", "neolda"),
        ("ㅋㅋ", "kk"),
    ]);
    reads("ko", &[("너를 처음 만난 그날 밤", "neoreul cheoeum mannan geunal bam")]);
}

#[test]
fn what_is_not_read_stays() {
    reads("ko", &[("사랑 love 해", "sarang love hae"), ("사랑해yo!", "saranghae yo!"), ("(사랑)", "(sarang)"), ("3시", "3 si")]);
    reads("ja", &[("恋のLove song", "koi no Love song"), ("君、僕", "kimi、boku"), ("100% 勇気", "100% yuuki")]);
    for (language, line) in [("en", "I will remember"), ("ko", "I will remember"), ("ja", "La la la - 1, 2, 3"), ("es", "¿Dónde estás?"), ("ja", ""), ("ja", "ー")] {
        assert_eq!(romanize_line(Some(language), line), None, "{line}");
    }
}

#[test]
fn lines_are_read_by_their_id() {
    let line = |id: &str, text: &str| LyricLine { id: id.into(), text: text.into(), timestamp_ms: None, is_instrumental: false, words: vec![] };
    let mut lines = vec![line("a", "君と見た夜空"), line("b", "oh yeah"), line("c", ""), line("d", "永遠")];
    lines.push(LyricLine { is_instrumental: true, ..line("e", "間奏") });
    assert!(applies(&lines));
    let read = romanize_lines(&lines);
    assert_eq!(read.iter().map(|(id, text)| (id.as_str(), text.as_str())).collect::<Vec<_>>(), [("a", "kimi to mita yozora"), ("d", "eien")]);
    // What is only said of the music counts for none of it: not to know the language, nor that there is something to read.
    let said = |text: &str| LyricLine { is_instrumental: true, ..line("m", text) };
    assert!(!applies(&[line("a", "I will remember"), said("間奏")]));
    let chinese = [said("ピアノのソロがここからはじまる"), line("a", "永远")];
    assert_eq!(romanize_lines(&chinese).get("a").map(String::as_str), Some("yǒng yuǎn"));
    assert!(!applies(&[line("a", "I will remember")]) && romanize_lines(&[line("a", "I will remember")]).is_empty());
}
