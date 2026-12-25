//! How a line reads in Latin letters: Japanese in Hepburn as it is spoken, Chinese in pinyin with its tones, Korean in the
//! Revised Romanization. The script of each stretch of the line says who reads it: Hangul and kana are read as what they
//! are in any lyrics, and Han, which Japanese and Chinese share, as the lyrics' language has it (and is left as it is where
//! that is neither). All the rest of the line stays.

mod ja;
mod kana;
mod ko;
mod zh;

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;

use super::language_of;
use crate::text::{is_han, is_hangul, is_kana};
use crate::types::LyricLine;

/// Who reads a stretch of a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    Japanese,
    Chinese,
    Korean,
}

/// The reading of each line that has one, by the line's id.
pub type Romanization = BTreeMap<String, String>;

/// The lines somebody sings: what is said of the music has no reading, and says nothing of the language.
fn sung(lines: &[LyricLine]) -> impl Iterator<Item = &LyricLine> {
    lines.iter().filter(|line| !line.is_instrumental)
}

/// Whether any line may have something to read: the rest of the work, a dictionary's first use included, is for these alone.
pub fn applies(lines: &[LyricLine]) -> bool {
    sung(lines).flat_map(|line| line.text.chars()).any(|ch| is_kana(ch) || is_hangul(ch) || is_han(ch))
}

pub fn romanize_lines(lines: &[LyricLine]) -> Romanization {
    let language = language_of(&sung(lines).map(|line| line.text.as_str()).collect::<Vec<_>>());
    sung(lines).filter_map(|line| Some((line.id.clone(), romanize_line(language, &line.text)?))).collect()
}

/// `None`: nothing in the line to read. `language` is the lyrics', not the line's.
pub fn romanize_line(language: Option<&str>, text: &str) -> Option<String> {
    let chars: Vec<char> = text.nfc().collect();
    let readers = readers(language, &chars);
    let mut line = Line::default();
    let mut at = 0;
    while at < chars.len() {
        let reader = readers[at];
        let end = (at + 1..chars.len()).find(|&next| readers[next] != reader).unwrap_or(chars.len());
        let stretch: String = chars[at..end].iter().collect();
        match reader {
            Some(Reader::Japanese) => line.read(&ja::romaji(&stretch)),
            Some(Reader::Chinese) => line.read(&zh::pinyin(&stretch)),
            Some(Reader::Korean) => line.read(&ko::revised(&stretch)),
            None => line.keep(&stretch),
        }
        at = end;
    }
    line.any_read.then(|| line.text.trim().to_string())
}

/// Who reads each character of a line. A mark goes with what is before it and a number with what is after it, and neither
/// ever with the other: one pass each way.
fn readers(language: Option<&str>, chars: &[char]) -> Vec<Option<Reader>> {
    let by_script = |ch: char| match language {
        _ if is_hangul(ch) => Some(Reader::Korean),
        _ if is_kana(ch) => Some(Reader::Japanese),
        Some("ja") if is_han(ch) => Some(Reader::Japanese),
        Some("zh") if is_han(ch) => Some(Reader::Chinese),
        _ => None,
    };
    let mut readers: Vec<Option<Reader>> = chars.iter().copied().map(by_script).collect();
    let japanese = |reader: Option<Reader>| reader.filter(|reader| *reader == Reader::Japanese);
    // It lengthens or voices the kana before it; anywhere else it is a dash or a mark.
    for at in 1..chars.len() {
        if is_mark(chars[at]) {
            readers[at] = japanese(readers[at - 1]);
        }
    }
    // How what is counted reads depends on there being a number (3月, 3人).
    if language == Some("ja") {
        for at in (1..chars.len()).rev() {
            if is_digit(chars[at - 1]) && !is_mark(chars[at]) {
                readers[at - 1] = japanese(readers[at]);
            }
        }
    }
    readers
}

fn is_mark(ch: char) -> bool {
    matches!(ch, 'ー' | 'ｰ' | 'ﾞ' | 'ﾟ')
}

/// A letter of the readings, with its tone or not.
fn is_latin(ch: char) -> bool {
    ch.is_alphabetic() && ch < '\u{2000}'
}

fn is_digit(ch: char) -> bool {
    ch.is_ascii_digit() || matches!(ch, '０'..='９')
}

/// The line as it is written, read and kept stretches side by side: a space goes between two that would be one word.
#[derive(Default)]
struct Line {
    text: String,
    /// Whether any reading has a sound: "っ" alone has none, and a character nobody can read stays as it is.
    any_read: bool,
    last_was_read: bool,
}

impl Line {
    fn read(&mut self, reading: &str) {
        self.any_read |= reading.chars().any(is_latin);
        self.part_from(reading);
        self.text.push_str(reading);
        self.last_was_read = true;
    }

    fn keep(&mut self, text: &str) {
        if self.last_was_read {
            self.part_from(text);
        }
        self.text.push_str(text);
        self.last_was_read = false;
    }

    fn part_from(&mut self, next: &str) {
        let is_word = |ch: Option<char>| ch.is_some_and(char::is_alphanumeric);
        if is_word(self.text.chars().last()) && is_word(next.chars().next()) {
            self.text.push(' ');
        }
    }
}
