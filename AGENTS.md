# AGENTS.md

Linea shows synced lyrics for whatever is playing: any player, any language, on macOS, Windows and Linux.
Lyrics come from public sources (LRCLIB, NetEase and, for a video neither has, YouTube Music); the audio, and the captions a
person wrote for the video, only correct their timing.

## Layout

- `crates/linea-core/`: plain Rust, no Tauri. Types, title normalization, lyric sources, cache, resolver
  and the playback clock. Everything here is testable with `cargo test` on any OS.
- `crates/linea-sync/`: the audio sync. Pure alignment (`align/`) plus the I/O that feeds it: yt-dlp
  (`fetch/`), decoding (`audio/`), the speech server (`asr/`) and one session per track (`session/`).
  A track's audio has two suppliers at once, yt-dlp and the page that plays it (`page.rs`, the contract
  with the page's driver); each part is whoever's brings it first (`session/supply.rs`).
- `crates/linea-translate/`: the lyrics' lines in the person's language, by models on their machine: the table of engines
  (`route.rs`), what is downloaded (`provision.rs`), the two engines and one session per track (`session.rs`).
- `crates/linea-runtime/`: what the speech and the translation servers share: verified downloads, a start on first use, the
  choice of Vulkan or CPU, a resident server and whose turn it is (`accelerator.rs`).
- `src-tauri/`: the Tauri 2 app that wires the core to the UI.
- `src/`: the Svelte 5 UI.
- `extension/`: the browser's extension (MV3, plain JavaScript, no build). See "The browser's extension".
- `tools/`: developer CLIs (control CLI).
- `docs/heranca.md`: where each module came from in the previous codebase.
- `docs/specs/`, `docs/plans/`, `docs/spikes/`: the spec, the plans and the sync spike results.
  New plans are written in `docs/plans/`.

## How to test

- Rust: `rust-toolchain.toml` pins the toolchain (1.100.1, with clippy); the workflows install the same
  version. Lint with `cargo clippy --workspace --all-targets -- -D warnings`.
- A push to a draft pull request runs only what is quick (`scripts/ci/draft.test.ts` has the list): the unit tests, the types,
  and the app's code linted on the three systems. Everything else runs once the pull request is marked ready, and GitHub merges
  no draft. Between the two, run the e2e of what changed on your own machine, out of sight.
- **No pull request waits for GitHub's Macs.** They are few, and its queue drops a job after half an hour. What of the Mac can
  run out of sight runs on a Mac of ours before the merge, `scripts/macos/here.sh` (lint, unit tests, speech with Metal, the
  player, YouTube Music and Home e2e, one after another), and the same jobs of `player.yml` and `asr.yml` run on GitHub once
  merged, on `main`. The Mac jobs a pull request still has take the screen or want a clean Mac (the captures, the extension
  and its gate, the packages, the update): one that GitHub dropped for want of a machine is no failure, and holds a merge
  only where the change is about what that job looks at. On `main`, a Mac job that fails is fixed first of all.
- The CI compiles little: `player.yml` builds the app once on each system and the jobs that run it take it from there; each
  cache of dependencies is kept by one job and taken by the others (`scripts/ci/cache.test.ts`), so that they fit in the
  10 GB GitHub keeps; and a pull request's release builds go without LTO, which `main` and a release have.
- A workflow installs Ubuntu's packages by `bash scripts/ci/apt.sh PACKAGE...` alone: it leaves out Azure's mirror where that one is slow.
- Core: `cargo test -p linea-core`
- Core: how many tracks of a sample get their own lyrics, `docs/spikes/lyrics-gate/README.md`: run it before and after a change to how the
  lyrics are looked up or judged.
- Web and scripts: `bun test`
- App, in the background (Linux, invisible and silent):
  ```sh
  bun run build
  cargo build -p linea --features control,tauri/custom-protocol
  LINEA_E2E=1 LINEA_SHOT=shot.png LINEA_LRCLIB_URL=http://127.0.0.1:17912 \
    LINEA_NETEASE_URL=http://127.0.0.1:17912 sh scripts/headless/run-linux.sh "bun test tests/e2e"
  ```
  The lyric sources are a local fake (`tests/e2e/lyrics-fake.ts`) for the app's whole life, so the
  time limits measure the app and not the network; without the two URLs those tests fail. The same fake
  is the covers' iTunes: the runners set `LINEA_ITUNES_URL` (control builds only) to `LINEA_LRCLIB_URL`.
  With `LINEA_TRANSLATE_FAKE=1` too, as in the CI, `translation.e2e.test.ts` runs (it is skipped without it): the control
  build's translator says "[pt] line" in the place of the engines, with no model, under the app's own session.
  The app runs under Xvfb with its own D-Bus session and no sound server; drive it with
  `bun tools/linea-ctl.ts` (`state`, `fake`, `action`, `dom`, `wait`).
  Both runners (`run-linux.sh`, `run-app.ts`) keep the app's whole log in `target/e2e-logs/` when the run fails or is
  stopped, and with `LINEA_KEEP_LOG=1` always; the CI uploads that folder.
