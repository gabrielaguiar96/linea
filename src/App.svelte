<script lang="ts">
  // The floating window: one state event in, one surface out (spec 4.1). The surfaces are the
  // ported ones; this file only derives their props and turns their gestures into `control_media`.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, untrack } from "svelte";
  import DockBar from "./lib/DockBar.svelte";
  import FloatingPanel from "./lib/FloatingPanel.svelte";
  import IdleScreen from "./lib/IdleScreen.svelte";
  import NoLyricsScreen from "./lib/NoLyricsScreen.svelte";
  import PlayingTwoCol from "./lib/PlayingTwoCol.svelte";
  import { activeLineId } from "./lib/activeLine";
  import { artworkDataUrl } from "./lib/artwork";
  import { createFitSession, near } from "./player/fit";
  import { COMPACT_DEBOUNCE_MS, compactSize, restoreStillValid } from "./lib/autoCompact";
  import { WIDTH_TWO_COLUMN_MIN } from "./lib/design";
  import { DOCK_DEFAULT_HEIGHT, nextLyricLine } from "./lib/dock";
  import { fixtureFor } from "./lib/fixtures";
  import { IDLE } from "./lib/look";
  import { type Hold, armHold, consumeHold, seekArrived } from "./lib/hold";
  import { retryLyrics, retryShown } from "./lib/retry";
  import { instrumentalDisplayLines, instrumentalEndsAtMs, type LyricLine } from "./lib/instrumental";
  import { interpolatedPositionMs } from "./lib/playhead";
  import { type Stamp, stamped } from "./lib/stamp";
  import { applyState, clockInput, initialView, type QueueOp, type SearchResult, trackKey, transportPlaying, type WirePlayer, type WireState } from "./lib/state";
  import { createTicker } from "./lib/ticker";
  import {
    type WindowSettings,
    compactFor,
    dockedSettings,
    enterPlayerWindow,
    fixWindowAt,
    type LeaveGuard,
    leaveGuardAfterRequest,
    lyricsPhaseFor,
    playerEntry,
    playerExit,
    playerSizeToKeep,
    resizeEvent,
    surfaceFor,
    WINDOW_MIN_SIZE,
  } from "./lib/surface";
  import { type SurfaceAction, toControl } from "./lib/surfaceAction";
  import { syncPillKind, syncPillLabel, syncPillPercent } from "./lib/syncPill";
  import { cuedSyncPill } from "./lib/syncPillCue.svelte";
  import { currentWordIndex } from "./lib/wordHighlight";
  import { PLAYER_MIN_SIZE, playerMinSize } from "./player/layout";
  import RegularWindow from "./player/RegularWindow.svelte";
  import YouTubeSurface from "./player/YouTubeSurface.svelte";

  type Size = { width: number; height: number };
  type Settings = WindowSettings;

  /** `?fixture=<name>&tone=<dark|light|white|thumbnail>` renders a fixed surface (the snapshot rig); it changes nothing else. */
  const fixture = (() => {
    const query = new URLSearchParams(location.search);
    const tone = query.get("tone");
    return fixtureFor(query.get("fixture") ?? "", tone === "light" || tone === "white" || tone === "thumbnail" ? tone : "dark");
  })();

  let view = $state(initialView);
  /** The cover as loaded, stamped with its URL: shown only while that URL is the track's. */
  let coverLoad = $state<Stamp<string>>(null);
  let now = $state(Date.now());
  let size = $state<Size>({ width: window.innerWidth, height: window.innerHeight });
  let settings = $state<Settings>({ dockLocked: false, lastTallSize: null, lastPlayerSize: null });
  /** The saved settings have arrived: before that a locked bar reads as unlocked, so the mini-player's
   *  rule decides nothing (`compactFor`). */
  let settingsLoaded = $state(false);
  /** After a seek, show the target until the player reports it (or a few reports pass). */
  let seekHold = $state<Hold<number> | null>(null);
  /** After play/pause, show the asked state until the player reports it: the state arrives at 4 Hz,
   *  and a second click before it would otherwise send the same action again. */
  let playHold = $state<Hold<boolean> | null>(null);
  let seekShownAt = $state<{ positionMs: number; atMs: number } | null>(null);

  const hasTrack = $derived(fixture ? (fixture.hasTrack ?? true) : view.title !== null);
  const lyrics = $derived(fixture ? { phase: fixture.lyricsPhase ?? "found", cause: fixture.noLyricsCause ?? "track" } : lyricsPhaseFor(view.status));
  // Strings, so they only notify when they change: `lyrics` is a new object at every state tick
  // (4 Hz), and an effect keyed on it would restart before its debounce ever fired.
  const lyricsPhase = $derived(lyrics.phase);
  /** Linea's YouTube player: the fixture's queue in the rig, the state's otherwise. */
  const player = $derived<WirePlayer | null>(
    fixture?.youtube
      ? {
          queue: fixture.youtube.queue,
          current: fixture.youtube.current,
          status: fixture.youtube.status,
          shown: true,
          visible: true,
          frameReady: true,
          session: 0,
          loadingPlays: fixture.youtube.status.status === "loading" && fixture.isPlaying,
        }
      : view.player,
  );
  const playerShown = $derived(player?.shown ?? false);
  const surface = $derived(
    fixture?.surface === "idle"
      ? "idle"
      : fixture?.surface === "dock"
      ? "bar"
      : fixture?.surface === "twoColumn"
        ? "wide"
        : surfaceFor({ width: size.width, height: size.height, hasTrack, phase: lyricsPhase, dockLocked: settings.dockLocked, playerShown }),
  );
  /** The top bar's width: the whole window's, on every surface that has it. */
  const chromeWidth = $derived(size.width);

  /** The play/pause button: what it shows and what a press asks (`transportPlaying` owns the rule). */
  const playing = $derived(fixture ? fixture.isPlaying : (playHold?.target ?? transportPlaying(view)));
  /** Whether the clock moves: the playhead and the seek display follow it, never the button, so a
   *  clock the player holds (a stalled ad) keeps holding the lyrics. */
  const clockMoves = $derived(fixture ? false : (playHold?.target ?? view.clock?.playing ?? false));
  const positionMs = $derived.by(() => {
    if (fixture) return fixture.positionMs;
    if (seekShownAt) {
      const shownAt = seekShownAt.positionMs + (clockMoves ? (now - seekShownAt.atMs) * (view.clock?.rate ?? 1) : 0);
      return Math.max(0, durationMs > 0 ? Math.min(durationMs, shownAt) : shownAt);
    }
    return view.clock ? interpolatedPositionMs(clockInput(view.clock), now) : 0;
  });
  const durationMs = $derived(fixture ? fixture.durationMs : (view.clock?.durationMs ?? 0));
  const synced = $derived(fixture ? (fixture.synced ?? true) : view.synced);
  const sync = $derived(fixture ? (fixture.sync ?? null) : view.sync);
  const offsetMs = $derived(fixture ? 0 : view.calibrationOffsetMs);
  const lines = $derived<LyricLine[]>(fixture ? fixture.lines : view.lines);
  // The surfaces add instrumental rows; the active line is resolved over that same list.
  const displayLines = $derived(instrumentalDisplayLines(lines, { synced, approximateTiming: false, durationMs }));
  const currentLineId = $derived(fixture ? (synced ? fixture.currentLineId : null) : activeLineId(displayLines, positionMs, offsetMs, synced));
  // The pill over the lyrics: one rule (`syncPill`, its cue) and one owner, for both surfaces. The
  // gallery holds an ended sync's cue, so its shot never depends on the clock.
  const pill = cuedSyncPill(() => ({ lines, synced, sync }), { hold: fixture !== null });
  const pillShown = $derived(
    pill.text === null ? null : { text: pill.text, kind: syncPillKind(synced, sync), label: syncPillLabel(synced, sync), percent: syncPillPercent(sync) },
  );
  const currentIndex = $derived(displayLines.findIndex((line) => line.id === currentLineId));
  const currentLine = $derived(currentIndex >= 0 ? displayLines[currentIndex] : null);

  const coverUrl = $derived(view.artwork.status === "found" ? view.artwork.url : null);
  const cover = $derived(stamped(coverLoad, coverUrl));

  const shown = $derived({
    title: fixture?.title ?? view.title ?? "",
    artist: fixture?.artist ?? view.artist ?? "",
    cover: fixture?.cover ?? cover,
    // Every fixture cover is an image (a JPEG the gallery serves): the same path as a real cover, tint included.
    coverIsCss: false,
  });
  /** The lines' auxiliary lines (the romanization and the translation, plan 6): only the gallery's for now. */
  const aux = $derived(fixture?.aux ?? null);

  /** Bumped at every action: a refusal only clears the holds of the action it answers. */
  let actionGeneration = 0;
  function clearHolds() {
    playHold = null;
    seekHold = null;
    seekShownAt = null;
  }

  function act(action: SurfaceAction) {
    if (fixture) return;
    const request = toControl(action, playing);
    if (request.action === "play" || request.action === "pause") playHold = armHold(request.action === "play");
    if (request.action === "seek" && request.positionMs !== undefined) {
      seekHold = armHold(request.positionMs);
      seekShownAt = { positionMs: request.positionMs, atMs: Date.now() };
    }
    const generation = ++actionGeneration;
    void invoke<boolean>("control_media", { action: request.action, positionMs: request.positionMs }).then((applied) => {
      // The player refused: stop showing what it would have done.
      if (!applied && generation === actionGeneration) clearHolds();
    });
  }

  /** "Try again" on lyrics that did not load: the track it was pressed on, from the press until the
   *  state shows its lyrics or the core answers "not found" (`retryShown`); shown only while that track
   *  is the one playing (the gallery's fixture sets it, since no one presses there). */
  let retryingTrack = $state<string | null>(null);
  const retrying = $derived(fixture ? (fixture.retrying ?? false) : retryShown(retryingTrack, trackKey(view), lyricsPhase));
  // The lyrics shown, or another track: the press is over.
  $effect(() => {
    if (retryingTrack !== null && !retryShown(retryingTrack, trackKey(view), lyricsPhase)) retryingTrack = null;
  });
  async function retryNow() {
    if (retrying) return;
    const track = trackKey(view);
    retryingTrack = track;
    // Found: kept until the state shows the lyrics (the next tick), so the pill never comes back enabled.
    const found = await retryLyrics();
    if (!found && retryingTrack === track) retryingTrack = null;
  }

  function seekToFraction(fraction: number) {
    if (durationMs > 0) act({ kind: "seek", positionMs: fraction * durationMs });
  }

  /** Every size the program gives the window (`window_size.rs`): what it grew never puts it past its screen, and
   *  a drag from before it is forgotten. Resolves with the size the window really took. */
  function resize(next: Size): Promise<Size> {
    askedSize = { ...next };
    return invoke<Size>("resize_window", { width: next.width, height: next.height });
  }
  /** The size last asked for, until the page sees a resize. Hidden, the window takes it only once it is shown (GTK),
   *  and `size` is still the one from before. */
  let askedSize: Size | null = null;
  /** The size the window has, or will have as soon as it is seen: what a later size goes back to. */
  const windowSize = (): Size => ({ ...(askedSize ?? size) });

  /** The biggest window the screen holds, and whether the window can follow its content after a drag. */
  async function windowRoom(): Promise<{ room: Size; follows: boolean }> {
    const { size: room, follows } = await invoke<{ size: Size | null; follows: boolean }>("window_room");
    return { room: room ?? { width: Infinity, height: Infinity }, follows };
  }

  /** Window geometry changes run one at a time, in order: two chains never interleave. */
  let geometry: Promise<unknown> = Promise.resolve();
  function inWindow(operation: () => Promise<unknown>): void {
    geometry = geometry.then(operation).catch(() => {});
  }

  /** Release the fixed size of the no-lyrics mini-player. */
  async function unfix() {
    const appWindow = getCurrentWindow();
    await appWindow.setMaxSize(null);
    await appWindow.setMinSize(new LogicalSize(WINDOW_MIN_SIZE.width, WINDOW_MIN_SIZE.height));
  }

  function saveSettings(next: Settings) {
    settings = next;
    void invoke("set_settings", { settings: next });
  }

  function dock() {
    inWindow(async () => {
      // From the mini-player, the size to come back to is the one before it.
      const tall: Size = compactApplied !== null && sizeBeforeCompact !== null ? sizeBeforeCompact : windowSize();
      if (compactApplied !== null) {
        compactApplied = null;
        await unfix();
      }
      // Shrink first, then lock: a resize event on the way would otherwise read a tall locked bar.
      await resize({ width: tall.width, height: DOCK_DEFAULT_HEIGHT });
      saveSettings(dockedSettings(settings, tall));
    });
  }

  /** The gallery's expand: the bar draws the button, nothing resizes. */
  const noop = () => {};

  function expand() {
    inWindow(async () => {
      const [width, height] = settings.lastTallSize ?? [600, 600];
      saveSettings({ ...settings, dockLocked: false });
      await resize({ width, height });
    });
  }

  // No lyrics or nothing playing: the window becomes the fixed mini-player, at the size of what it shows
  // (`compactSize`); lyrics back: the size the owner had.
  let compactApplied: Size | null = null;
  let sizeBeforeCompact: Size | null = null;
  /** The regular window's search or queue is open. */
  let panelOpen = $state(false);
  /** The mini-player's size for what the window shows now. */
  const compactTarget = () => compactSize({ surface: surface === "idle" ? "idle" : "nolyrics", panelOpen, stalled: lyrics.cause === "stalled" });
  /** Its height: a number, so the 4 Hz state never restarts the debounce. */
  const compactHeight = $derived(compactTarget().height);
  /** The screen the mini-player was last sized for: another size on the same one (a panel opened, the pill came) is not a track change, so it does not wait. */
  let compactScreen: string | null = null;

  /** The window fixed at the mini-player's `to`, from the one it was fixed at (`from`), if any. */
  async function fixCompact(from: Size | null, to: Size) {
    const appWindow = getCurrentWindow();
    await fixWindowAt(
      {
        setMinSize: (min) => appWindow.setMinSize(new LogicalSize(min.width, min.height)),
        setMaxSize: (max) => appWindow.setMaxSize(new LogicalSize(max.width, max.height)),
        setSize: (next) => resize(next),
      },
      from,
      to,
    );
  }

  $effect(() => {
    if (fixture) return;
    // The YouTube mode has its own size and minimum: the mini-player rule stays out of it.
    const compact = compactFor(surface, lyricsPhase, settingsLoaded);
    if (compact === null) return;
    const height = compactHeight;
    const screen = surface;
    const timer = setTimeout(() => {
      inWindow(async () => {
        if (compact) {
          // The mode was entered while this waited its turn: its window is not the mini-player's.
          if (inPlayer) return;
          const from = compactApplied;
          const to = { ...compactTarget(), height };
          compactScreen = screen;
          if (from !== null && from.width === to.width && from.height === to.height) return;
          // The size to give back is the one before the mini-player, never one of its own.
          if (from === null) sizeBeforeCompact = windowSize();
          compactApplied = to;
          await fixCompact(from, to);
        } else if (!compact && compactApplied !== null) {
          const restore = restoreStillValid(windowSize(), compactApplied) && !settings.dockLocked ? sizeBeforeCompact : null;
          compactApplied = null;
          await unfix();
          if (restore) await resize(restore);
        }
      });
    }, compact && compactApplied !== null && compactScreen === screen ? 0 : COMPACT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  // The YouTube mode: entering remembers the size to come back to and opens at the player's size,
  // with the player's minimum (the video is never below 480 × 270); leaving keeps the player's size
  // for next time and goes back. It follows the state's `player.shown`, so the tray, the CLI and the
  // queue open it the same way as the button. A plain flag, so the 4 Hz state never re-triggers it.
  let inPlayer = false;
  let sizeBeforePlayer: Size | null = null;
  /** Leaving the mode, no resize event of that leave may unlock the bar (`LeaveGuard`). */
  let leaveGuard: LeaveGuard = "off";
  $effect(() => {
    if (fixture) return;
    const youtube = surface === "youtube";
    if (youtube === inPlayer) return;
    inPlayer = youtube;
    untrack(() => (youtube ? enterPlayerSize() : leavePlayerSize()));
  });

  /** This stay's fit of the window to its content (spec 10.1): after the person lets go of the border. */
  let fit: ReturnType<typeof createFitSession> | null = null;
  /** The mode's minimum on this system (`playerMinSize`), known when it opens. */
  let playerMin: Size = PLAYER_MIN_SIZE;
  /** The window is the mode's: from the moment it is asked for its size until the leave starts giving it back. The
   *  person may open, close and open again faster than the window follows, so an opening or a leave that is no
   *  longer wanted when its turn comes (`inWindow`) does nothing, and the last one finds the window as it is. */
  let playerWindow = false;
  /** The size the window had in this stay, to remember: `null` until it took one (one hidden as it opened never does). */
  let playerSize: Size | null = null;

  function startFit() {
    const appWindow = getCurrentWindow();
    const session = createFitSession({
      pressed: () => invoke<boolean>("pointer_pressed"),
      room: async () => (await windowRoom()).room,
      locked: async () => (await appWindow.isFullscreen()) || (await appWindow.isMaximized()),
      wait: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
      resize: async (next) =>
        inWindow(async () => {
          // The mode may have been left while this waited its turn.
          if (fit === session) await resize(next);
        }),
    });
    fit = session;
    return session;
  }

  function enterPlayerSize() {
    leaveGuard = "off";
    const session = startFit();
    inWindow(async () => {
      const appWindow = getCurrentWindow();
      const { room, follows } = await windowRoom();
      // Left meanwhile: the window never was the mode's.
      if (!inPlayer) return;
      if (playerWindow) {
        // Left and opened again before the leave had its turn: the window still is the mode's.
        session.seed(playerSize ?? size, playerSize ?? size);
        return;
      }
      playerMin = playerMinSize(follows);
      const { back, target } = playerEntry({ size: windowSize(), compact: compactApplied, sizeBeforeCompact, lastPlayerSize: settings.lastPlayerSize, min: playerMin, room });
      sizeBeforePlayer = back;
      // Release the mini-player's fixed size, if any, before its rule could run again.
      compactApplied = null;
      playerWindow = true;
      playerSize = null;
      // The size, then the mode's minimum (in one step, and the minimum even if the resize fails).
      const real = await enterPlayerWindow(
        {
          setMaxSize: (max) => appWindow.setMaxSize(max === null ? null : new LogicalSize(max.width, max.height)),
          setSize: (next) => resize(next),
          setMinSize: (min) => appWindow.setMinSize(new LogicalSize(min.width, min.height)),
        },
        target,
        playerMin,
      );
      // Only now is an event of the window this mode's; a drag that came meanwhile is followed from here.
      if (near(target, real, 1)) playerSize ??= real;
      session.seed(target, real);
    });
  }

  function leavePlayerSize() {
    // First: a fit still waiting for the release never touches the window this goes back to.
    fit?.stop();
    fit = null;
    leaveGuard = "leaving";
    inWindow(async () => {
      // Opened again meanwhile: the window stays the mode's.
      if (inPlayer) return;
      if (!playerWindow) {
        leaveGuard = "off";
        return;
      }
      playerWindow = false;
      const appWindow = getCurrentWindow();
      if (playerSize !== null) saveSettings({ ...settings, lastPlayerSize: playerSizeToKeep(playerSize, playerMin) });
      // Where to: still no lyrics, straight to the mini-player (one landing); else back where it came from.
      const exit = playerExit(sizeBeforePlayer, size, compactFor(surface, lyricsPhase, settingsLoaded) === true ? compactTarget() : null);
      sizeBeforePlayer = null;
      await appWindow.setMinSize(new LogicalSize(WINDOW_MIN_SIZE.width, WINDOW_MIN_SIZE.height));
      // Set before asking: the event that answers the request may come before `resize` resolves.
      leaveGuard = leaveGuardAfterRequest(size, exit.target);
      // Back to the bar, when it came from one: the lock was never released.
      if (exit.target && exit.compactFrom === null) await resize(exit.target);
      if (exit.compactFrom !== null) {
        // The mini-player, as its own rule sets it (equal min and max), with the size it gives back.
        sizeBeforeCompact = exit.compactFrom;
        compactApplied = exit.target;
        compactScreen = surface;
        if (exit.target) await fixCompact(null, exit.target);
      }
    });
  }

  function queueOp(op: QueueOp) {
    if (!fixture) void invoke<WirePlayer>("player_queue", { op }).catch(() => {});
  }

  /** A search result into the queue: "Play" puts it next and plays it, "Add" (the ＋ of both windows)
   *  appends it and plays nothing, with the mode open or closed. One call each: Rust adds and plays in
   *  one step, and builds the queue item from the result. Resolves once the queue has it. */
  function addResult(result: SearchResult, play: boolean): Promise<unknown> {
    if (fixture) return Promise.resolve();
    return invoke<WirePlayer>("player_add", { result, next: play, play });
  }

  function playerMode(open: boolean) {
    if (!fixture) void invoke("player_mode", { open });
  }

  // The cover follows the track: a load lands stamped with its URL, so a late answer for a
  // previous track never shows (the `cover` above checks the stamp).
  $effect(() => {
    const url = coverUrl;
    if (url === null) return;
    void artworkDataUrl(url).then((dataUrl) => {
      if (dataUrl) coverLoad = { key: url, value: dataUrl };
    });
  });

  function onState(next: WireState) {
    const before = trackKey(view);
    view = applyState(view, next);
    // A pending play/pause or seek belongs to the track it was asked on.
    if (trackKey(view) !== before) clearHolds();
    if (playHold !== null) playHold = consumeHold(playHold, transportPlaying(view)).hold;
    if (seekHold !== null) {
      const polled = view.clock ? interpolatedPositionMs(clockInput(view.clock), Date.now()) : 0;
      const target = seekShownAt ? seekShownAt.positionMs + (clockMoves ? (Date.now() - seekShownAt.atMs) * (view.clock?.rate ?? 1) : 0) : seekHold.target;
      const { hold, apply } = consumeHold({ ...seekHold, target }, polled, seekArrived);
      seekHold = hold;
      if (apply) seekShownAt = null;
    }
  }

  // The playhead's frame loop: only while visible and playing. Hidden or paused, nothing moves;
  // back, one frame lands at once on the right spot (the position is read from absolute time).
  let hidden = $state(document.hidden);
  const ticker = createTicker({
    request: (frame) => requestAnimationFrame(frame),
    cancel: (handle) => cancelAnimationFrame(handle as number),
    onFrame: () => (now = Date.now()),
  });
  $effect(() => ticker.setActive(fixture === null && !hidden && clockMoves));

  onMount(() => {
    if (!fixture) {
      void invoke<WireState>("get_state").then(onState);
      void invoke<Settings>("get_settings")
        .then((saved) => {
          settings = saved;
          // Closed as a bar: open as a bar.
          if (saved.dockLocked) inWindow(() => resize({ width: size.width, height: DOCK_DEFAULT_HEIGHT }));
        })
        .catch(() => {})
        // Unreadable settings are the defaults (unlocked): the rule may decide then too.
        .finally(() => (settingsLoaded = true));
    }
    const stop = fixture ? Promise.resolve(() => {}) : listen<WireState>("linea://state", (event) => onState(event.payload));
    const onResize = () => {
      size = { width: window.innerWidth, height: window.innerHeight };
      fit?.resized({ ...size });
      if (playerWindow) playerSize = { ...size };
      askedSize = null;
      // Dragging the bar taller than a bar is leaving the bar; growing into the YouTube mode, and the
      // window still at the player's size while leaving it, are not.
      const after = resizeEvent({ surface, locked: settings.dockLocked, height: size.height, guard: leaveGuard });
      leaveGuard = after.guard;
      if (settings.dockLocked && !after.locked) saveSettings({ ...settings, dockLocked: false });
    };
    const onVisibility = () => (hidden = document.hidden);
    window.addEventListener("resize", onResize);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      ticker.setActive(false);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("resize", onResize);
      void stop.then((unlisten) => unlisten());
    };
  });
</script>

<main
  id="linea"
  data-surface={surface}
  data-lyrics-state={fixture ? "found" : view.status}
>
  {#if surface === "youtube"}
    <YouTubeSurface
      {player}
      fallbackTitle={shown.title}
      fallbackDetail={shown.artist}
      lyrics={{
        lines: displayLines,
        synced,
        currentLineId,
        positionMs,
        calibrationOffsetMs: offsetMs,
        phase: lyrics.phase,
        cause: lyrics.cause,
        pill: pillShown,
      }}
      {durationMs}
      isPlaying={fixture?.youtube ? transportPlaying({ videoId: "", player, clock: null }) : playing}
      onRetry={fixture ? noop : retryNow}
      {retrying}
      fixture={fixture?.youtube ? { tab: fixture.youtube.tab, query: fixture.youtube.query, results: fixture.youtube.results, searching: fixture.youtube.searching, error: fixture.youtube.error } : null}
      onQueue={queueOp}
      onPlayResult={(result) => void addResult(result, true).catch(() => {})}
      onAddResult={(result) => addResult(result, false)}
      onPlayPause={() => act({ kind: "playPause" })}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      onLeave={() => playerMode(false)}
      onHide={() => {
        if (!fixture) void invoke("hide_main");
      }}
      onMinimize={() => {
        // Minimizing pauses the player (the window's own rule, `player::window`).
        if (!fixture) void getCurrentWindow().minimize();
      }}
    />
  {:else if surface === "bar"}
    <DockBar
      title={shown.title}
      {hasTrack}
      cover={shown.cover}
      currentLine={currentLine?.text ?? null}
      currentLineData={currentLine}
      nextLine={nextLyricLine(displayLines, currentIndex)}
      currentLineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      currentWordIndex={currentWordIndex(displayLines, currentLineId, positionMs - offsetMs)}
      isPlaying={playing}
      {positionMs}
      {durationMs}
      calibrationOffsetMs={offsetMs}
      onPlayPause={() => act({ kind: "playPause" })}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      expandDestination={settings.lastTallSize && settings.lastTallSize[0] >= WIDTH_TWO_COLUMN_MIN ? "twoColumn" : "oneColumn"}
      onExpand={fixture ? noop : expand}
    />
  {:else}
    <FloatingPanel background={surface === "idle" ? IDLE.background : undefined}>
      <!-- The bar and its search (`RegularWindow`); the surface under it, given the search to show in
           the lyrics' place. -->
      <RegularWindow
        initial={fixture?.regular ?? null}
        offline={fixture !== null}
        width={chromeWidth}
        idle={surface === "idle"}
        onHide={() => {
          if (!fixture) void invoke("hide_main");
        }}
        onMinimize={() => {
          if (!fixture) void getCurrentWindow().minimize();
        }}
        onDock={surface === "nolyrics" || surface === "idle" ? undefined : fixture ? noop : dock}
        onAddResult={(result) => addResult(result, false)}
        queue={fixture?.regular?.queue?.items ?? player?.queue ?? []}
        current={fixture?.regular?.queue ? fixture.regular.queue.current : (player?.current ?? null)}
        onQueue={queueOp}
        opening={fixture?.regular?.panel}
        onPanelOpen={(open) => (panelOpen = open)}
      >
        {#snippet content(panel)}
          {#if surface === "idle"}
            <IdleScreen onOpenPlayer={() => playerMode(true)} />
          {:else if surface === "nolyrics"}
            <NoLyricsScreen
              title={shown.title}
              artist={shown.artist}
              cover={shown.cover}
              cause={lyrics.cause}
              {positionMs}
              {durationMs}
              isPlaying={playing}
              onPlayPause={() => act({ kind: "playPause" })}
              onPrevious={() => act({ kind: "previous" })}
              onNext={() => act({ kind: "next" })}
              onSeek={fixture ? undefined : seekToFraction}
              onRetry={fixture ? noop : retryNow}
              {retrying}
              {panel}
            />
          {:else}
            <PlayingTwoCol
              title={shown.title}
              artist={shown.artist}
              {hasTrack}
              isPlaying={playing}
              {positionMs}
              {durationMs}
              calibrationOffsetMs={offsetMs}
              cover={shown.cover}
              {lines}
              lyricsSynced={synced}
              pill={pillShown}
              reserveBand={lines.length > 0}
              {aux}
              layout={surface === "wide" ? "wide" : "column"}
              {currentLineId}
              lyricsPhase={lyrics.phase}
              onPlayPause={() => act({ kind: "playPause" })}
              onPrevious={() => act({ kind: "previous" })}
              onNext={() => act({ kind: "next" })}
              onSeek={fixture ? undefined : seekToFraction}
              {panel}
            />
          {/if}
        {/snippet}
      </RegularWindow>
    </FloatingPanel>
  {/if}
</main>

<style>
  #linea {
    position: fixed;
    inset: 0;
  }
</style>
