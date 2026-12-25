//! The language of the lyrics, which the speech model is told on every request (spec 4.4): the
//! script decides first, then `whatlang` (trigrams). Japanese with many kanji reads as Mandarin to
//! `whatlang`, so its kana are counted before it is asked.

use linea_core::text::{is_han, is_hangul, is_kana, words};
use whatlang::Lang;

use crate::align::LyricLine;

/// Songs in Korean or Japanese have English in them, often for most of a chorus, and are heard as what they are; a line or
/// two in another language does not make a song one of it. In tokens: a word, or a letter of Han, kana or Hangul.
const PART_OF_ITS_LANGUAGE: usize = 4;
/// Japanese in kanji still has kana between them; Chinese may have a の, or a line borrowed.
const KANA_OF_JAPANESE: usize = 20;

/// One of the 14 languages of the speech model (`ar de el en es fr it ja ko nl pl pt vi zh`). Hangul, or Han and kana, when
/// a quarter of the lyric is in them: `ko` when Hangul is the most, `ja` when a twentieth of the rest is kana, `zh` when
/// not. Any other is `whatlang`'s guess over the lyric without them. `None` for a language outside the 14.
pub fn language_of(lines: &[LyricLine]) -> Option<&'static str> {
    let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    let count = |of: fn(char) -> bool| text.chars().filter(|c| of(*c)).count();
    let (hangul, kana, han) = (count(is_hangul), count(is_kana), count(is_han));
    let (cjk, japanese_or_chinese) = (hangul + kana + han, kana + han);
    let rest: String = text.chars().map(|c| if is_hangul(c) || is_kana(c) || is_han(c) { ' ' } else { c }).collect();
    if cjk > 0 && cjk * PART_OF_ITS_LANGUAGE >= cjk + words(&rest).len() {
        return Some(if hangul >= japanese_or_chinese {
            "ko"
        } else if kana * KANA_OF_JAPANESE >= japanese_or_chinese {
            "ja"
        } else {
            "zh"
        });
    }
    Some(match whatlang::detect_lang(&rest)? {
        Lang::Ara => "ar",
        Lang::Deu => "de",
        Lang::Ell => "el",
        Lang::Eng => "en",
        Lang::Spa => "es",
        Lang::Fra => "fr",
        Lang::Ita => "it",
        Lang::Nld => "nl",
        Lang::Pol => "pl",
        Lang::Por => "pt",
        Lang::Vie => "vi",
        _ => return None,
    })
}