- The real window, per mode, on Linux (the same `scripts/macos/capture-modes.sh` the Mac CI runs): `LINEA_HEADLESS_ONLY=1`
  makes `run-linux.sh` prepare the Xvfb, its D-Bus session and the environment and run the command
  without starting the app (the script starts its own, after its fakes). `run-linux.sh` also exports
  `LINEA_HEADLESS=1` and `XVFB_DISPLAY` (equal to `DISPLAY`) once it has started its own Xvfb, and
  `capture-modes.sh` takes that pair, on Linux only, as the leave to open its window; a `DISPLAY` of a real
  desk is never enough, and a Mac still needs `CI=true` or `LINEA_ALLOW_WINDOWS=1`:
  ```sh
  bun run build
  cargo build -p linea --features control,tauri/custom-protocol
  LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh "sh scripts/macos/capture-modes.sh shots/linux"
  ```
  The Xvfb has no compositor, so those captures prove the sizes, not the transparency, shadow or corners (the
  Mac's do). The shots are cropped to the window by its place on the display (`scripts/headless/window-geometry.sh`,
  needs `xdotool` and `xwininfo`) and the run is in pt-BR.
- The gallery, for the eyes of whoever reviews the look: `bun run build && bun scripts/snapshots.ts [outDir]`
  (default `shots/gallery`) writes a PNG per screen and tone, `report.json` and an `index.html` that shows each
  capture next to its frame of the mockup sheets (`scripts/gallery-page.ts`).
