//! Kana in Hepburn, a long vowel written as its kana are ("toukyou"), as song lyrics are.

/// Two kana that are one syllable, before each of them alone.
const PAIRS: &[(&str, &str)] = &[
    ("キャ", "kya"), ("キュ", "kyu"), ("キョ", "kyo"), ("シャ", "sha"), ("シュ", "shu"), ("ショ", "sho"), ("シェ", "she"),
    ("チャ", "cha"), ("チュ", "chu"), ("チョ", "cho"), ("チェ", "che"), ("ニャ", "nya"), ("ニュ", "nyu"), ("ニョ", "nyo"),
    ("ヒャ", "hya"), ("ヒュ", "hyu"), ("ヒョ", "hyo"), ("ミャ", "mya"), ("ミュ", "myu"), ("ミョ", "myo"),
    ("リャ", "rya"), ("リュ", "ryu"), ("リョ", "ryo"), ("ギャ", "gya"), ("ギュ", "gyu"), ("ギョ", "gyo"),
    ("ジャ", "ja"), ("ジュ", "ju"), ("ジョ", "jo"), ("ジェ", "je"), ("ヂャ", "ja"), ("ヂュ", "ju"), ("ヂョ", "jo"),
    ("ビャ", "bya"), ("ビュ", "byu"), ("ビョ", "byo"), ("ピャ", "pya"), ("ピュ", "pyu"), ("ピョ", "pyo"),
    ("ファ", "fa"), ("フィ", "fi"), ("フェ", "fe"), ("フォ", "fo"), ("フュ", "fyu"), ("ティ", "ti"), ("テュ", "tyu"), ("トゥ", "tu"),
    ("ディ", "di"), ("デュ", "dyu"), ("ドゥ", "du"), ("ウィ", "wi"), ("ウェ", "we"), ("ウォ", "wo"), ("イェ", "ye"),
    ("ヴァ", "va"), ("ヴィ", "vi"), ("ヴェ", "ve"), ("ヴォ", "vo"), ("ツァ", "tsa"), ("ツィ", "tsi"), ("ツェ", "tse"), ("ツォ", "tso"),
    ("クァ", "kwa"), ("クィ", "kwi"), ("クェ", "kwe"), ("クォ", "kwo"), ("グァ", "gwa"),
];

fn syllable(kana: char) -> Option<&'static str> {
    Some(match kana {
        'ア' | 'ァ' => "a", 'イ' | 'ィ' => "i", 'ウ' | 'ゥ' => "u", 'エ' | 'ェ' => "e", 'オ' | 'ォ' => "o",
        'カ' | 'ヵ' => "ka", 'キ' => "ki", 'ク' => "ku", 'ケ' | 'ヶ' => "ke", 'コ' => "ko",
        'サ' => "sa", 'シ' => "shi", 'ス' => "su", 'セ' => "se", 'ソ' => "so",
        'タ' => "ta", 'チ' => "chi", 'ツ' => "tsu", 'テ' => "te", 'ト' => "to",
        'ナ' => "na", 'ニ' => "ni", 'ヌ' => "nu", 'ネ' => "ne", 'ノ' => "no",
        'ハ' => "ha", 'ヒ' => "hi", 'フ' => "fu", 'ヘ' => "he", 'ホ' => "ho",
        'マ' => "ma", 'ミ' => "mi", 'ム' => "mu", 'メ' => "me", 'モ' => "mo",
        'ヤ' | 'ャ' => "ya", 'ユ' | 'ュ' => "yu", 'ヨ' | 'ョ' => "yo",
        'ラ' => "ra", 'リ' => "ri", 'ル' => "ru", 'レ' => "re", 'ロ' => "ro",
        'ワ' | 'ヮ' => "wa", 'ヰ' => "i", 'ヱ' => "e", 'ヲ' => "wo", 'ン' => "n",
        'ガ' => "ga", 'ギ' => "gi", 'グ' => "gu", 'ゲ' => "ge", 'ゴ' => "go",
        'ザ' => "za", 'ジ' => "ji", 'ズ' => "zu", 'ゼ' => "ze", 'ゾ' => "zo",
        'ダ' => "da", 'ヂ' => "ji", 'ヅ' => "zu", 'デ' => "de", 'ド' => "do",
        'バ' => "ba", 'ビ' => "bi", 'ブ' => "bu", 'ベ' => "be", 'ボ' => "bo",
        'パ' => "pa", 'ピ' => "pi", 'プ' => "pu", 'ペ' => "pe", 'ポ' => "po", 'ヴ' => "vu",
        _ => return None,
    })
}

fn to_katakana(ch: char) -> char {
    match ch {
        'ぁ'..='ゖ' | 'ゝ' | 'ゞ' => char::from_u32(ch as u32 + 0x60).unwrap_or(ch),
        _ => ch,
    }
}

/// The voiced one of a kana, for the mark that repeats it so (ゞ).
fn voiced(kana: char) -> char {
    match kana {
        'カ'..='ヂ' if (kana as u32) % 2 == 1 => char::from_u32(kana as u32 + 1).unwrap_or(kana),
        'ツ' | 'テ' | 'ト' | 'ハ' | 'ヒ' | 'フ' | 'ヘ' | 'ホ' => char::from_u32(kana as u32 + 1).unwrap_or(kana),
        _ => kana,
    }
}

/// `text` with its kana, in either form, in Latin letters; what is not kana stays.
pub fn romaji(text: &str) -> String {
    let mut kana: Vec<char> = Vec::new();
    for ch in text.chars().map(to_katakana) {
        kana.push(match (ch, kana.last()) {
            ('ヽ', Some(&before)) => before,
            ('ヾ', Some(&before)) => voiced(before),
            _ => ch,
        });
    }
    let mut out = String::new();
    let mut doubled = false;
    let mut at = 0;
    while at < kana.len() {
        let ch = kana[at];
        if ch == 'ッ' {
            doubled = true;
            at += 1;
            continue;
        }
        if ch == 'ー' {
            if let Some(vowel) = out.chars().last().filter(|last| "aiueo".contains(*last)) {
                out.push(vowel);
            }
            at += 1;
            continue;
        }
        let pair = PAIRS.iter().find(|(pair, _)| pair.chars().eq(kana[at..].iter().copied().take(2)));
        let (read, took) = match (pair, syllable(ch)) {
            (Some((_, read)), _) => (*read, 2),
            (None, Some(read)) => (read, 1),
            (None, None) => {
                out.push(ch);
                (doubled, at) = (false, at + 1);
                continue;
            }
        };
        let first = read.chars().next().unwrap_or_default();
        // The doubled consonant of "ch" is written "t"; before a vowel there is none (a cry cut short).
        if doubled && !"aiueon".contains(first) {
            out.push(if first == 'c' { 't' } else { first });
        }
        // "n" and then a vowel would be read as one syllable (今夜, "kon'ya").
        if at > 0 && kana[at - 1] == 'ン' && "aiueoy".contains(first) {
            out.push('\'');
        }
        out.push_str(read);
        (doubled, at) = (false, at + took);
    }
    out
}
