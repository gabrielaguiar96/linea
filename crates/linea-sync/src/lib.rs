//! Linea sync: lyric-to-audio synchronisation. `align` holds the pure matching code, `audio` cuts
//! the audio into WAV chunks and `asr` turns them into timed words.

pub mod align;
pub mod asr;
pub mod audio;
