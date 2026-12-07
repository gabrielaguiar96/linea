// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs
//! Text normalisation shared by the lyric and the transcript sides of the matching.

use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::zh::to_simplified;

/// Han, Hiragana or Katakana (the Unicode script blocks of `\p{Script=...}`, one token per character).
pub(crate) fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        // Han
        0x2E80..=0x2E99 | 0x2E9B..=0x2EF3 | 0x2F00..=0x2FD5 | 0x3005 | 0x3007 | 0x3021..=0x3029
        | 0x3038..=0x303B | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFA6D | 0xFA70..=0xFAD9
        | 0x16FE2..=0x16FE3 | 0x16FF0..=0x16FF1 | 0x20000..=0x2A6DF | 0x2A700..=0x2B739
        | 0x2B740..=0x2B81D | 0x2B820..=0x2CEA1 | 0x2CEB0..=0x2EBE0 | 0x2EBF0..=0x2EE5D
        | 0x2F800..=0x2FA1D | 0x30000..=0x3134A | 0x31350..=0x323AF
        // Hiragana
        | 0x3041..=0x3096 | 0x309D..=0x309F | 0x1B001..=0x1B11F | 0x1B132 | 0x1B150..=0x1B152 | 0x1F200
        // Katakana
        | 0x30A1..=0x30FA | 0x30FD..=0x30FF | 0x31F0..=0x31FF | 0x32D0..=0x32FE | 0x3300..=0x3357
        | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D | 0x1AFF0..=0x1AFF3 | 0x1AFF5..=0x1AFFB | 0x1AFFD..=0x1AFFE
        | 0x1B000 | 0x1B120..=0x1B122 | 0x1B155 | 0x1B164..=0x1B167)
}

fn non_alnum() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").expect("non-alnum regex"))
}

/// NFKD, lowercase, no combining diacritics, back to NFC. The recomposition matters: kana voicing
/// marks (が = か + U+3099) must not be lost.
pub(crate) fn fold(text: &str) -> String {
    let lowered: String = text.nfkd().collect::<String>().to_lowercase();
    lowered.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).nfc().collect()
}

/// `fold`, apostrophes dropped, everything that is not a letter or a number becomes a space. Han,
/// Hiragana and Katakana become one token per character (Traditional Han is folded to Simplified
/// first, on both the lyric and the heard side).
pub fn tokenize(text: &str) -> Vec<String> {
    let composed: String = fold(text)
        .chars()
        .filter(|c| *c != '\'' && *c != '\u{2019}')
        .map(to_simplified)
        .collect();
    let clean = non_alnum().replace_all(&composed, " ");
    let mut tokens = Vec::new();
    for chunk in clean.split(' ').filter(|c| !c.is_empty()) {
        let mut buffer = String::new();
        for ch in chunk.chars() {
            if is_cjk(ch) {
                if !buffer.is_empty() {
                    tokens.push(std::mem::take(&mut buffer));
                }
                tokens.push(ch.to_string());
            } else {
                buffer.push(ch);
            }
        }
        if !buffer.is_empty() {
            tokens.push(buffer);
        }
    }
    tokens
}
