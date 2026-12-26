//! Chinese in pinyin, a syllable for each character with its tone. A character reads as it does in the longest phrase
//! there that has it (`phrases.txt`), else as it most often does.

use std::collections::HashMap;
use std::sync::OnceLock;

use pinyin::ToPinyin;

use crate::text::to_simplified;

/// The phrases that do not read as their characters do alone, and the characters whose first reading in the table is not
/// the one of a lyric (`scripts/dictionaries/make-pinyin.ts`): all in simplified characters, as a line is looked up in them.
static PHRASES: &str = include_str!("phrases.txt");

struct Phrases {
    readings: HashMap<Vec<char>, Vec<&'static str>>,
    longest: usize,
}

fn phrases() -> &'static Phrases {
    static TABLE: OnceLock<Phrases> = OnceLock::new();
    TABLE.get_or_init(|| {
        let lines = PHRASES.lines().filter(|line| !line.starts_with('#')).filter_map(|line| line.split_once(": "));
        let readings: HashMap<Vec<char>, Vec<&str>> = lines.map(|(phrase, reading)| (phrase.chars().collect(), reading.split(' ').collect())).collect();
        let longest = readings.keys().map(Vec::len).max().unwrap_or(1);
        Phrases { readings, longest }
    })
}

/// `text` is all Han. A character with no reading stays.
pub fn pinyin(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let simplified: Vec<char> = chars.iter().copied().map(to_simplified).collect();
    let phrases = phrases();
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        // 慢慢地, "slowly": the 地 after a word said twice makes it an adverb.
        if simplified[at] == '地' && at >= 2 && simplified[at - 1] == simplified[at - 2] {
            out.push("de".into());
            at += 1;
            continue;
        }
        let found = (1..=phrases.longest.min(chars.len() - at)).rev().find_map(|length| phrases.readings.get(&simplified[at..at + length]));
        if let Some(reading) = found {
            out.extend(reading.iter().map(|syllable| syllable.to_string()));
            at += reading.len();
            continue;
        }
        out.push(match simplified[at].to_pinyin().or_else(|| chars[at].to_pinyin()) {
            Some(reading) => reading.with_tone().to_string(),
            None => chars[at].to_string(),
        });
        at += 1;
    }
    out.join(" ")
}
