//! The language of the lyrics, which the speech model is told on every request (spec 4.4): the
//! script decides first, then `whatlang` (trigrams). Japanese with many kanji reads as Mandarin to
//! `whatlang`, so any kana means Japanese before it is asked.

use whatlang::Lang;

use crate::align::LyricLine;

fn is_kana(c: char) -> bool {
    matches!(c as u32,
        0x3041..=0x3096 | 0x309D..=0x309F // Hiragana
        | 0x30A1..=0x30FA | 0x30FD..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D) // Katakana
}

fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7A3 | 0x1100..=0x11FF | 0x3131..=0x318E)
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF)
}

/// One of the 14 languages of the speech model (`ar de el en es fr it ja ko nl pl pt vi zh`):
/// any kana gives `ja`, any Hangul `ko`, Han without either `zh`; the rest is `whatlang`'s guess
/// over the whole lyric. `None` for a language outside the 14.
pub fn language_of(lines: &[LyricLine]) -> Option<&'static str> {
    let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    if text.chars().any(is_kana) {
        return Some("ja");
    }
    if text.chars().any(is_hangul) {
        return Some("ko");
    }
    if text.chars().any(is_han) {
        return Some("zh");
    }
    Some(match whatlang::detect_lang(&text)? {
        Lang::Ara => "ar",
        Lang::Deu => "de",
        Lang::Ell => "el",
        Lang::Eng => "en",
        Lang::Spa => "es",
        Lang::Fra => "fr",
        Lang::Ita => "it",
        Lang::Jpn => "ja",
        Lang::Kor => "ko",
        Lang::Nld => "nl",
        Lang::Pol => "pl",
        Lang::Por => "pt",
        Lang::Vie => "vi",
        Lang::Cmn => "zh",
        _ => return None,
    })
}
