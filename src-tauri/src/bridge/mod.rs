//! The way in for the browser's extension (`extension/`): a local HTTP server that takes what a YouTube tab says of its
//! video, and holds the person's choice of having the lyrics on it. Nothing goes out through it: no lyrics, no track.
pub mod invite;
pub mod preference;
pub mod security;
pub mod server;
#[cfg(test)]
mod tests;