- How the app opens, end to end (`src-tauri/src/opening.rs`: the window is born hidden and shown once, at its first
  screen's size). The suite starts and ends the app by itself, once per case, and reads every size the window had while
  it was on the screen (`seenSizes` in `linea-ctl state`); `LINEA_E2E_OPENING=1` selects it, and it runs on the three
  systems in `player.yml`:
  ```sh
  LINEA_E2E=1 LINEA_E2E_OPENING=1 sh scripts/headless/run-linux.sh "bun test tests/e2e/opening.e2e.test.ts"
  ```
- The system player over MPRIS, end to end (Linux; its own app instance, with the lyric sources on a
  local fake, so its 3 s limit measures the app and not the network; `LINEA_E2E_MEDIA=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_MEDIA=1 LINEA_LRCLIB_URL=http://127.0.0.1:17911 \
    LINEA_NETEASE_URL=http://127.0.0.1:17911 sh scripts/headless/run-linux.sh "bun test tests/e2e/media.e2e.test.ts"
  ```
- Linea's Home (`src/home/`, `src-tauri/src/ytmusic/home.rs`), which the app opens on with nothing playing: its shelves are
  YouTube Music's, asked for by the page. Its own app instance; the runners give a run that names no page an address
  where nothing answers, so that no test fills it from the real one. `LINEA_E2E_HOME=1` selects its suite:
  ```sh
  LINEA_E2E=1 LINEA_E2E_HOME=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/home.e2e.test.ts"
  ```
- The YouTube Music page as the player, end to end (its own app instance: the page is a local fake,
  `tests/media/ytmusic-fake.ts`, at `LINEA_YTMUSIC_URL`; `LINEA_E2E_YTMUSIC=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_YTMUSIC=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/ytmusic.e2e.test.ts"
  ```
  On macOS and Windows, `bun scripts/run-app.ts` as below. There `LINEA_E2E_SYSTEM=1` adds what the system itself shows of
  the page (needs `cargo build -p linea-media --example probe`, and `LINEA_MEDIAREMOTE_DIR` on macOS): the fake page then
  really plays a tone, so it is for the CI machines only. On macOS it also needs `LINEA_YTMUSIC_STORED=1`: WebKit tells
  the system nothing of what a page that keeps nothing plays, and that is what the page of a run is there without it.
  `LINEA_E2E_PART=2/4` runs the second of four parts of it (`tests/e2e/parts.ts`), which is how the CI divides it among
  machines: a test of this suite starts from `reset()` and counts on nothing of the one before it.
- The network gone and back, as the system says it (Linux; its own app instance, in a network of its own by a user namespace,
  whose only route the test takes away: nothing of the machine's changes. Run by hand, not in CI):
  ```sh
  LINEA_E2E=1 LINEA_E2E_NETWORK=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    sh scripts/headless/own-network.sh "bun test tests/e2e/network.e2e.test.ts"
  ```
- Linea's own player around that page, end to end (its own app instance, with the same local fakes: the search, the
  queue, the clip's place, the errors, links and window; `LINEA_E2E_PLAYER=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/player.e2e.test.ts"
  ```
  On macOS and Windows the same suite runs through `bun scripts/run-app.ts <command>`, which opens the
  app's window and so refuses to run without `LINEA_ALLOW_WINDOWS=1`. The CI machines
  (`.github/workflows/player.yml`) set it; a person sets it only to run the real-YouTube e2e on their
  own machine, knowingly (`scripts/youtube-real.ts`, below), never as a default.
- **On a Mac someone is using, out of sight:** the same suite with `LINEA_BACKGROUND=1` (macOS and
  control builds only), which needs no `LINEA_ALLOW_WINDOWS=1`:
  ```sh
  bun run build
  cargo build -p linea --features control,tauri/custom-protocol
  LINEA_BACKGROUND=1 LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts
  ```
  The app never becomes the active one, its windows are at alpha 0 and let every click through, there is
  no menu bar icon, and no click reaches a border: only `window --drag` drags
  (`src-tauri/src/control/background.rs`). WebKit draws a window at alpha 0 as any other; one hidden,
  minimized or off the screen it would freeze. `scripts/macos/watch-app.m` looks every 25 ms, from before
  the app starts until it is gone, and once is enough: the app in front, or a window of its own with any
  alpha, and it is killed and the run fails (exit 4). If the watch itself dies, the app and the command are
  killed at once too, with the same exit (`scripts/macos/watch.test.ts`). `LINEA_BACKGROUND_FORBID_ANY=1`
  checks the watch itself: that run must fail. Known gap: nothing minimizes there (the Dock would show it), so
  `minimized_the_window_has_no_size_to_keep_and_hidden_on_its_way_back_it_stays_hidden` does not run; CI covers it.
- `LINEA_SYNC_OFFLINE=1` (control builds only, read once at startup): the audio sync takes its audio
  only from the file the control server was given (`fake --audio FILE`, or `player audio ID FILE` for
  that player video), never from yt-dlp or YouTube; with no file, a session ends in
  `unavailable("no-equivalent")`. YouTube Music's lyrics (`crates/linea-core/src/lyrics/ytm.rs`) are then asked for only of
  the fake `LINEA_INNERTUBE_URL` names, and a video has only the captions the control server was given for it
  (`captions ID LANG FILE`, YouTube's `json3`). Every script that runs the app for tests sets it
  (`scripts/headless/run-linux.sh`, `scripts/run-app.ts`, `scripts/macos/capture-modes.sh`).
  Unset, or in release builds, the sync uses yt-dlp. The two runners also take an explicit
  `LINEA_SYNC_OFFLINE=0`, which only the real-YouTube e2e passes (see "YouTube Music" below); any other
  value is refused.
- Audio sync, end to end, with the real speech server and model (Linux; its own app instance, since
  `LINEA_LRCLIB_URL` and `LINEA_NETEASE_URL`, control builds only, point the lyric sources at a local
  fake for the app's whole life):
  ```sh
  cargo build -p linea-sync --example anchors --example transcribe
  LINEA_E2E=1 LINEA_E2E_SYNC=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 \
    LINEA_NETEASE_URL=http://127.0.0.1:17910 LINEA_YTMUSIC_URL=http://127.0.0.1:17911 LINEA_E2E_RUNTIME_DIR=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/sync.e2e.test.ts"
  ```
  `LINEA_E2E_SYNC=1` selects it (without it, it is skipped; with it, missing setup fails it). It is
  the only test that downloads the model and CrispASR, once, into `LINEA_E2E_RUNTIME_DIR`, before the
  app starts and timed apart (`scripts/headless/provision-sync-runtime.sh`); its 60 s limit covers
  only `found` to `corrected`. The fixture comes from `scripts/fixtures/make-sync-fixture.sh`.

- The same, for a song of Linea's own player: its audio comes from the page that plays it, as it loads
  (`src-tauri/src/ytmusic/audio.js` copies it, `audio.rs` says what it is worth, `crates/linea-sync/src/page.rs` has the
  contract), beside yt-dlp's. A piece stays in the page until the next ask names what comes after it, so an answer that
  is lost costs nothing: the same bytes are given again (`audio(load, n, at, ...)`). The page's own end is the track's
  when the two are within 1.5 s (`LENGTH_MS` in `session/supply.rs`): the list's length is rounded to the second. Linux, with GStreamer's plugins (base, good, bad); the page is a local fake with a real
  media source:
  ```sh
  LINEA_E2E=1 LINEA_E2E_PAGE_AUDIO=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 \
    LINEA_NETEASE_URL=http://127.0.0.1:17910 LINEA_YTMUSIC_URL=http://127.0.0.1:17911 LINEA_E2E_RUNTIME_DIR=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/page-audio.e2e.test.ts"
  ```

## YouTube Music

- **The window has three forms for any player**: one column, two and the bar, each with its button (`src/lib/forms.ts`),
  and one tree draws them all while something plays (`src/lib/Playing.svelte`, `places.ts`, `morph.ts`). A form's button
  never plays, pauses nor loads. The YouTube Music page plays out of sight and is only seen where the screen keeps a
  place for it (`src/player/pagePlace.svelte.ts`): the clip's, in two columns with "Video", or an ad's, in every form but
  the bar, which says there is one. Plan: `docs/plans/2026-12-24-modos-da-janela.md`.
- **With the clip**, every size the app itself gives the window has room for a 480 × 270 video, and nothing (glass,
  drag area, lyrics, search, queue, the top strip) is ever over it (`src/player/layout.ts`). It hugs its content: once
  the border a person drags is released, it takes the height its width gives, or the width its height gives, never under
  480 × 423 nor more than its screen holds (`src/player/fit.ts`). None of that is the window's own least size: a drag
  goes on past it to one column or to the bar, and at every height on the way there (or on Wayland, which never says when
  the border is released, so the window is never fitted) the video, and an ad, are as big as they fit, never gone.
- **Only a border drag that the person did and finished chooses a size**: it is what each form
  remembers (with the clip, the size the window ends at once fitted), and what leaves the locked bar (a drag taller than a
  bar). A size from the control CLI, the window manager, another screen or scale, a maximized, tiled, full screen
  or minimized window is none: the content fills it, and nothing is saved. Each system says itself that its border is
  being dragged (`src-tauri/src/pointer.rs`), and the page only reads the answer (`src/player/modeWindow.ts`): never
  work it out from the size the window is at.
- **Every size the page gives the window goes through `resize_window`** (`src-tauri/src/window_size.rs`), which also
  pulls back a window that grew past its screen's work area; the page has no leave to size or move the window
  by itself (`capabilities/default.json`: only its least and most sizes).
- **What plays is the YouTube Music page** (`src-tauri/src/ytmusic/`), a second webview of the `main` window: `page.js`
  runs in it and takes orders from Rust alone, `driver.rs` decides, `place.rs` says when it may be seen. The page of the
  app only says where the video goes (`player_place`) and shows the cover, or the page's failure with "Try again", while
  it is out of sight: out of the window with the size it had, never hidden. No capability names it (`capabilities/` go
  by webview), so no command of the app answers it. `main` has two webviews: `get_window("main")` and
  `get_webview("main")`, never `get_webview_window`.
  - It comes when Linea's player or the search opens, never for who only follows another player. One that dies, hangs
    or is not as Linea knows it is closed, and "Try again" opens a new webview; one the system reloads goes on by itself.
    That is with the song wanted playing. Paused, a silent page is no failure (the system stops the process of a page
    that does nothing): it is asked again, or opened again with its song, when it is needed (`Driver::needed`).
  - **YouTube chooses a clip's picture by the size the page has as the song is loaded**, and hardly changes it afterwards. So
    out of sight the page has the size the clip last rested at, or before the first one the whole window the clip is seen in
    (`Effect::Stays`, the one owner of that size). A place that grows as the song plays asks the player for a better picture
    and gives it back to "auto" (`ytmusic/picture.js`); `page.js` takes away what the player keeps of it as every page begins.
  - It keeps what a site keeps with the app's own things: an app given a `LINEA_CONFIG_DIR`, as every script gives, has
    its own and never reaches the person's (`ytmusic/storage.rs`; the e2es ask the webview itself).
  - No box of the page's or of the browser's is ever for the person: `beforeunload` goes no further, and a play in Linea
    answers "are you still there?" (`page.js`).
  - Signing in is Google's own page in a sheet over Home, a third webview over the page's own store (`ytmusic/account.rs`).
    Linea never reads a field, a cookie or a page of it, only where it goes: once Google sends it on to YouTube Music the
    sheet closes and the page opens anew, and the page says whether there is an account. Signing out (Home's menu, the
    tray) stops the music and takes what Google's and YouTube's sites left in that store (`ytmusic/forget.rs`), and the kept
    Home with it. The log never has the account, a title of Home or an address with its query.
  - A song and its clip are one item of the queue (`QueueItem::pair`), and YouTube Music gives them together to accounts
    alone. The player says which songs lack theirs (`take_pairs_request`) and the page asks with its session
    (`ytmusic/pairs.rs`); with no account nothing is asked. A clip that comes late never changes what plays: only the press
    of Music | Video does (`player_recording`).
  - Everything it tells the system it plays ends its artist with an unseen mark (`linea_media::own::OWN_MARK`, written by
    `page.js`): by it the system readers of macOS and Windows know the session for Linea's own, an ad's included.
- **The queue's next song is made ready before it begins** (`crates/linea-core/src/playback/ahead.rs`): its lyrics, into the
  cache they are always looked for in, and its cover, in memory alone (`src-tauri/src/pictures.rs`). Only once the song that
  plays has all it needs, and it stops if the queue changes. Never its audio nor its sync; and no other player says what comes next.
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
- **Seams, control builds only**, every one the app reads (`scripts/release/guard.sh`, run by `ci.yml` and `ui.yml` on
  the three systems and on every package, checks that none is in a release binary and that a control build has them
  all): `LINEA_LRCLIB_URL` and `LINEA_NETEASE_URL` (the lyric sources' base),
  `LINEA_ITUNES_URL` (the covers' iTunes, whose covers pass the image host check),
  `LINEA_INNERTUBE_URL` (the base of both searches, YouTube Music's and the sync's, and of YouTube Music's lyrics, whose thumbnails
  pass the image host check as thumbnails), `LINEA_YTMUSIC_URL` (where the YouTube Music page is; it needs a
  `LINEA_CONFIG_DIR`), `LINEA_YTMUSIC_STORED=1` (macOS: that page keeps its things in a store of
  its own, which stays in `~/Library/WebKit`), `LINEA_SYNC_OFFLINE` and `LINEA_BACKGROUND` (above), `LINEA_UPDATER_URL` and `LINEA_UPDATER_POLICY` (below, "Packages, updates and
  releases"),
  `LINEA_ONE_INSTANCE=1` (one Linea at a time, as the release: `src-tauri/src/instance.rs`),
  `LINEA_TRANSLATE_FAKE` (`1`, or a JSON file with what to say for each line: `src-tauri/src/control/translate.rs`;
  `linea-ctl translate-fake --hold on|off` stops its download at half, and lets it go),
  `LINEA_FAKE_TRACK` (the fake player's track, already playing when the app starts) and
  `LINEA_CONTROL_PORT` (the control server's own port, 17900; the app ends at once when it cannot listen on
  it). Every fixed port here is under 32768, where no system takes the source port of an outgoing connection
  (`scripts/ports.test.ts`). Outside the seams, images come only from `*.mzstatic.com` (covers, kept
  on disk) and `i.ytimg.com`, `yt3.googleusercontent.com`, `lh3.googleusercontent.com`, `yt3.ggpht.com`,
  `music.youtube.com` and `www.gstatic.com` (a video's thumbnail, a song's square art, an album's or a playlist's: never on disk, and
  only what is an image), `crates/linea-core/src/artwork/data_url.rs`. A control build logs to stderr (`src-tauri/src/log.rs`: the track's pipeline
  and the system player's reports at info, the rest at warn, so a warning is a real problem), which
  every runner keeps as the app's `app.log`. The control CLI drives the
  player: `player search | add | choose | play | remove | move | clear | open | leave | autoplay | page | sheet | look | crash | audio`,
  `window --size | --drag | --at | --hide | --show | --minimize` and `wait --player`. `--size` is a size asked for by the
  program; `--at` puts the window's corner at a point; `--drag` is the same resize as a person's border drag (the border held, then released), which
  the window fits to the clip. None simulates input. `hold --before | --after | --end` makes the app's next
  resize of its window wait, as on a slow machine (`src-tauri/src/control/hold.rs`), for a test to act meanwhile, 60 s at
  most; `hold --refuse` makes its next `stretch_window` fail, once. Both are in the app: the
  page reaches the app by `fetch` or by `postMessage`, so patching one of them does nothing on the other.
- **On Windows the page reaches the app by `postMessage` only** (`tauri.windows.conf.json`: `connect-src 'none'`).
  Tauri's other channel, a `fetch` to `http://ipc.localhost`, breaks in WebView2 when a window is asked for (an ad's link): a request under way around that moment may go on to port 80 of the machine after the app
  ran it, its answer is lost and Tauri asks again, so the command runs twice.
- **Its e2es with the fake page:** above, in "How to test".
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

## The browser's extension

- **It only adds to the track the system already shows**: which video a tab plays, its exact position and where the video is on
  the screen (`crates/linea-core/src/browser/`). The system's source owns the clock and the buttons, and without the extension
  all goes on as before. A tab is the track's when its page's own `mediaSession` names, raw, are the ones the system shows.
- **It reaches the app through the bridge** (`src-tauri/src/bridge/`), `http://127.0.0.1:17931`, always on: `POST /v1/report`
  and `POST /v1/preferences`, no more. Only the extension's own origin is answered (`EXTENSION_ORIGINS`; the manifest's `key`
  gives the id), the `Host` is checked, the body is JSON of 16 KB at most, and an answer never has lyrics, a title or the app's
  state. A web page cannot get past that. A program that runs as the person can forge an origin, and is out of the
  model: it can already read all that Linea keeps, and all it would gain is to say where a video is.
- **The extension and the app update each at its own pace** (`crates/linea-core/src/browser/report.rs`): what the app does not know is ignored, and
  a field added to the report has a default for who does not send it. `v` goes up only when a field changes its meaning.
- **A page's last word says so** (`left`): a track the system stopped naming, which the Mac's reader holds for 30 s, then goes in 1 s. A page that only falls
  silent, as when the person turns the extension off, ends nothing: who says what plays is the system.
- **On the video, `main` itself is the strip** (`src-tauri/src/attached/`): `policy.rs` says whether, `geometry.rs` where, and
  the page hands the window over and takes it back (`strip` in `App.svelte`), one operation of the line every other size waits
  in (`inWindow`). It goes there only with lyrics that have times, whenever they come. There it takes no press and no focus, saves no setting, and goes back to the exact place it had; a page that
  does not give it back in 1 s loses it. It never covers an ad, and never shows a window the person hid.
  - **Where the page starts in the browser's window** is worked out from its sizes; with something beside the page (a panel,
    vertical tabs) from the pointer's last move over it, and until there is one the strip stays away. The extension's worker does
    that sum, since it alone knows the zoom, and the pointer's own place never leaves the browser.
  - **On Windows each screen has its own way from the browser's coordinates to real pixels** (`attached/screens.rs`); on the
    other systems the whole desktop has one.
- **The app owns the "lyrics on the video" preference** (`extension.json` in the config dir); the extension's page asks for it
  and changes it there, and keeps no copy.
- **Nothing goes on before the person's yes** (`extension/consent.js`, the one owner of it): the manifest names no content script, and
  `background.js` puts them in YouTube's pages (`content-scripts.js`) once the person presses "I agree" on `options.html`, the
  page that opens as it is installed, and takes them out when they turn it off there. Without it the worker asks the app nothing; as it is taken back, the app hears
  once more what each tab said last, as of a page that goes, so that the strip leaves the video at once (`farewell`).
  What that page says is read, and `consent.js`'s `VERSION`, change with the report: a higher one asks again who agreed to less.
  The harness of the tests (`launchWithExtension`) agrees by that page's own button; `agrees: false` leaves it asking.
- The extension never reads a password, a cookie or a token, never blocks, skips or hides an ad, never presses a button of
  the page, and never patches the page's `fetch`. `extension/tests/manifest.test.js` has its exact permissions.
- Tests: `bun test ./extension ./scripts/extension`. The stores' package: `bun scripts/extension/pack.ts` (without the `key`, which they refuse);
  `extension.yml` uploads it on each push to `main`. What goes with it is in `extension/store/` and `extension/PRIVACY.md`: a permission or a
  field of the report that changes changes them too. The owner is who submits.
- **Its page in the store** is `EXTENSION_PAGE` (`src-tauri/src/bridge/invite.rs`), `None` until it is published: with it, the "nothing playing"
  screen has a line that opens it, for who never had the extension.
- With no browser: `bun tools/linea-ctl.ts extension report FILE|-` gives the app a report as the extension would, and
  `wait --attached true|false` waits for what comes of it.
- With the app, end to end (its own app instance; a Chrome for Testing in `CHROME`, from
  `scripts/extension/chrome-for-testing.sh`; `LINEA_E2E_EXTENSION=1` selects it):
  ```sh
  LINEA_E2E=1 LINEA_E2E_EXTENSION=1 LINEA_ONE_INSTANCE=1 LINEA_HEADLESS_WM=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 \
    LINEA_NETEASE_URL=http://127.0.0.1:17910 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/extension.e2e.test.ts"
  ```
  On macOS and Windows, on the CI's machines alone (`extension.yml`), through `bun scripts/run-app.ts`: it opens a browser's
  window too, so `LINEA_BACKGROUND=1` does not do.
- **On the real YouTube** (`tests/e2e/extension-youtube.e2e.test.ts`, `LINEA_E2E_YOUTUBE=1`): the id, the position, the strip, the
  lyrics and the sync, on machines with a residential IP and only when their owner chooses to. The browser is muted, nobody is
  signed in, and it stops at YouTube's first anti-bot answer:
  ```sh
  cargo build -p linea-sync --example transcribe
  LINEA_E2E=1 LINEA_E2E_YOUTUBE=1 LINEA_SYNC_OFFLINE=0 LINEA_E2E_RUNTIME_DIR=<dir> LINEA_HEADLESS_WM=1 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/extension-youtube.e2e.test.ts"
  ```
  Mac and Windows: `LINEA_ALLOW_WINDOWS=1 bun scripts/youtube-real.ts <run id | .tgz> --extension`.
- **On a person's Mac** (a Retina screen, YouTube's names, the test above), only when that person chooses to: `scripts/extension/owner-mac.ts`. `--check` opens
  nothing and says what is in the way; all it writes and starts goes at the end or at a Ctrl-C, and `--undo` clears a killed run (`leftovers.ts`).
- The gate (`tests/extension/`, `.github/workflows/extension-gate.yml`) measures in real browsers what all this depends on; its
  numbers are in `docs/spikes/extension-gate.md`. `LINEA_CHROME_BRANDED=1` runs it in the Chrome people have, which takes no
  `--load-extension`.

## Packages, updates and releases

- **What is in a release and what is not**: `scripts/release/forbidden-strings.txt` is the one list of the control build's
  texts, and `scripts/release/guard.sh` looks for them in the binary inside every package. A new seam goes in the list in
  the same commit (`release-config.test.ts` compares it with the code).
- **Packages** (`.github/workflows/packages.yml`): each system has a script that prepares what the package carries besides the
  app and prints a config for `tauri build --config` (`scripts/macos/stage-bundle.sh`, `scripts/release/stage-linux.sh`,
  `stage-windows.ps1`), and one that looks at the result (`verify-macos.sh`, `verify-linux.sh`, `verify-windows.ps1`).
  The Linux ones also open and play in a clean container (`verify-linux-clean.sh`, needs docker). The least Linux is Ubuntu
  24.04 or Debian 13.
- **Icons**: the two drawings are `src-tauri/icons/app-icon.svg` and `menu-bar.svg` (macOS's menu bar never has the app's icon);
  `sh scripts/release/make-icons.sh` writes all the others from them.
- **Updates** (`src-tauri/src/update/`, `app_exit.rs`): found and downloaded by themselves, installed only as the app ends, by
  the table of `rules.rs`; a `.deb`, or a folder the person cannot write to, is only told. The window says it on the Home of
  Linux alone (`notice.rs`): what is only told, and what waits where no tray can end the app. Every way out of the app goes
  through `app_exit`, and the ports only one app can have are left before the next one is opened (`port.rs`). A config with no `plugins.updater` looks for nothing. Control builds look only at
  `LINEA_UPDATER_URL`, with `LINEA_UPDATER_POLICY=self|notify`; both are needed. `linea-ctl update [check | restart |
  open]`, `quit [--as-system]` and `wait --update STATUS` drive it. End to end, with two real packages:
  ```sh
  bash scripts/release/build-update-fixture.sh <dir>
  LINEA_HEADLESS_ONLY=1 LINEA_E2E_UPDATE=1 LINEA_UPDATE_FIXTURE=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/update.e2e.test.ts"
  ```
  On macOS and Windows it installs the app and writes to the session's environment: CI machines only.
- **Keys**: the public half of the owner's updater key is in `tauri.conf.json`, and `release-config.test.ts` holds it there
  (`OWNER_KEY`): with another one, no installed Linea could take a new version. The private one and its password are the
  repository's secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, which only `release.yml` reads;
  the owner made them with `bash scripts/release/owner-key.sh`. A `tauri build` of your own has no key: give it
  `--config '{"bundle":{"createUpdaterArtifacts":false}}'`.
  Every other build signs with a key made for the run (`scripts/release/updater-key.sh`). Only the build itself is given
  one (`scripts/release/signed.sh`): no step after it finds it.
- **A release**: the version is `src-tauri/Cargo.toml`'s (and `package.json`'s, the same), its notes are
  `docs/releases/v<version>.md`, and the tag `v<version>`, with no suffix, makes a draft (`release.yml`). The owner alone
  tags and publishes. The repository's variable `LINEA_MAC_SIGNING` says how the Mac's is signed: `adhoc`, or
  `developer-id`: signed with the owner's certificate and notarized by Apple, the app and its `.dmg`. The owner gives the six
  `APPLE_*` secrets once, with `bash scripts/release/owner-apple.sh`; only the build and `notarize-dmg.sh` get them
  (`with-apple.sh`). To try it with no tag: `gh workflow run package-signed.yml`.
