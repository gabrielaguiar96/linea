//! Linea sync: lyric-to-audio synchronisation. `align` holds the pure matching code, `audio` cuts
//! the audio into WAV chunks, `asr` turns them into timed words, `fetch` downloads the track's audio,
//! `captions` reads the times of the captions somebody wrote for the video,
//! `page` is where the page that plays it gives the same audio, and `session` runs all of them for one
//! track.

pub mod align;
pub mod asr;
pub mod audio;
pub mod captions;
#[cfg(test)]
mod fakes;
pub mod fetch;
mod on_demand;
pub mod page;
pub mod session;
pub mod timeline;
