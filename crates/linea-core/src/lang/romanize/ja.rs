//! Japanese, by the reading that a dictionary (IPADIC) has for each word in its place: a kanji has several. The dictionary
//! is in the binary, packed (`scripts/dictionaries/make-ipadic.sh`), and is opened at the first Japanese line.

use std::borrow::Cow;
use std::io::Read;
use std::sync::{Arc, OnceLock};

use lindera_dictionary::dictionary::character_definition::CharacterDefinition;
use lindera_dictionary::dictionary::connection_cost_matrix::ConnectionCostMatrix;
use lindera_dictionary::dictionary::metadata::Metadata;
use lindera_dictionary::dictionary::prefix_dictionary::PrefixDictionary;
use lindera_dictionary::dictionary::unknown_dictionary::UnknownDictionary;
use lindera_dictionary::dictionary::Dictionary;
use lindera_dictionary::LinderaResult;
use lindera_segmenter::mode::Mode;
use lindera_segmenter::segmenter::Segmenter;
use unicode_normalization::UnicodeNormalization;

use super::kana;
use crate::text::is_kana;

/// Lindera's files, one after the other, each behind its length (`examples/pack_ipadic.rs`).
static PACKED: &[u8] = include_bytes!("ipadic.bin.gz");

fn segmenter() -> &'static Segmenter {
    static SEGMENTER: OnceLock<Segmenter> = OnceLock::new();
    SEGMENTER.get_or_init(|| Segmenter::new(Mode::Normal, dictionary().expect("the dictionary in the binary is whole"), None))
}

/// Kept for as long as the app runs (23 MB), so it takes the room it needs and no more, once: the length is the last thing
/// in the packed file.
fn unpacked() -> Vec<u8> {
    let (_, length) = PACKED.split_last_chunk().expect("the dictionary is in the binary");
    let mut unpacked = vec![0; u32::from_le_bytes(*length) as usize];
    let mut packed = flate2::read::GzDecoder::new(PACKED);
    packed.read_exact(&mut unpacked).expect("the dictionary in the binary is whole");
    // Its sum is only looked at once it is read past its end.
    assert_eq!(packed.read(&mut [0]).expect("the dictionary in the binary is whole"), 0);
    unpacked
}

fn dictionary() -> LinderaResult<Dictionary> {
    let mut rest: &'static [u8] = unpacked().leak();
    let mut file = || {
        let (length, after) = rest.split_at(4);
        let (file, after) = after.split_at(u32::from_le_bytes([length[0], length[1], length[2], length[3]]) as usize);
        rest = after;
        file
    };
    let metadata = Metadata::load(file())?;
    metadata.validate_format_version()?;
    Ok(Dictionary {
        metadata: Arc::new(metadata),
        character_definition: Arc::new(CharacterDefinition::load(file())?),
        unknown_dictionary: Arc::new(UnknownDictionary::load(file())?),
        connection_cost_matrix: Arc::new(ConnectionCostMatrix::load(file())?),
        prefix_dictionary: Arc::new(PrefixDictionary::load(file(), file(), file(), file(), file())?),
    })
}

/// A word as the dictionary has it: its class, the class under it, and its reading in katakana, as it is spoken.
struct Word {
    surface: String,
    class: String,
    kind: String,
    reading: String,
}

pub fn romaji(text: &str) -> String {
    // Kana in full width; and so the digits, which the dictionary has only there, and with them what is counted (3月, "gatsu").
    let text: String = text.nfkc().map(|ch| if ch.is_ascii_digit() { char::from_u32(ch as u32 + 0xFEE0).unwrap_or(ch) } else { ch }).collect();
    let Ok(tokens) = segmenter().segment(Cow::Borrowed(&text)) else { return kana::romaji(&text) };
    let mut words: Vec<Word> = Vec::with_capacity(tokens.len());
    for mut token in tokens {
        let surface = token.surface.to_string();
        let details = token.details();
        let detail = |at: usize| details.get(at).map(|detail| detail.to_string()).unwrap_or_default();
        // A word it does not know reads as its kana do, and a kanji it does not know stays.
        let known = Some(detail(2)).filter(|reading| !reading.is_empty() && reading.chars().all(|ch| is_kana(ch) || ch == 'ー'));
        let reading = match surface.nfkc().all(|ch| ch.is_ascii_digit()) {
            true => surface.nfkc().collect(),
            false => known.unwrap_or_else(|| surface.clone()),
        };
        words.push(Word { class: detail(0), kind: detail(1), reading, surface });
    }
    for at in 1..words.len() {
        // Counted, one person and two are words of their own, which the dictionary has as a number and what it counts.
        let own = match (words[at - 1].surface.as_str(), words[at].surface.as_str()) {
            ("一", "人") => ["ヒト", "リ"],
            ("二", "人") => ["フタ", "リ"],
            _ => continue,
        };
        if at < 2 || words[at - 2].kind != "数" {
            [words[at - 1].reading, words[at].reading] = own.map(String::from);
            words[at - 1].kind.clear(); // written as one
        }
    }
    let mut out: Vec<String> = Vec::new(); // the reading of each word as it is written: with its endings
    let mut before: Option<Word> = None;
    for word in words {
        match (&before, out.last_mut()) {
            (Some(before), Some(last)) if goes_with(before, &word) => last.push_str(&word.reading),
            _ => out.push(word.reading.clone()),
        }
        before = Some(word);
    }
    out.iter().map(|word| kana::romaji(word)).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What is of its own class of word but written with the verb: "is", "isn't it", "seems".
const APART: [&str; 13] = ["です", "でし", "でしょ", "だろ", "だっ", "なら", "らしい", "らしく", "べき", "べし", "な", "ある", "あり"];

/// Whether `word` is written with the one before it: an ending of a verb or an adjective, a suffix, or what is after a prefix.
fn goes_with(before: &Word, word: &Word) -> bool {
    let inflects = matches!(before.class.as_str(), "動詞" | "形容詞" | "助動詞") && !matches!(before.surface.as_str(), "じゃ" | "で");
    let starts = |with: &[&str]| with.iter().any(|with| word.surface.starts_with(with));
    // Half a syllable is no word.
    if before.reading.ends_with(['ッ', 'っ']) || (word.surface != "って" && starts(&["っ", "ッ", "ゃ", "ゅ", "ょ", "ャ", "ュ", "ョ", "ー", "ん", "ン"])) {
        return true;
    }
    match (word.class.as_str(), word.kind.as_str()) {
        _ if before.class == "接頭詞" => true,
        ("助動詞", _) => inflects && !APART.contains(&word.surface.as_str()),
        ("助詞", "接続助詞") => inflects && matches!(word.surface.as_str(), "て" | "で" | "ちゃ" | "じゃ" | "ば" | "ても" | "でも"),
        ("動詞", "接尾") => true,
        // いる after て, worn down to one word with it.
        ("動詞", "非自立") => inflects && starts(&["て", "で", "ちゃ", "ちま", "じゃ", "とく", "どく", "とい", "どい", "とこ"]),
        ("名詞", "接尾") => before.kind != "数",
        ("名詞", "数") => before.kind == "数",
        ("形容詞", "接尾") => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_is_kept_beside_the_dictionary() {
        let unpacked = super::unpacked();
        assert!(unpacked.len() > 20_000_000);
        assert_eq!(unpacked.capacity(), unpacked.len());
    }
}