- **The `.dmg`'s window** is `scripts/release/dmg/`: `background.html` drawn by `draw.sh`, and written into the image by
  `make-dmg.sh`, with no Finder.

## Under each line of the lyrics

- **How a line in Japanese, Chinese or Korean reads** (`crates/linea-core/src/lang/romanize/`): rules and dictionaries in the
  app, with nothing downloaded. The script of each stretch says who reads it, and the language of the whole lyrics only decides
  the Han (`lang::language_of`, the one owner of the language, the audio sync's too). It comes in the same state as the lyrics
  (`LyricsState.romanization`), in every form but the bar and the strip on a video, which are one line.
- The dictionaries are files of the repository, made by `scripts/dictionaries/` (`make-ipadic.sh`, `make-pinyin.ts`): never edit
  them by hand. A reading that is wrong is put right in the tables of those scripts, or in `ja.rs`. To read some lines:
  `cargo run -p linea-core --release --example romanize -- FILE`. The letters of pinyin that the interface's font does not have
  are a file of their own (`scripts/fonts/make-inter-pinyin.sh`).
- **What a line says in the person's language** (`crates/linea-core/src/playback/translation.rs` has the types, the only ones;
  `linea-translate` speaks them) goes under how it reads. The lyrics never wait for it: only the hub's `tick` starts it, for
  lyrics that are on the screen already, and it comes in batches from the line being sung. One session per lyrics, with a
  number: another track, other lyrics, another target or the translation turned off drop it, and what a dropped one says
  goes nowhere.
