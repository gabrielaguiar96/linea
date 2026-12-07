// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/word-align.mjs
//! Text normalisation shared by the lyric and the transcript sides of the matching.

use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::zh::to_simplified;

fn cjk() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[\p{Han}\p{Hiragana}\p{Katakana}]$").expect("cjk regex"))
}

fn non_alnum() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").expect("non-alnum regex"))
}

/// NFKD, lowercase, no diacritics, back to NFC; apostrophes dropped, everything that is not a
/// letter or a number becomes a space. Han, Hiragana and Katakana become one token per character
/// (Traditional Han is folded to Simplified first).
pub fn tokenize(text: &str) -> Vec<String> {
    let lowered: String = text.nfkd().collect::<String>().to_lowercase();
    let stripped: String = lowered
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect();
    // Recompose what is left: kana voicing marks (が = か + U+3099) must not become spaces.
    let composed: String = stripped
        .nfc()
        .filter(|c| *c != '\'' && *c != '\u{2019}')
        .map(to_simplified)
        .collect();
    let clean = non_alnum().replace_all(&composed, " ");
    let mut tokens = Vec::new();
    for chunk in clean.split(' ').filter(|c| !c.is_empty()) {
        let mut buffer = String::new();
        for ch in chunk.chars() {
            let mut utf8 = [0u8; 4];
            if cjk().is_match(ch.encode_utf8(&mut utf8)) {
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
