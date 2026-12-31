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
- Core: `cargo test -p linea-core` (the CI runs it on Linux and on Windows, whose files have rules of their own).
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
- The window on a Wayland desktop, end to end (Linux): `LINEA_HEADLESS_WAYLAND=1` gives `run-linux.sh` a sway on no screen in the
  place of the Xvfb (`scripts/headless/sway.sh`), which says of itself what COSMIC does. It holds what the app decides there
  (below, "The window on Linux"), and not COSMIC's own ways, which only COSMIC has; `LINEA_E2E_WAYLAND=1` selects it:
  ```sh
  LINEA_E2E=1 LINEA_E2E_WAYLAND=1 LINEA_HEADLESS_WAYLAND=1 LINEA_LRCLIB_URL=http://127.0.0.1:17912 \
    LINEA_NETEASE_URL=http://127.0.0.1:17912 sh scripts/headless/run-linux.sh "bun test tests/e2e/wayland.e2e.test.ts"
  ```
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
- The first opening (`src/onboarding/`) is the window itself, with a song of Linea's own (`demo` in `App.svelte`: no player
  hears of it and none of its settings are kept), until `onboarded` is in `settings.json`; with a song on already, only its
  mark is. Every runner seeds `{"onboarded":true}` in the config it makes, so the suites start on the app's own screens;
  the tests of the opening start apps that never had it. An app with an empty config shows it.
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
- What comes out of the computer (Linux; its own app instance, with a sound server of the run's own whose one output leads
  nowhere, `scripts/headless/sound.sh`: nothing sounds, and nothing of the computer's is reached): a song that the server lost is
  put anew in the output, and one whose server went is given to the page again once there is another, both by the rule of
  `src-tauri/src/ytmusic/output.rs`. It needs PipeWire up to 1.0, WirePlumber 0.4,
  pipewire-pulse, `pactl` and `cc`, as in Ubuntu 24.04, GStreamer's plugins that the `.deb` asks for, and a route out: without one the page gives a song up in 2 s, for want of
  a network (`own-network.sh` in the place of `run-linux.sh` has one that leads nowhere):
  ```sh
  LINEA_E2E=1 LINEA_E2E_SOUND=1 LINEA_HEADLESS_SOUND=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
    LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
    LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/sound.e2e.test.ts"
  ```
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
  and one tree draws them all while something plays (`src/lib/Playing.svelte`, `places.ts`, `morph.ts`). Home is no form, and lights
  no button, but the way there and back is the same: for that way alone the tree goes to the song's bar at its foot, over the shelves
  (`passing` in `App.svelte`). A form's button never plays, pauses nor loads, and Music | Video never changes the form. The YouTube
  Music page plays out of sight and is only seen where the screen keeps a place for it (`src/player/pagePlace.svelte.ts`): the clip's,
  in one column and in two with "Video", or an ad's, in every form but the bar, which says there is one. Plan:
  `docs/plans/2026-12-24-modos-da-janela.md`.
- **The clip in one column has the lyrics on it, or under it**, by the button beside the queue's (`lyricsOnVideo`, kept; on it at
  first), which is there only then. The form is `formOf`'s to say (`src/lib/forms.ts`): with the lyrics on the clip the width says
  nothing of it, and only a button leaves one column.
  - **On it** (`immersive`), the clip is the window, 16:9 from edge to edge: 800 × 450 at first, never under 640 × 360. The line that is
    sung and the next one (`src/player/Caption.svelte`), and all of the cover's column where that one has it, are over it, and only the
    top and the foot are darker. A clip of another shape is whole, in the middle, with the background around it.
    `src/player/immersive.ts` alone says all of it. What the lyrics' own screen would say (none, no timing, not loaded) the
    sync's pill does (`pillFace`), and how a line reads (below, "Under each line of the lyrics") is not said there.
    On the way to another form no line is seen twice (`captionSeen`, `listSeen` in `places.ts`): one that wraps alike in both is one all the way, and
    one that does not leaves before the other comes, and the bar's then, as the list in two columns, only with the clip past its place.
  - **Under it** (`clipColumn`), the clip is at the window's top, from side to side, and melts into the lyrics: 600 × 716 at first, never
    under 480 wide; on a screen that does not hold it, narrower, and then the type gives way (`src/player/columnClip.ts`).
  - Each has its size (`lastImmersiveSize`, `lastColumnClipSize`), apart from the cover's, so "Music" gives that one back.