- It is off until the person turns it on, and **no model is downloaded before that**. What it is doing is a pill beside the
  sync's (`src/lib/translationPill.ts`, drawn by `Pills.svelte`): the download's percent and the lines done are in the ring
  and the label, never in the text; done, it goes.
- What the person wants there is `aux-lines.json` (`src-tauri/src/aux_settings.rs`), changed by the tray and by
  `linea-ctl aux [--romanize on|off] [--translate on|off] [--target system|pt|en]` through the same `set_aux`. No file may be
  called `aux.*`: Windows takes none by that name.

## Speech runtime

One model and one runtime, everywhere (decided 2026-12-07):
- **Model:** Cohere Transcribe 2 Nano, GGUF Q8 (`cohere-transcribe-2-nano-q8_0.gguf`, 504 MB, Apache-2.0),
  revision and sha256 pinned in `crates/linea-sync/src/asr/provision.rs`. Downloaded on first use to
  `$LINEA_CACHE_DIR/models`, never shipped in the installer.
- **Runtime:** CrispASR v0.8.57 (MIT), a local server, started by the first session that needs it. It rests after 5 min
  with no session, unless the track that plays is in its last minute (`asr/rest.rs`), and the next session starts it again. Linux and Windows use the pinned release
  builds (Vulkan or CPU, by the capability rule in `asr/mod.rs`); the Mac uses the Metal build from
  `scripts/macos/build-crispasr.sh`.
