# AGENTS.md

Linea shows synced lyrics for whatever is playing: any player, any language, on macOS, Windows and Linux.
Lyrics come from public sources (LRCLIB, NetEase); audio is only used to correct their timing.

## Layout

- `crates/linea-core/`: plain Rust, no Tauri. Types, title normalization, lyric sources, cache, resolver,
  calibration and the playback clock. Everything here is testable with `cargo test` on any OS.
- `crates/linea-sync/`: the audio sync. Pure alignment (`align/`) plus the I/O that feeds it: yt-dlp
  (`fetch/`), decoding (`audio/`), the speech server (`asr/`) and one session per track (`session/`).
- `src-tauri/`: the Tauri 2 app that wires the core to the UI.
- `src/`: the Svelte 5 UI.
- `tools/`: developer CLIs (control CLI).
- `docs/heranca.md`: where each module came from in the previous codebase.
- `docs/specs/`, `docs/plans/`, `docs/spikes/`: the spec, the plans and the sync spike results.
  New plans are written in `docs/plans/`.

## How to test

- Rust: `rust-toolchain.toml` pins the toolchain (1.100.1, with clippy); the workflows install the same
  version. Lint with `cargo clippy --workspace --all-targets -- -D warnings`.
- Core: `cargo test -p linea-core`
- Web and scripts: `bun test`
- App, in the background (Linux, invisible and silent):
  ```sh
  bun run build
  cargo build -p linea --features control,tauri/custom-protocol
  LINEA_E2E=1 LINEA_SHOT=shot.png LINEA_LRCLIB_URL=http://127.0.0.1:47912 \
    LINEA_NETEASE_URL=http://127.0.0.1:47912 sh scripts/headless/run-linux.sh "bun test tests/e2e"
  ```
  The lyric sources are a local fake (`tests/e2e/lyrics-fake.ts`) for the app's whole life, so the
  time limits measure the app and not the network; without the two URLs those tests fail. The same fake
  is the covers' iTunes: the runners set `LINEA_ITUNES_URL` (control builds only) to `LINEA_LRCLIB_URL`.
  The app runs under Xvfb with its own D-Bus session and no sound server; drive it with
  `bun tools/linea-ctl.ts` (`state`, `fake`, `action`, `dom`, `wait`).
