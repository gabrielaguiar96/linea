//! The language of the lyrics and how they read in Latin letters. Everything here is plain Rust over data in the binary.

mod detect;
pub mod romanize;
#[cfg(test)]
mod tests;

pub use detect::language_of;
