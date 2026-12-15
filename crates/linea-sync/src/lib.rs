//! Linea sync: lyric-to-audio synchronisation. `align` holds the pure matching code, `audio` cuts
//! the audio into WAV chunks, `asr` turns them into timed words, `fetch` gets the track's audio and
//! `session` runs all of them for one track.

pub mod align;
pub mod asr;
pub mod audio;
pub mod fetch;
mod on_demand;
pub mod session;
pub mod timeline;