- **The sync tries again by itself** while the track plays, never paused, when what failed may pass (`playback/sync.rs`, `Tries`): the
  search, the download or the model's download after 15, 60 and 180 s, and YouTube's anti-bot answer once, after 30 minutes, each with its
  own count. Nothing asks the person to.

## Translation runtime

Local, with no server (spec 4.6). The app reaches it by `AuxTranslation` (`src-tauri/src/app_state.rs`), one translator for its
whole life, which starts and ends the engines; what is on the screen is in "Under each line of the lyrics".
- **One table says which engine** (`crates/linea-translate/src/route.rs`): into Portuguese, English and Spanish go to Opus-MT and
  all else to Qwen; into English, all to Qwen. Lyrics in the person's language already are not translated.
- **Opus-MT** (`opus-mt-tc-big-en-pt`, `opus-mt-tc-big-itc-itc`, CC-BY-4.0, ~200 MB each): CTranslate2 in int8, inside the
  process, on the CPU. Both take `>>pob<<`, or they write the Portuguese of Portugal. `scripts/translate/convert-opus.sh`
  makes the two archives, the same bytes every time; the app downloads them from the repository's release `translate-models-1`.
- **Qwen3 4B Instruct 2507** (Q4_K_M, 2.5 GB, Apache-2.0): the official `llama-server` of llama.cpp b13368. On Linux and
  Windows it takes the build that `backend.json` names, one choice for it and for the speech server; the Mac's is Metal. The
  AppImage brings the libraries it needs and a desktop may lack, in a folder of their own (`stage-linux.sh`, `llama.rs`).
