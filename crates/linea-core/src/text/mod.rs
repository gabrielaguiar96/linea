// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs
//! Text as every comparison sees it, in any script: one folding, one splitting. Names (titles, artists) are compared by
//! their [`words`]; lyrics, and what is heard of them, by their [`tokens`].

mod zh;

use std::collections::HashSet;

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

pub(crate) use zh::to_simplified;

/// Han, Hiragana or Katakana (the Unicode script blocks of `\p{Script=...}`).
pub fn is_cjk(ch: char) -> bool {
    is_kana(ch) || is_han(ch)
}

pub fn is_han(ch: char) -> bool {
    matches!(ch as u32,
        0x2E80..=0x2E99 | 0x2E9B..=0x2EF3 | 0x2F00..=0x2FD5 | 0x3005 | 0x3007 | 0x3021..=0x3029
        | 0x3038..=0x303B | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFA6D | 0xFA70..=0xFAD9
        | 0x16FE2..=0x16FE3 | 0x16FF0..=0x16FF1 | 0x20000..=0x2A6DF | 0x2A700..=0x2B739
        | 0x2B740..=0x2B81D | 0x2B820..=0x2CEA1 | 0x2CEB0..=0x2EBE0 | 0x2EBF0..=0x2EE5D
        | 0x2F800..=0x2FA1D | 0x30000..=0x3134A | 0x31350..=0x323AF)
}

pub fn is_kana(ch: char) -> bool {
    matches!(ch as u32,
        // Hiragana
        0x3041..=0x3096 | 0x309D..=0x309F | 0x1B001..=0x1B11F | 0x1B132 | 0x1B150..=0x1B152 | 0x1F200
        // Katakana
        | 0x30A1..=0x30FA | 0x30FD..=0x30FF | 0x31F0..=0x31FF | 0x32D0..=0x32FE | 0x3300..=0x3357
        | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D | 0x1AFF0..=0x1AFF3 | 0x1AFF5..=0x1AFFB | 0x1AFFD..=0x1AFFE
        | 0x1B000 | 0x1B120..=0x1B122 | 0x1B155 | 0x1B164..=0x1B167)
}

pub fn is_hangul(ch: char) -> bool {
    matches!(ch as u32, 0xAC00..=0xD7A3 | 0x1100..=0x11FF | 0x3131..=0x318E | 0xA960..=0xA97C | 0xD7B0..=0xD7FB | 0xFFA0..=0xFFDC)
}

/// Written with no space between the words: Han, kana, Thai, Lao, Burmese and Khmer. One token per letter.
fn is_unspaced(ch: char) -> bool {
    is_cjk(ch) || matches!(ch as u32, 0x0E00..=0x0E7F | 0x0E80..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF)
}

/// The mark that lengthens the kana before it, which Unicode gives to no script.
fn is_long_mark(ch: char) -> bool {
    ch == 'ー'
}

/// What a text may have or not and be the same: accents, the vowel points of Arabic and Hebrew, the Arabic stretch, the
/// Hindi dot under a letter, and what is not seen (joiners, direction marks, variation selectors).
fn is_optional(ch: char) -> bool {
    matches!(ch as u32,
        0x0300..=0x036F
        | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x061C | 0x0640 | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x093C
        | 0x00AD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x2069 | 0xFE00..=0xFE0F | 0xFEFF)
}

/// `text` without the characters nobody sees and that change nothing around them, nor the space at its ends: some artists are
/// told from others of the same name by them ("rebecca" and three U+2063), and no catalog has them. A joiner stays where it shapes
/// what is written: inside an emoji (👩‍🚀) and between letters that join (Persian, Hindi). The marks of direction stay too.
pub fn visible(text: &str) -> String {
    let shapes = |ch: char| !ch.is_ascii() && !ch.is_whitespace() && main_script(&ch.to_string()) != Some(0x0000);
    let mut kept = String::with_capacity(text.len());
    let mut rest = text.chars().filter(|ch| !matches!(*ch as u32, 0x00AD | 0x180E | 0x200B | 0x2060..=0x2064 | 0x206A..=0x206F | 0xFEFF)).peekable();
    while let Some(ch) = rest.next() {
        let is_joiner = |ch: char| matches!(ch, '\u{200C}' | '\u{200D}');
        if !is_joiner(ch) || kept.chars().last().is_some_and(shapes) && rest.peek().is_some_and(|next| shapes(*next) && !is_joiner(*next)) {
            kept.push(ch);
        }
    }
    kept.trim().to_string()
}