- **Who is over whom, by one rule** (`is_under` in `src-tauri/src/ytmusic/place.rs`; `Driver::goes_to` has the order of each step): Linea's
  page and the one that plays are two webviews side by side, and over is whoever takes the presses there. Linea's, transparent in the clip's
  place, where it has controls over the clip (one column, on it or under it); the video's in all the rest, before every `load`, and in an ad
  always. `docs/spikes/video-imersivo.md` has why, and `ytmusic/order.rs` how, by system; GTK draws by it because of `draws_in_order`.
  - Linea's background opens in the clip's place alone (`linea://video-through`, `src/player/through.svelte.ts`), and the page never
    leaves or moves from under it before the background is painted back (`Effect::Cover`, 250 ms at most): between the two the desktop
    would show. For an ad the page goes over first, at the size it has. Once the ad has ended the background opens first, still under the
    video (`Effect::Through`, waited for as much), and only then does Linea go over it: the other way round its background hides the video.
  - `backdrop-filter` does not reach another webview: over the clip, glass is a dark translucent color (`solid` in `Volume.svelte`).
  - `linea-ctl window --under X,Y` says whose a point is, and the keyboard, as the system has it.
- **During an ad nothing is over the video**: no control, caption, shade, panel nor drag area, at any frame, and it takes the clicks.
  With the clip in one column the window makes room for them and the video stays still on the screen: 48 px over it and what the
  title's block needs under it (800 × 647; 600 × 764 with the lyrics under it), all of it down where the screen has no room above
  (`ad_room` in `src-tauri/src/window_size.rs`). With the queue or the search open the video is smaller, beside them (800 × 467). The
  room goes with the ad, and no size with it is remembered. The page asks the window which way it will grow (`ad_lift`) and paints that
  before it does, so that nothing jumps (on Linux the window's place and size are one request to the X server, `put_whole`: GTK's own two
  show the video 48 px off for a frame, as window managers that put it inside a window of their own still do). As the room
  comes and as it goes, what is under the clip stays where it is on the screen (`src-tauri/src/foot.rs`, one way per system): the
  window and the page's picture of the new size are seen one before the other, and all of it was that much off, with the desktop at the
  foot. The page says when it is painted (`ad_drawn`); on Windows and on a Mac that is still not on the screen, and whatever goes
  over or away by the page's word waits for that too (`on_the_screen`). A panel that opens or closes meanwhile takes one step, with the ad never out of sight
  (`adSteps` in `App.svelte`). Without an ad only the clip in one column has anything over it; in two columns nothing ever is.
- **With the clip**, every size the app itself gives the window has room for a 480 × 270 video. In two columns (`src/player/layout.ts`) it hugs its content: once
  the border a person drags is released, it takes the height its width gives, or the width its height gives, never under
  640 × 423 nor more than its screen holds (`src/player/fit.ts`; one column's are its own two files'). None of that is the window's own least size: a drag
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
  by itself (`capabilities/default.json`: only its least and most sizes). As the song and its clip change places, and the lyrics go
  onto the clip or under it, the window's right end stays where it is (`Stays`), and with it the button that was pressed.