- The system player over MPRIS, end to end (Linux; its own app instance, with the lyric sources on a
  local fake, so its 3 s limit measures the app and not the network; `LINEA_E2E_MEDIA=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_MEDIA=1 LINEA_LRCLIB_URL=http://127.0.0.1:47911 \
    LINEA_NETEASE_URL=http://127.0.0.1:47911 sh scripts/headless/run-linux.sh "bun test tests/e2e/media.e2e.test.ts"
  ```
- Linea's own YouTube player, end to end (its own app instance: the frame runs the fake `YT.Player`
  with `LINEA_YT_FAKE=1`, and the suite starts a local LRCLIB and a local YouTube Music for
  `LINEA_LRCLIB_URL`, `LINEA_NETEASE_URL` and `LINEA_INNERTUBE_URL`, control builds only;
  `LINEA_E2E_PLAYER=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YT_FAKE=1 \
    LINEA_LRCLIB_URL=http://127.0.0.1:47913 LINEA_NETEASE_URL=http://127.0.0.1:47913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:47914 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/player.e2e.test.ts"
  ```
  On macOS and Windows the same suite runs through `bun scripts/run-app.ts <command>`, which opens the
  app's window and so refuses to run without `LINEA_ALLOW_WINDOWS=1`. The CI machines
  (`.github/workflows/player.yml`) set it; a person sets it only to run the real-YouTube e2e on their
  own machine, knowingly (`scripts/youtube-real.ts`, below), never as a default.
- YouTube Premium in the player, end to end (its own app instance; `LINEA_E2E_PREMIUM=1` selects it): the
  lever read back, the tray's sign-in window and sign-out through the tray's own handler (`tray ITEM`
  runs `window::on_tray_item` on the main thread, as the menu's event does, and answers when it returns),
  and the frame's cookies and storage, on a local fake of the account pages (`premium fakes`) and a
  cookie echo the frame page frames beside the player (`premium echo`). It signs the app's web store out
  of YouTube, so it runs only on CI machines (`CI=true`, `player.yml`):
  ```sh
  LINEA_E2E=1 LINEA_E2E_PREMIUM=1 LINEA_YT_FAKE=1 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/premium.e2e.test.ts"
  ```
- `LINEA_SYNC_OFFLINE=1` (control builds only, read once at startup): the audio sync takes its audio
  only from the file the control server was given (`fake --audio FILE`, or `player audio ID FILE` for
  that player video), never from yt-dlp or YouTube; with no file, a session ends in
  `unavailable("no-equivalent")`. Every script that runs the app for tests sets it
  (`scripts/headless/run-linux.sh`, `scripts/run-app.ts`, `scripts/macos/capture-modes.sh`).
  Unset, or in release builds, the sync uses yt-dlp. The two runners also take an explicit
  `LINEA_SYNC_OFFLINE=0`, which only the real-YouTube e2e passes (see "YouTube player" below); any other
  value is refused.
- Audio sync, end to end, with the real speech server and model (Linux; its own app instance, since
  `LINEA_LRCLIB_URL` and `LINEA_NETEASE_URL`, control builds only, point the lyric sources at a local
  fake for the app's whole life):
  ```sh
  cargo build -p linea-sync --example anchors --example transcribe
  LINEA_E2E=1 LINEA_E2E_SYNC=1 LINEA_YT_FAKE=1 LINEA_LRCLIB_URL=http://127.0.0.1:47910 \
    LINEA_NETEASE_URL=http://127.0.0.1:47910 LINEA_E2E_RUNTIME_DIR=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/sync.e2e.test.ts"
  ```
  `LINEA_E2E_SYNC=1` selects it (without it, it is skipped; with it, missing setup fails it). It is
  the only test that downloads the model and CrispASR, once, into `LINEA_E2E_RUNTIME_DIR`, before the
  app starts and timed apart (`scripts/headless/provision-sync-runtime.sh`); its 60 s limit covers
  only `found` to `corrected`. The fixture comes from `scripts/fixtures/make-sync-fixture.sh`.

## YouTube player

- **The YouTube player is the YouTube mode of the floating window**, not a window of its own. In that
  mode the window is never the bar nor the mini-player: the video needs 480 × 270, and nothing (glass,
  drag area, lyrics, search, queue, the top strip) is ever over it (`src/player/layout.ts`).
- **The video comes from a frame served from `http://localhost`**: `src-tauri/src/player/frame.rs`
  binds `127.0.0.1:0` at startup and serves `yt-frame.html` and `yt-frame.js`, which loads the official
  IFrame Player API. The page from the app's own scheme frames it: that scheme sends no Referer, and
  YouTube answers error 153 without one. The frame and the page talk only by `postMessage`, each
  checking the other's origin (`yt-frame.js`, `src/player/frameBridge.ts`).
- **A Premium account sees no ads in the player** (docs/plans/2026-12-17-youtube-premium-login.md).
  Linea never blocks ads; it lets YouTube's frame, a third party under the app's page, keep its
  cookies, with one lever per system, always on, applied as `main` is built and read back
  (`src-tauri/src/player/premium.rs`; a lever that does not hold is a `warn`): macOS turns WebKit's
  tracking prevention off on the default data store (`_setResourceLoadStatisticsEnabled:NO`, a private
  API, owner's decision of 2026-12-17), Linux sets the cookie policy to `ACCEPT_ALWAYS`, Windows sets
  WebView2's tracking prevention to `BASIC` (at its default, `BALANCED`, the frame neither sees nor sets
  its cookies: measured). On Linux and Windows the lever comes right after `main` is built, on the
  premise that nothing loads YouTube before it: the startup never opens the YouTube mode (a test in
  `app_state.rs`). Only a control build keeps the lever's reading. The person signs in from the tray
  ("Sign in to YouTube…"): a normal window on the same store, built off the tray's event thread (WebView2
  deadlocks building a webview inside an event handler). It is built hidden, on `about:blank`, and only its
  construction destroys it until `build()` returned (Tauri's `build()` panics on a window destroyed under
  it): a sign-out leaves a window being built to it. In one turn of the main thread the construction hands
  it over, and it listens to the end of its loads, only then goes to Google's sign-in for YouTube, and only
  then shows, so no load ends before it listens (a control build reads that order: `premium state`'s
  `signIn.listenedBeforeStart`). Tauri's `navigate` answers `Ok` even when the webview refuses the URL, so
  a window whose `on_navigation` does not see the sign-in within 10 s of the webview being asked to go closes, with a `warn`. It only navigates to `https` (never on `localhost` or under it) and, in a
  control build, `http` on the loopback, with no script of the app (only Tauri's own: its bootstrap,
  `path`'s init, `drag.js`, `print.js` on macOS, `toggle-devtools.js` in debug builds, the opener's click
  handler; the ACL refuses every `invoke` of it, the plan lists them). Each window that opens, and each
  sign-out, takes the next generation, and a window acts only while its own is current. The app only
  watches its top-level URL and its redirects, and a top-level load of YouTube's home that loaded, after
  the account pages, ends it, once (`player::account::SignInWatch`; on Linux a failure counts only for the
  load it ends, `LoadOutcome`): the window goes, the mark (`youtube-signed-in` in the config dir, only the
  fact) is written and an open player frames again (`YouTubePlayer::reframe`). "Sign out of YouTube"
  closes the sign-in window (one still being built destroys itself when handed over), takes the player's
  frame down (`YouTubePlayer::unframe` gives a request of its own, `PlayerState::unframes`; the app's page,
  `App.svelte`, answers `player_unframed` with it once its DOM has no YouTube frame, the mode open or
  closed, and the sign-out takes that request or a later one), removes only Google's and YouTube's data from the store (on
  Windows, where WebView2 removes the other kinds by profile, their cookies and the profile's DOM storage,
  which only the frames use), removes the mark and frames the player again.
  Every player command carries the stay it was decided in, and the page passes a frame only its own
  stay's; the player's state and commands go to `main` only. The app never reads a field, a page, a
  password or a cookie's value, and never copies or injects a cookie.
- **Two searches, two decisions, one searcher each** (no key, no fallback):
  - **the 🔍 of both windows is YouTube Music's** (`crates/linea-core/src/youtube/music.rs`, the
    WEB_REMIX client): the song a person wants. It keeps songs (art tracks) and videos, in YouTube
    Music's order, and leaves out artists, albums, playlists and episodes; the lengths come from its
    `music/get_queue`. `scripts/fixtures/capture-youtube-music.sh` captures its test answers.
  - **the audio sync's search is YouTube's own video search** (`crates/linea-core/src/youtube/videos.rs`,
    the WEB client, "Type: Video", one call): the exact upload that is playing, the same length and
    intro, which YouTube Music leaves out of its answers (`crates/linea-sync/src/fetch/searched.rs` has the
    measurement). The query is the artist and the title as the source reports them.
    `scripts/fixtures/capture-youtube-videos.sh` captures its test answers.
- **Seams, control builds only**, every one the app reads (the release guard in `ci.yml` checks none
  is in a release binary): `LINEA_LRCLIB_URL` and `LINEA_NETEASE_URL` (the lyric sources' base),
  `LINEA_ITUNES_URL` (the covers' iTunes, whose covers pass the image host check),
  `LINEA_INNERTUBE_URL` (the base of both searches, YouTube Music's and the sync's, whose thumbnails
  pass the image host check as thumbnails), `LINEA_YT_FAKE=1` (the frame loads the fake player,
  `yt-fake.js`, instead of YouTube's), `LINEA_SYNC_OFFLINE` (above) and `LINEA_CONTROL_PORT` (the
  control server's own port). Outside the seams, images come only from `*.mzstatic.com` (covers, kept
  on disk) and `i.ytimg.com` and `yt3.googleusercontent.com` (a video's thumbnail, a song's square
  art: never on disk), `crates/linea-core/src/artwork/data_url.rs`. The frame
  page of a control build also loads `yt-identity.js`, which tells the page what YouTube's frame was
  given (its `origin`, `widget_referrer`). The page sends the frame no Referer (`referrerpolicy="no-referrer"`, owner's
  decision 7). A control build logs to stderr (`src-tauri/src/control/log.rs`: the track's pipeline
  and the system player's reports at info, the rest at warn, so a warning is a real problem), which
  every runner keeps as the app's `app.log`. The control CLI drives the
  player: `player search | add | choose | play | remove | move | clear | open | leave | audio`,
  `window --size | --hide | --minimize` and `wait --player`; and the account:
  `premium state | fakes --start URL --home URL [--sites URLS] | echo URL | sign-in-test [--hold-built]
  [--skip-navigate]` (the lever, the last sign-in window's order, loads and what closed it, and the last
  sign-out, the tray's sign-in and sign-out pointed at a test's fakes, the cookie echo of the Premium e2e,
  and the sign-in window's construction held after `build()` or left on `about:blank`); and the tray: `tray toggle | youtube | sign-in | sign-out | quit` (the menu's own handler, on the
  main thread, never a click).
- **Its e2e with the fake player:** above, in "How to test".
- **The e2e with the real YouTube** (`tests/e2e/player-youtube.e2e.test.ts`, `LINEA_E2E_YOUTUBE=1`):
  the real search, player, LRCLIB, NetEase and audio sync. YouTube shows its anti-bot screen to
  GitHub's machines, so **in CI it only runs by `workflow_dispatch`** (the `youtube-*` jobs of
  `player.yml`), and its numbers come from machines with a residential IP:
  - Linux, under Xvfb, with the audio to `fakesink` (needs the GStreamer codecs
    `gstreamer1.0-plugins-bad` and `gstreamer1.0-libav`; `GST_DEBUG` lets the test check that no
    real sink was tried):
    ```sh
    cargo build -p linea-sync --example transcribe && cargo build -p linea-media --example probe
    LINEA_E2E=1 LINEA_E2E_YOUTUBE=1 LINEA_SYNC_OFFLINE=0 LINEA_E2E_RUNTIME_DIR=<dir> \
      GST_DEBUG=autodetect:5,GST_ELEMENT_FACTORY:4 \
      sh scripts/headless/run-linux.sh "bun test tests/e2e/player-youtube.e2e.test.ts"
    ```
    `LINEA_APP_BIN` runs another build under the same runner (a packaged one, built with `control`).
  - Mac and Windows, from the binaries the `player` workflow uploads (`youtube-bin-macos`,
    `youtube-bin-windows`): `LINEA_ALLOW_WINDOWS=1 bun scripts/youtube-real.ts <run id | .tgz>`. It opens
    the app's window and plays sound, so on a person's Mac it runs only when that person chooses to.

## Speech runtime

One model and one runtime, everywhere (decided 2026-12-07):
- **Model:** Cohere Transcribe 2 Nano, GGUF Q8 (`cohere-transcribe-2-nano-q8_0.gguf`, 504 MB, Apache-2.0),
  revision and sha256 pinned in `crates/linea-sync/src/asr/provision.rs`. Downloaded on first use to
  `$LINEA_CACHE_DIR/models`, never shipped in the installer.
- **Runtime:** CrispASR v0.8.57 (MIT), a resident local server. Linux and Windows use the pinned release
  builds (Vulkan or CPU, by the capability rule in `asr/mod.rs`); the Mac uses the Metal build from
  `scripts/macos/build-crispasr.sh`.

## Rules

1. **One owner per decision, with an explicit and tested choice rule.** A deterministic choice by platform
   or language is fine. A trial-and-error chain ("try A, if it fails try B") is not.
2. **Lyrics never come from speech recognition.** Audio is used only to sync lyrics that already exist.
3. **No synthetic clicks.** Drive the app through the control CLI, never by simulating input.
4. Tests never play audio or open windows on a developer's desktop: app tests run under Xvfb with no
   audio device. The one exception is the owner's: the real-YouTube e2e on macOS and Windows
   (`scripts/youtube-real.ts`) opens the app's window and plays sound, and runs on a person's machine
   only when that person chooses to, with `LINEA_ALLOW_WINDOWS=1` set by hand (see "YouTube player").
5. The control CLI exists only with the `control` cargo feature; release builds must not contain it.
6. Every transplanted file starts with `// Origem: lyric-overlay-plus <ref>:<path>`.
7. No personal infrastructure in this repo: no hostnames, IPs, machine names or agent memories.