/// A letter whose other spelling Unicode does not know as the same, in the one spelling kept.
fn plain_letter(ch: char) -> Option<&'static str> {
    Some(match ch {
        'ø' => "o",
        'đ' | 'ð' => "d",
        'ł' => "l",
        'ı' => "i",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'þ' => "th",
        'ς' => "σ",
        'ى' | 'ی' => "ي",
        'ة' => "ه",
        'ک' => "ك",
        _ => return None,
    })
}

/// NFKD, lowercase, without what is optional ([`is_optional`]), back to NFC. The recomposition matters: kana voicing marks
/// (が = か + U+3099) and Hangul syllables must not be lost.
pub fn fold(text: &str) -> String {
    let lowered = text.nfkd().collect::<String>().to_lowercase();
    let mut plain = String::with_capacity(lowered.len());
    for ch in lowered.nfd().filter(|ch| !is_optional(*ch)) {
        match plain_letter(ch) {
            Some(letters) => plain.push_str(letters),
            None => plain.push(ch),
        }
    }
    plain.nfc().collect()
}

/// `text` without the marks that are written or not in its script (the hamza and the vowels of Arabic, the points of Hebrew):
/// a catalog compares accents as the same, and not these. `None` when it has none.
pub fn without_marks(text: &str) -> Option<String> {
    let accent = |ch: char| matches!(ch as u32, 0x0300..=0x036F);
    let plain: String = text.nfd().filter(|ch| accent(*ch) || !is_optional(*ch)).nfc().collect();
    (plain != text.nfc().collect::<String>()).then_some(plain)
}

/// The words of `text`, [`fold`]ed, in Simplified Han: letters and numbers, with the marks written on them. An apostrophe
/// joins ("Nobody's" is "nobodys"). What is written with no spaces is one word up to the next other letter.
pub fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    // Whether the last word goes on, and whether it is of a script with no spaces.
    let mut open: Option<bool> = None;
    for ch in fold(text).chars().filter(|ch| !matches!(ch, '\'' | '\u{2019}' | '\u{02BC}' | '\u{05F3}' | '\u{05F4}' | '`')).map(to_simplified) {
        if is_combining_mark(ch) {
            if let (Some(word), Some(_)) = (words.last_mut(), open) {
                word.push(ch);
            }
        } else if ch.is_alphanumeric() {
            let unspaced = is_unspaced(ch) || is_long_mark(ch) && open == Some(true);
            match words.last_mut() {
                Some(word) if open == Some(unspaced) => word.push(ch),
                _ => words.push(ch.to_string()),
            }
            open = Some(unspaced);
        } else {
            open = None;
        }
    }
    words
}

/// The [`words`] of `text`, those written with no spaces letter by letter.
pub fn tokens(text: &str) -> Vec<String> {
    words(text).into_iter().flat_map(|word| if is_run(&word) { letters(&word) } else { vec![word] }).collect()
}

/// Whether `word` is of a script with no spaces: it may be many words, or part of one.
fn is_run(word: &str) -> bool {
    word.chars().next().is_some_and(is_unspaced)
}

/// Each letter of a word, with the marks written on it.
fn letters(word: &str) -> Vec<String> {
    let mut letters: Vec<String> = Vec::new();
    for ch in word.chars() {
        match letters.last_mut() {
            Some(letter) if is_combining_mark(ch) => letter.push(ch),
            _ => letters.push(ch.to_string()),
        }
    }
    letters
}

