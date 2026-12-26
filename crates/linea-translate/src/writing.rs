//! The writing of the person's language: the one table that says which characters a translation has. Qwen can only write those
//! (`prompt`'s grammar), and no line with a letter of another writing is shown, whichever engine it comes from (`session`).

use crate::Target;

type Table = [(char, char)];

/// The letters of the Latin writing and their marks, names of other countries included.
const LATIN: &Table = &[('A', 'Z'), ('a', 'z'), ('\u{a0}', '\u{24f}'), ('\u{300}', '\u{36f}'), ('\u{1e00}', '\u{1eff}')];
/// What goes beside the letters in any writing: digits and ASCII's signs, punctuation, currencies, arrows, notes, emoji.
const SIGNS: &Table = &[(' ', '@'), ('[', '`'), ('{', '~'), ('\u{2010}', '\u{2027}'), ('\u{2030}', '\u{205e}'), ('\u{20a0}', '\u{20bf}'), ('\u{2190}', '\u{245f}'), ('\u{2500}', '\u{2bff}'), ('\u{fe0f}', '\u{fe0f}'), ('\u{1f300}', '\u{1faff}')];

fn letters_of(target: Target) -> &'static Table {
    match target {
        Target::Pt | Target::En => LATIN,
    }
}

fn has(table: &Table, c: char) -> bool {
    table.iter().any(|(from, to)| (*from..=*to).contains(&c))
}

/// Whether every letter of `said` is of the writing of `target`'s language; digits and signs are of all. A word of the lyrics
/// in another writing is no exception: who reads the translation does so because they do not read that one.
pub fn in_writing_of(target: Target, said: &str) -> bool {
    said.chars().all(|c| !c.is_alphabetic() || has(letters_of(target), c))
}

/// The same characters as a class of a llama.cpp grammar, without those of `but`, which the form of the answer needs.
pub(crate) fn grammar_class(target: Target, but: &[char]) -> String {
    let mut class = String::from("[");
    for (from, to) in letters_of(target).iter().chain(SIGNS) {
        let (mut from, to) = (*from as u32, *to as u32);
        for left_out in but.iter().map(|c| *c as u32) {
            if (from..=to).contains(&left_out) {
                class.push_str(&range(from, left_out - 1));
                from = left_out + 1;
            }
        }
        class.push_str(&range(from, to));
    }
    class + "]"
}

fn range(from: u32, to: u32) -> String {
    if from > to { String::new() } else { format!("\\U{from:08X}-\\U{to:08X}") }
}
