//! The language of the lyrics and how they read in Latin letters. Everything here is plain Rust over data in the binary.

mod detect;
pub mod romanize;
#[cfg(test)]
mod tests;

pub use detect::language_of;

/// Whether a system's locale is of Portuguese, of any country (`pt`, `pt-BR`, `pt_PT`): the app speaks two languages, and
/// this says which, for its own texts and for the translation. (`localeFrom`, src/lib/i18n.ts, is the page's.)
pub fn is_portuguese(locale: Option<&str>) -> bool {
    locale.is_some_and(|locale| locale.to_lowercase().starts_with("pt"))
}