/// The same name, however it is spaced: "밤 편지" and "밤편지", "Mc Rae" and "McRae". What has no letters ("!!!") is told by
/// itself.
pub fn same_name(left: &str, right: &str) -> bool {
    match (words(left).concat(), words(right).concat()) {
        (left_words, right_words) if left_words.is_empty() && right_words.is_empty() => {
            let (left, right) = (left.trim(), right.trim());
            !left.is_empty() && left == right
        }
        (left, right) => left == right,
    }
}

/// Whether two names are about the same: at least half of the words of the longer one are in the other, or all of the shorter
/// one's are ("Bring Your Love" in "Madonna & Sabrina Carpenter - Bring Your Love"). A run of a script with no spaces is in
/// another that has it whole: one letter alone, which any two names may share, is no proof.
pub fn names_overlap(left: &str, right: &str) -> bool {
    if same_name(left, right) {
        return true;
    }
    let set = |name: &str| words(name).into_iter().collect::<HashSet<_>>();
    let (left, right) = (set(left), set(right));
    let (shorter, longer) = if left.len() <= right.len() { (left, right) } else { (right, left) };
    if shorter.is_empty() {
        return false;
    }
    let within = |part: &str, whole: &str| letters(part).len() > 1 && whole.contains(part);
    let shared = shorter.iter().filter(|word| longer.contains(*word) || is_run(word) && longer.iter().any(|other| is_run(other) && (within(word, other) || within(other, word)))).count();
    shared == shorter.len() || shared * 2 >= longer.len()
}

/// Whether two names can be told apart by their letters: they share a script, or one has no letters. "IU" and "아이유" are the
/// same singer, and nothing in the two names says it or denies it.
pub fn comparable(left: &str, right: &str) -> bool {
    let (left, right) = (scripts(left), scripts(right));
    left.is_empty() || right.is_empty() || !left.is_disjoint(&right)
}

/// The scripts a text is written in.
fn scripts(text: &str) -> HashSet<u32> {
    text.chars().filter_map(script_of).collect()
}

/// The script of a letter, as the first number of a block of it; `None` for what is no letter. Han and kana are one: a
/// Japanese name may be in either.
fn script_of(ch: char) -> Option<u32> {
    ch.is_alphabetic().then(|| match ch as u32 {
        _ if is_cjk(ch) || is_long_mark(ch) => 0x3000,
        _ if is_hangul(ch) => 0xAC00,
        // The full-width letters are Latin too.
        0x0000..=0x02AF | 0x1D00..=0x1EFF | 0xFF21..=0xFF5A => 0x0000,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => 0x0370,
        0x0400..=0x052F => 0x0400,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => 0x0590,
        0x0600..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => 0x0600,
        // Each of the others has a block of 128.
        other => other & !0x7F,
    })
}

/// Whether `text` has letters of another alphabet than the Latin one.
pub fn has_other_letters(text: &str) -> bool {
    text.chars().any(|ch| ch.is_alphabetic() && !comparable(&ch.to_string(), "a"))
}

/// `text` parted where its script changes ("光年之外 LIGHT YEARS AWAY"), each part of two letters or more: one, or none, when it is
/// all in one script. Kana and Han are the same one, Japanese.
pub fn script_runs(text: &str) -> Vec<String> {
    let mut runs: Vec<String> = Vec::new();
    for ch in text.chars() {
        let letter = ch.is_alphabetic();
        let changes = letter && runs.last().is_some_and(|run| run.chars().rev().find(|c| c.is_alphabetic()).is_some_and(|last| !comparable(&last.to_string(), &ch.to_string())));
        if runs.is_empty() || changes {
            runs.push(String::new());
        }
        runs.last_mut().unwrap().push(ch);
    }
    runs.iter().map(|run| run.trim().to_string()).filter(|run| run.chars().filter(|c| c.is_alphabetic()).count() > 1).collect()
}

