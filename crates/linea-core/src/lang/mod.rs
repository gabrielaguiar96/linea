//! The language of the lyrics and how they read in Latin letters. Everything here is plain Rust over data in the binary.

mod detect;
pub mod romanize;
#[cfg(test)]
mod tests;

use crate::types::LyricLine;

pub use detect::language_of;

/// The language of these lyrics, by the lines somebody sings: what is said of the music says nothing of it.
pub fn language_of_lyrics(lines: &[LyricLine]) -> Option<&'static str> {
    language_of(&romanize::sung(lines).map(|line| line.text.as_str()).collect::<Vec<_>>())
}
