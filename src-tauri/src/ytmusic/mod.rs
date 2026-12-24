//! The YouTube Music page as the player's engine (docs/plans/2026-12-23-youtube-music.md, Task 3): a webview
//! that only takes orders. `page.js` runs in it, and nothing in it reaches Linea: the Rust side reads what it says
//! (`reading`) and decides when it may be seen (`place`).
// The engine that uses them, and the webview, are the second half of the task: this line goes with them.
#![cfg_attr(not(test), expect(dead_code, reason = "the engine is not there yet"))]
mod place;
mod reading;

/// What runs at the start of every document of the page, after `window.__LINEA_ORIGIN` is set: the song's rules and
/// the page's script, in one function, so that nothing but `window.__linea` is left in the page.
#[cfg_attr(test, expect(dead_code, reason = "its tests are in JavaScript: tests/media/ytmusic-page.ts"))]
const SCRIPT: &str = concat!("(() => {\n\"use strict\";\n", include_str!("song.js"), include_str!("page.js"), "})();\n");
