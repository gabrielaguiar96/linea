//! The language the speech model is told: the lyrics' (`linea_core::lang`), which has the rule.

use crate::align::LyricLine;

pub fn language_of(lines: &[LyricLine]) -> Option<&'static str> {
    linea_core::lang::language_of(&lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>())
}