- **A translation is in the writing of the person's language** (`writing.rs`, one table): the grammar that Qwen answers by lets it write no
  other, and a line of any engine that still has a letter of another one is left without a translation.
- **How good it is** was judged blind, line by line (`docs/spikes/sync-gate/results/translation.md`): judge a new model or another prompt
  the same way, with the two made-up songs, and change `PROMPT_VERSION` with the prompt.
- **An engine is in memory only while some lyrics need it** (`linea_runtime::WhileUsed`, `local.rs`): it goes as the translation is
  turned off, after 5 minutes with nothing to translate, and with the app, however that ends. The app, end to end, with the real
  server (`LINEA_E2E_TRANSLATOR` is a folder with a cache's `models/` and `bin/`; `verify-linux-clean.sh` makes one of 60 MB):
  ```sh
  LINEA_HEADLESS_ONLY=1 LINEA_E2E_TRANSLATOR=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/translator-ends.e2e.test.ts"
  ```
- **Everything is pinned** by revision and sha256 (`provision.rs`) and downloaded on first use to `$LINEA_CACHE_DIR`.
- **The sync goes first** (`linea_runtime::Accelerator`): a chunk of audio waits for no batch of lines, and no batch starts while
  there is a chunk. `llama-server` runs at a low priority, and is stopped (`linea_proc::Pause`) while one of a song's first 3
  chunks runs and its lyrics have no times from the audio yet.
- **The line being sung goes first too**: a session is told where the song is as it plays, and each batch starts there.
- **On Windows every program of the workspace has the C++ runtime inside it** (`.cargo/config.toml`), as CTranslate2 asks; OpenMP's
  DLL stays outside, and the installer sees to it, as to those of the servers. **The app opens without it**: `linea.exe` only
  loads it as an Opus-MT is first used (`/DELAYLOAD`, `src-tauri/build.rs`), after a look at whether it is there (`local.rs`), and
  `verify-windows.ps1` starts the app with it taken away.
- `translate_gate` translates files as the app would, and measures it:
  ```sh
  cargo build --release -p linea-translate --example translate_gate
  LINEA_CACHE_DIR=<dir> target/release/examples/translate_gate [--target en] crates/linea-translate/examples/lyrics/ko.txt
  ```
  `translate-gate.yml` runs it on the three systems with made-up lyrics; no real song's go to git or the CI. The numbers are in
  `docs/spikes/sync-gate/results/translation.md`. `translate-app.yml` runs the app itself with the real models
  (`tests/e2e/translate.e2e.test.ts`, `LINEA_E2E_TRANSLATE=1`): a song by each, and the sync's time with and
  without the translation on the same processor. On a person's Mac, only when they choose to: `scripts/translate/measure-mac.sh`.

## Rules

1. **One owner per decision, with an explicit and tested choice rule.** A deterministic choice by platform
   or language is fine. A trial-and-error chain ("try A, if it fails try B") is not.
2. **Lyrics never come from speech recognition, nor from captions.** Audio is used only to sync lyrics that already exist, and
   so are the captions a person wrote for the video that plays (never the automatic ones): they give the times until the
   audio does (`crates/linea-sync/src/captions.rs`).
3. **No synthetic clicks.** Drive the app through the control CLI, never by simulating input.
4. Tests never play audio or open windows on a developer's desktop: app tests run under Xvfb with no
   audio device, or, on a Mac, with `LINEA_BACKGROUND=1`: never seen, never in front, silent, and watched
   the whole run (see "How to test"). The one exception is the owner's: the real-YouTube e2e on macOS and Windows
   (`scripts/youtube-real.ts`) opens the app's window and plays sound, and runs on a person's machine
   only when that person chooses to, with `LINEA_ALLOW_WINDOWS=1` set by hand (see "YouTube Music").
5. The control CLI exists only with the `control` cargo feature; release builds must not contain it.
6. Every transplanted file starts with `// Origem: lyric-overlay-plus <ref>:<path>`.
7. No personal infrastructure in this repo: no hostnames, IPs, machine names or agent memories.