/// How much of a title is in a text, from 0 to 1: of its words, how many are said. What is written with no spaces, or has
/// endings glued on (Hangul), is looked for by pairs of letters, whatever is around them. A title with no letters cannot be
/// looked for, and is 1.
pub fn recall(title: &str, text: &str) -> f64 {
    let title: HashSet<String> = words(title).into_iter().filter(|word| word.chars().any(char::is_alphabetic)).collect();
    if title.is_empty() {
        return 1.0;
    }
    let text = words(text);
    let (said, glued) = (text.iter().map(String::as_str).collect::<HashSet<_>>(), text.concat());
    let part = |word: &String| {
        if !is_run(word) && !word.chars().any(is_hangul) {
            return f64::from(said.contains(word.as_str()));
        }
        let pairs = pairs(word);
        pairs.iter().filter(|pair| glued.contains(pair.as_str())).count() as f64 / pairs.len() as f64
    };
    title.iter().map(part).sum::<f64>() / title.len() as f64
}

/// Each letter of a word with the next one; the letter alone when there is no other.
fn pairs(word: &str) -> Vec<String> {
    match letters(word) {
        letters if letters.len() < 2 => letters,
        letters => letters.windows(2).map(|pair| pair.concat()).collect(),
    }
}

/// What two texts are told apart by, however each is spaced, and how much each weighs: a word weighs 2; of a script with no spaces, or
/// that people space in their own way (Hangul: "장미 백송이", "장미백송이"), a pair of letters weighs 1. "Dancin'" is "dancing".
pub(crate) fn spelled(text: &str) -> std::collections::HashMap<String, usize> {
    let glues = |word: &String| is_run(word) || word.chars().any(is_hangul);
    text.lines()
        .flat_map(|line| {
            let words = words(&whole_endings(line));
            words.chunk_by(|a, b| glues(a) && glues(b)).flat_map(|chunk| if glues(&chunk[0]) { pairs(&chunk.concat()).into_iter().map(|pair| (pair, 1)).collect::<Vec<_>>() } else { chunk.iter().map(|word| (word.clone(), 2)).collect() }).collect::<Vec<_>>()
        })
        .collect()
}

/// `line` with the ending its words are sung without: "in'" is "ing".
fn whole_endings(line: &str) -> String {
    let mut whole = String::with_capacity(line.len());
    for (at, ch) in line.char_indices() {
        let ends = matches!(ch, '\'' | '’') && !line[at + ch.len_utf8()..].starts_with(char::is_alphanumeric);
        let cut = ends && whole.chars().count() > 3 && whole.ends_with("in") && whole.chars().rev().nth(2).is_some_and(char::is_alphabetic);
        whole.push(if cut { 'g' } else { ch });
    }
    whole
}

/// What two texts are compared by: their words, and of what is written with no spaces, the pairs of letters.
fn pieces(text: &str) -> HashSet<String> {
    words(text).into_iter().flat_map(|word| if is_run(&word) { pairs(&word) } else { vec![word] }).collect()
}

/// How much two texts share, from 0 (nothing) to 1 (the same words): of all their words, how many are in both. What is
/// written with no spaces goes by pairs of letters: any two songs share most of the letters.
pub fn overlap(left: &str, right: &str) -> f64 {
    let (left, right) = (pieces(left), pieces(right));
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    left.intersection(&right).count() as f64 / left.union(&right).count() as f64
}

/// Whether `text` has the whole of `name` in it, its words in a row: "RAYE" is in "RAYE - Click Clack Symphony", and "IU" is
/// not in "Genius".
pub fn has_name(text: &str, name: &str) -> bool {
    let (text, name) = (words(text), words(name));
    if let [run] = name.as_slice() {
        if is_run(run) && letters(run).len() > 1 {
            return text.iter().any(|word| word.contains(run.as_str()));
        }
    }
    !name.is_empty() && text.windows(name.len()).any(|part| part == name)
}

/// The script most of a text's [`tokens`] are in ([`scripts`]' numbers): a word of an alphabet weighs as a letter of Han.
/// `None` when it has none.
pub fn main_script(text: &str) -> Option<u32> {
    let mut count = std::collections::BTreeMap::new();
    for script in tokens(text).iter().filter_map(|token| token.chars().find_map(script_of)) {
        *count.entry(script).or_insert(0usize) += 1;
    }
    count.into_iter().max_by_key(|(_, tokens)| *tokens).map(|(script, _)| script)
}

#[cfg(test)]
mod tests;