- **The window on Linux** (`src-tauri/src/desktop.rs`, the one owner of what the session lets it do): it is an X11 client wherever
  there is a `DISPLAY`, a Wayland desktop's XWayland too, unless `GDK_BACKEND` leaves X11 out (`wayland` alone). COSMIC tells every
  Wayland window that floats that it is tiled, and GTK 3 then never changes its size. COSMIC also frames every window (round
  corners, a line, a shadow): there the page rounds nothing of its own (`data-framed`), and while a change of form has the window
  bigger than what it shows, `outline.rs` says at each drawing where the content ends. The others are told nothing. And it puts no
  window where it asks to be, but takes the asking for the size the window had: there none is asked to move (`Desktop::places`). At a scale
  that is not whole X11 gives the whole one under it: Linea is drawn smaller than asked for, and never zoomed and cut.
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
    Home with it. The log never has the account, a title of Home or an address with its query. An account that signs in on its
    company's own site (Okta, Azure) is refused there, and the sheet says so.
  - YouTube's question of consent (the European Union, with no account) is put to the person in that same sheet, never answered
    for them. It opens by itself only for who asked for what YouTube Music alone gives (`Effect::Consent`: a song wanted playing, a
    list, Home's button). Elsewhere the screen says there is a question, with "Answer". Answered, yes or no, the page opens anew
    and the song that waited plays.
  - A song and its clip are one item of the queue (`QueueItem::pair`), and YouTube Music gives them together to accounts
    alone. The player says which songs lack theirs (`take_pairs_request`) and the page asks with its session
    (`ytmusic/pairs.rs`); with no account nothing is asked. A clip that comes late never changes what plays: only the press
    of Music | Video does (`player_recording`).
  - What YouTube Music says of the two stands. Only of a song it **said** it has none of does its public search decide
    (`take_pair_search`, `YouTubeMusic::other_recording`, no account, never through the page), by one rule
    (`crates/linea-core/src/youtube/recording.rs`): the song's only official video (`OMV`, no upload else), whichever of the
    two asks, with the same artists, the same name with no other word on the recording ("(Live)", "(lyrics)") and a length
    within 1 s (`SAME_LENGTH_MS`, which has the measurement: with no map the two are taken to start together). With none, or
    two, the song stays alone; a clip finds its song by the same
    rule. It is asked for the current song and the 3 after it, one at a time, once each, never while a song is on its way; no
    answer is not "there is none", and is asked again later.
  - What the account thinks of the song that plays (`PlayerState::rating`: none, liked, disliked; absent with no account, or not known yet) is of the
    recording that plays, since YouTube Music keeps it by `videoId` and a song and its clip have each their own. The page asks for it
    once each time a song comes to play, and makes the change with its session (`ytmusic/rating.rs`). `player_rate` shows a press at
    once and takes it back if YouTube Music refuses it, and never tries again by itself. The two buttons (`src/lib/Rating.svelte`) are there
    while `PlayerState::rates` says so, which no change of song makes blink: an account, and a song that takes a rating.
  - A song disliked as it plays leaves in 2 s for the next one, if there is one (`PlayerState::leaving_to`), which waits paused
    if this one was. `Inner::leaves_to` alone says whether it still leaves: not once the dislike is taken back, by whoever it is. Its sound goes
    down by a factor of the page's own (`fade` in `page.js`), never by the volume, which stays what it was in the state, in `queue.json`
    and in what the page is told: nothing has to be put back, and a page with nobody to end its fade ends it by itself.
  - Everything it tells the system it plays ends its artist with an unseen mark (`linea_media::own::OWN_MARK`, written by
    `page.js`): by it the system readers of macOS and Windows know the session for Linea's own, an ad's included.
- **The volume is of whoever plays, by one fixed table** (`NowPlayingSource::volume`): Linea's own player on the three systems, and
  on Linux the MPRIS players that take one (`linea_media::mpris`, `NO_VOLUME` has the exceptions); on macOS Spotify and Apple Music, by
  Apple Events (`mediaremote/apple_events.rs`); on Windows the app's audio sessions, all of them, but a browser's, which are every
  tab's (`gsmtc/mixer.rs`). A player with none has no
  speaker in the window, and nothing is tried to find out. Only Linea's own player remembers a level (`Queue::volume`, never a
  mute, so it never opens silent). The page is told it before each song, ad and new page (`page.js`, `keepLoud`), and another one it says
  after that is somebody's, which Linea follows.
- **macOS asks the person before Linea may even read Spotify's volume**, and what brings its question is their first use of the
  speaker, never a look (`Loudness::Unasked`, "unasked" in the state, until then: a speaker with no level). `ask_volume` is the one
  way to the question; reads, changes and control builds never ask. A no is a player with no volume, until it is changed in the
  system's settings. The texts are in `src-tauri/Info.plist` and `src-tauri/macos/*.lproj`.
- **The volume's pill** (`src/lib/Volume.svelte`) opens in the transport's row, never over the video nor, but under the smallest covers, the
  pause; its place and the queue's button's, at the row's other end, are `places.ts`'s. At Home the queue's button stays in the top bar.
