//! Linea sync: lyric-to-audio synchronisation. `align` holds the pure matching code, `audio` cuts
//! the audio into WAV chunks, `asr` turns them into timed words and `fetch` gets the track's audio.

pub mod align;
pub mod asr;
pub mod audio;
pub mod fetch;
