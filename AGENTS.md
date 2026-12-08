# AGENTS.md

Linea shows synced lyrics for whatever is playing: any player, any language, on macOS, Windows and Linux.
Lyrics come from public sources (LRCLIB, NetEase); audio is only used to correct their timing.

## Layout

- `crates/linea-core/`: plain Rust, no Tauri. Types, title normalization, lyric sources, cache, resolver,
  calibration and the playback clock. Everything here is testable with `cargo test` on any OS.
- `src-tauri/`: the Tauri 2 app that wires the core to the UI.
- `src/`: the Svelte 5 UI.
- `tools/`: developer CLIs (control CLI).
- `docs/heranca.md`: where each module came from in the previous codebase.

## How to test

- Core: `cargo test -p linea-core`
- Web and scripts: `bun test`
- App, in the background (Linux, invisible and silent):
  ```sh
  bun run build
  cargo build -p linea --features control,tauri/custom-protocol
  LINEA_E2E=1 LINEA_SHOT=shot.png sh scripts/headless/run-linux.sh "bun test tests/e2e"
  ```
  The app runs under Xvfb with its own D-Bus session and no sound server; drive it with
  `bun tools/linea-ctl.ts` (`state`, `fake`, `action`, `dom`, `wait`).
- `LINEA_SYNC_OFFLINE=1` (control builds only, read once at startup): the audio sync takes its audio
  only from the file the control server was given, never from yt-dlp or YouTube; with no file, a
  session ends in `unavailable("no-equivalent")`. Every script that runs the app for tests sets it
  (`scripts/headless/run-linux.sh`, `scripts/macos/capture-modes.sh`). Unset, or in release builds,
  the sync uses yt-dlp.

## Rules

1. **One owner per decision, with an explicit and tested choice rule.** A deterministic choice by platform
   or language is fine. A trial-and-error chain ("try A, if it fails try B") is not.
2. **Lyrics never come from speech recognition.** Audio is used only to sync lyrics that already exist.
3. **No synthetic clicks.** Drive the app through the control CLI, never by simulating input.
4. Tests never play audio or open windows on a developer's desktop: app tests run under Xvfb with no
   audio device.
5. The control CLI exists only with the `control` cargo feature; release builds must not contain it.
6. Every transplanted file starts with `// Origem: lyric-overlay-plus <ref>:<path>`.
7. No personal infrastructure in this repo: no hostnames, IPs, machine names or agent memories.