- **The queue's next song is made ready before it begins** (`crates/linea-core/src/playback/ahead.rs`): its lyrics, into the
  cache they are always looked for in, and its cover, in memory alone (`src-tauri/src/pictures.rs`). Only once the song that
  plays has all it needs, and it stops if the queue changes. Never its sync; and no other player says what comes next.
  - Its sound is the page's: `Driver::prepares` tells it the next id (`prepare` in `page.js`, the player's own
    `preloadVideoByPlayerVars`), once per song whatever comes of it, after the one that plays has played for 1 s with that same
    one next. The load then finds it ready by its id alone: say anything more of it to the player and it is another one.
  - Around the end of a song the page is read every 40 ms (`Driver::ends`), and not every 250.
- **Two searches, two decisions, one searcher each** (no key, no fallback):
  - **the 🔍 of both windows is YouTube Music's** (`crates/linea-core/src/youtube/music.rs`, the
    WEB_REMIX client): the song a person wants. It keeps songs (art tracks) and videos, in YouTube
    Music's order, and leaves out artists, albums, playlists and episodes; the lengths come from its
    `music/get_queue`. `scripts/fixtures/capture-youtube-music.sh` captures its test answers. The clip of a song that YouTube
    Music gives with none is looked for there too (above, "A song and its clip").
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
  `LINEA_FAKE_TRACK` (the fake player's track, already playing when the app starts) and
  `LINEA_CONTROL_PORT` (the control server's own port, 17900; the app ends at once when it cannot listen on
  it). Every fixed port here is under 32768, where no system takes the source port of an outgoing connection
  (`scripts/ports.test.ts`). Outside the seams, images come only from `*.mzstatic.com` (covers, kept
  on disk) and `i.ytimg.com`, `yt3.googleusercontent.com`, `lh3.googleusercontent.com`, `yt3.ggpht.com`,
  `music.youtube.com` and `www.gstatic.com` (a video's thumbnail, a song's square art, an album's or a playlist's: never on disk, and
  only what is an image), `crates/linea-core/src/artwork/data_url.rs`. A control build logs to stderr (`src-tauri/src/log.rs`: the track's pipeline
  and the system player's reports at info, the rest at warn, so a warning is a real problem), which
  every runner keeps as the app's `app.log`. The control CLI drives the
  player: `player search | add | choose | play | remove | move | clear | open | leave | autoplay | rate | page | sheet | look | crash | audio`,
  `window --size | --drag | --at | --hide | --show | --minimize` and `wait --player`; `volume N` is what the window's speaker asks for, and
  `fake --volume N [--asks allow|deny]` gives the fake player one (with `--asks`, one the person is yet to be asked about). `--size` is a size asked for by the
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
  and `POST /v1/preferences`, no more. While another program has the port, that same one is asked for every 3 s (`AGAIN`), never
  another, and the extension's page says so when what answers is not Linea. Only the extension's own origin is answered (`EXTENSION_ORIGINS`; the manifest's `key`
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
- **What the AppImage plays with** is `scripts/release/gstreamer-plugins.txt`, the one list of its GStreamer plugins, each with
  who asks for it. Tauri's bundler takes the folder `GSTREAMER_PLUGINS_DIR` names, which `stage-linux.sh` fills from the list,
  so every build of an AppImage gives both; without them it takes every plugin of the machine. H.264 is decoded by an FFmpeg with
  that alone, which `build-h264.sh` makes from the source of Ubuntu's package. `verify-appimage.sh` fails one
  with a plugin more or less than the list, and `verify-linux.sh` a release over its most bytes. In the clean container the
  page plays each format of YouTube Music, and the test hears it (a sound server in a container beside it) or looks at its
  picture. A plugin that a new WebKitGTK asks for shows there, as an element that is not found.
- **Icons**: the mark is one line that turns into a written L. Its three drawings are in `src-tauri/icons`: `app-icon.svg` (the
  Mac's), `tile.svg` (with no margins: the other systems' and the browsers' small ones) and `menu-bar.svg` (the shape alone).
  `sh scripts/release/make-icons.sh` writes all the others from them, the extension's too.
- **Updates** (`src-tauri/src/update/`, `app_exit.rs`): found and downloaded by themselves, installed only as the app ends, by
  the table of `rules.rs`; a `.deb`, or a folder the person cannot write to, is only told. The window says it on the Home
  (`notice.rs`): what is only told, on Linux, and what waits wherever the end of the session installs nothing (Windows and Linux).
  There the package stays on the disk, and the next run takes it by its signature, with no download. Every way out of the app goes
  through `app_exit`, and the ports only one app can have are left before the next one is opened (`port.rs`). A config with no `plugins.updater` looks for nothing. Control builds look only at
  `LINEA_UPDATER_URL`, with `LINEA_UPDATER_POLICY=self|notify`; both are needed. `linea-ctl update [check | restart |
  open]`, `quit [--as-system]` and `wait --update STATUS` drive it. End to end, with two real packages:
  ```sh
  bash scripts/release/build-update-fixture.sh <dir>
  LINEA_HEADLESS_ONLY=1 LINEA_E2E_UPDATE=1 LINEA_UPDATE_FIXTURE=<dir> \
    sh scripts/headless/run-linux.sh "bun test tests/e2e/update.e2e.test.ts"
  ```
  On macOS and Windows it installs the app and writes to the session's environment: CI machines only.
- **With no tray** (`tray_shown`, asked anew each time; GNOME has none by itself) the window's X quits Linea, and Home's "…" menu
  has the tray's items that are nowhere else (`window.rs`: `close_window`, `app_menu`, and `press`, the one place that says what
  an item of either menu does). A run under Xvfb has none: `window --hide` hides there, and a click on the X ends the app.
- **The log a person can send** (`src-tauri/src/log_file.rs`): `logs/linea.log` in the cache, two files of 256 KB at most, in
  every build. Nothing of what plays nor of who listens goes in: a field that is text is left out unless it is in `WORDS`, and
  what an error says is cleaned. Never put a title, an id or a name in a log's message itself.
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

## What the window is told, and when the players are read

- **The window hears only what changed, and nothing while nothing does** (`Told`, `crates/linea-core/src/playback/told.rs`): the ticker still
  looks 4 times a second, and `linea://state` has the parts of the state that are not as they were last told. A new field of
  `AppState` that the window needs goes in one of its parts. The control CLI's `state` is the whole state, as ever.
- **The clock is an anchor**: where the song was, when, and how fast it goes. It is told again only when a reading is more than 30 ms from
  what the last one says (`DRIFT_MS`): a pause, a jump, another speed, a computer that slept.
- **Every message has the next number** (`src/lib/stateFeed.ts`): a page that has just come, lost one or is on the screen again asks for the
  whole (`state_now`). So nothing in the page may count on a message coming by itself: what waits for a player to do as
  it was asked looks again by a timer of its own.
- **A player is read as the system tells of a change** (`crates/linea-media/src/wake.rs`), and at a pace of its own only for what the system does not
  tell, by one function of each system, only while the window is on the screen: on Linux the position of what plays (250 ms); on
  Windows the event that a manager may miss (2 s, `RENEW_MS`); on the Mac the volume of Spotify and Apple Music, which no notice tells
  (1 s, 5 s while paused). Windows' mixer tells of its own.

## What is kept on the disk

- **What the person chose or left** (the settings, the queue, what goes under the lyrics, the extension's preference) is in the
  app's memory, which reads its file once, and is written by `KeptFile` (`crates/linea-core/src/disk/kept.rs`), on a thread of its
  own. What the disk refuses is given to it again, a few times by itself, with the next change and as the app ends
  (`save_on_exit`). A file that is there and cannot be read is not written over.
- **Every file is written by `disk::write_whole`**, whole or not at all. On Windows a file another program has open may be refused
  to who replaces it: that is waited for, 300 ms at most, and never answered by writing in the file itself. `tempfile`'s `persist` is
  not for this: there, any program reading the file makes it fail.

## What is kept in the memory

- **An animation that script makes is let go** (`src/lib/animations.ts`): WebKit keeps each one for as long as the page is
  there, ended or cancelled, with its element and what its `onfinish` reaches, which was a whole list of lyrics for every song. Svelte's
  own too: an element with an `out:` transition has `{@attach letGoOnLeaving}`. A transition of the CSS's is never taken in script
  (`getAnimations`): held by it, it stays; without its effect, WebKit ends the page. `transition: none` ends it.
- **No font, nor custom property that others inherit, is of a single frame**: the engine keeps a font, and a style of all that is
  under, for every value. On the way between two forms the fonts go in steps (`inSteps`) and each row wears its own `transform`.
- `ytmusic.e2e.test.ts` holds both by what the page does on every system, and by the memory itself on Linux (`tests/e2e/kept-in-memory.ts`).

## Drawing the window

- **The window is drawn again only when something seen changes.** `nextChange` (`src/lib/nextChange.ts`) says when that is while a song
  plays (a pixel of the bar, a second, a line, a word, the interlude's dots), and the page sleeps until then: no loop of frames for the
  clock. What newly moves with the song goes in there; what moves by itself for a while has a loop of its own, that ends.
- **The blurred cover is a picture**, made once for a cover and a size (`src/lib/blurred.ts`), never a live `filter`: without a graphics
  card, the page works a filter out again at each drawing of anything over it. It rests as an `<img>`, never a canvas, which Windows
  stretches anew at each frame (`Backdrop.svelte`). The two tests are in `tests/e2e/ui.e2e.test.ts`.

## Under each line of the lyrics

- **How a line in Japanese, Chinese or Korean reads** (`crates/linea-core/src/lang/romanize/`): rules and dictionaries in the
  app, with nothing downloaded. The script of each stretch says who reads it, and the language of the whole lyrics only decides
  the Han (`lang::language_of`, the one owner of the language, the audio sync's too). It comes in the same state as the lyrics
  (`LyricsState.romanization`), in every form but the bar, the strip on a video and the lyrics on the clip, which are a line or two.
- The dictionaries are files of the repository, made by `scripts/dictionaries/` (`make-ipadic.sh`, `make-pinyin.ts`): never edit
  them by hand. A reading that is wrong is put right in the tables of those scripts, or in `ja.rs`. To read some lines:
  `cargo run -p linea-core --release --example romanize -- FILE`. The letters of pinyin that the interface's font does not have
  are a file of their own (`scripts/fonts/make-inter-pinyin.sh`).
- What the person wants there is `aux-lines.json` (`src-tauri/src/aux_settings.rs`), changed by the tray and by
  `linea-ctl aux --romanize on|off` through the same `set_aux`. No file may be called `aux.*`: Windows takes none by that name.

## Speech runtime

One model and one runtime, everywhere (decided 2026-12-07):
- **Model:** Cohere Transcribe 2 Nano, GGUF Q8 (`cohere-transcribe-2-nano-q8_0.gguf`, 504 MB, Apache-2.0),
  revision and sha256 pinned in `crates/linea-sync/src/asr/provision.rs`. Downloaded on first use to
  `$LINEA_CACHE_DIR/models`, never shipped in the installer. No download fills the disk: each looks first at the room there is
  for it and for what comes after it, and one that meets a full disk leaves nothing behind. The person is told (`no-space`), and the next song looks again.
- **Runtime:** CrispASR v0.8.57 (MIT), a local server, started by the first session that needs it. It rests after 5 min
  with no session, unless the track that plays is in its last minute (`asr/rest.rs`), and the next session starts it again. Linux and Windows use the pinned release
  builds (Vulkan or CPU, by the capability rule in `asr/mod.rs`); the Mac uses the Metal build from
  `scripts/macos/build-crispasr.sh`.
- **Vulkan is for a card that proved it works**, never one that is only listed: the Vulkan build loads the model and transcribes a
  second of audio (`crisp::prove`), and by that alone `choose_backend` decides, in `models/backend.json`. A card that passed stands until the
  card, its driver or the engine change (`machine`). One that failed is out for a day, and for twice as long at each failure in a row after it, 32 days at
  most (`BackendChoice::is_due`): what it failed for may pass, such as another program holding its memory. Then it is proved again, once a run, in the background,
  while no session needs the machine (`OnDemandServer::rest`). It is written down as out before its proof begins, so a card that takes the machine down with
  it waits as long as any other.
- **The sync tries again by itself** while the track plays, never paused, when what failed may pass (`playback/sync.rs`, `Tries`): the
  search, the download or the model's download after 15, 60 and 180 s, and YouTube's anti-bot answer once, after 30 minutes, each with its
  own count. Nothing asks the person to.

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
