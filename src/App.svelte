<script lang="ts">
  // The floating window: one state event in, one surface out (spec 4.1). The surfaces are the
  // ported ones; this file only derives their props and turns their gestures into `control_media`.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount, untrack } from "svelte";
  import DockBar from "./lib/DockBar.svelte";
  import FloatingPanel from "./lib/FloatingPanel.svelte";
  import PlayingTwoCol from "./lib/PlayingTwoCol.svelte";
  import { activeLineId } from "./lib/activeLine";
  import { artworkDataUrl } from "./lib/artwork";
  import { COMPACT_DEBOUNCE_MS, COMPACT_SIZE, restoreStillValid } from "./lib/autoCompact";
  import { CHROME_ROW_HEIGHT } from "./lib/design";
  import { DOCK_DEFAULT_HEIGHT } from "./lib/dock";
  import { PFB_FIXTURES } from "./lib/fixtures";
  import { type Hold, armHold, consumeHold, seekArrived } from "./lib/hold";
  import { t } from "./lib/i18n";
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
    type LeaveGuard,
    leaveGuardAfterRequest,
    lyricsPhaseFor,
    playerEntry,
    playerExit,
    playerSizeToKeep,
    resizeEvent,
    surfaceFor,
  } from "./lib/surface";
  import { type SurfaceAction, toControl } from "./lib/surfaceAction";
  import { syncPill } from "./lib/syncPill";
  import { columnSplit, twoColumnProgress } from "./lib/twoColumn";
  import { currentWordIndex } from "./lib/wordHighlight";
  import KeySettings from "./player/KeySettings.svelte";
  import PlayerChrome, { type PlayerPanel, REGULAR_GROUPS } from "./player/PlayerChrome.svelte";
  import { createSearchSession } from "./player/search";
  import SearchPanel from "./player/SearchPanel.svelte";
  import YouTubeSurface from "./player/YouTubeSurface.svelte";

  type Size = { width: number; height: number };
  type Settings = WindowSettings;

  /** `?fixture=<name>` renders a fixed surface (the snapshot rig); it changes nothing else. */
  const fixture = PFB_FIXTURES[new URLSearchParams(location.search).get("fixture") ?? ""] ?? null;

  let view = $state(initialView);
  /** The cover as loaded, stamped with its URL: shown only while that URL is the track's. */
  let coverLoad = $state<Stamp<string>>(null);
  let now = $state(Date.now());
  let size = $state<Size>({ width: window.innerWidth, height: window.innerHeight });
  let settings = $state<Settings>({ dockLocked: false, lastTallSize: null, lastPlayerSize: null });
  /**
   * The regular window's bar (`PlayerChrome`, 🔍 and ⚙): the lyrics, or the search or the key
   * settings in their place. Its search outlives a switch of panel, like the YouTube mode's.
   */
  // svelte-ignore state_referenced_locally
  let regularPanel = $state<PlayerPanel>(fixture?.regular?.tab ?? "lyrics");
  const regularSearch = untrack(() =>
    fixture?.regular
      ? createSearchSession(null, { query: fixture.regular.query ?? "", results: fixture.regular.results ?? [] })
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );
  /** After a seek, show the target until the player reports it (or a few reports pass). */
  let seekHold = $state<Hold<number> | null>(null);
  /** After play/pause, show the asked state until the player reports it: the state arrives at 4 Hz,
   *  and a second click before it would otherwise send the same action again. */
  let playHold = $state<Hold<boolean> | null>(null);
  let seekShownAt = $state<{ positionMs: number; atMs: number } | null>(null);

  const hasTrack = $derived(fixture !== null || view.title !== null);
  const lyrics = $derived(fixture ? { phase: fixture.lyricsPhase ?? "found", cause: fixture.noLyricsCause ?? "track" } : lyricsPhaseFor(view.status));
  // Strings, so they only notify when they change: `lyrics` is a new object at every state tick
  // (4 Hz), and an effect keyed on it would restart before its debounce ever fired.
  const lyricsPhase = $derived(lyrics.phase);
  /** Linea's YouTube player: the fixture's queue in the rig, the state's otherwise. */
  const player = $derived<WirePlayer | null>(
    fixture?.youtube
      ? { queue: fixture.youtube.queue, current: fixture.youtube.current, status: fixture.youtube.status, shown: true, visible: true, frameReady: true, session: 0 }
      : view.player,
  );
  const playerShown = $derived(player?.shown ?? false);
  const surface = $derived(
    fixture?.surface === "dock"
      ? "bar"
      : fixture?.surface === "twoColumn"
        ? "wide"
        : surfaceFor({ width: size.width, height: size.height, hasTrack, phase: lyricsPhase, dockLocked: settings.dockLocked, playerShown }),
  );
  /** The bar's width: the cover column's (`columnSplit`), all of a one-column window; the idle
   *  screen has no columns. */
  const chromeWidth = $derived(surface === "idle" ? size.width : columnSplit(size.width, size.height, twoColumnProgress(size.width)).cover);

  /** The play/pause button: what it shows and what a press asks (`transportPlaying` owns the rule). */
  const playing = $derived(fixture ? false : (playHold?.target ?? transportPlaying(view)));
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
  const currentIndex = $derived(displayLines.findIndex((line) => line.id === currentLineId));
  const currentLine = $derived(currentIndex >= 0 ? displayLines[currentIndex] : null);

  const coverUrl = $derived(view.artwork.status === "found" ? view.artwork.url : null);
  const cover = $derived(stamped(coverLoad, coverUrl));

  const shown = $derived({
    title: fixture?.title ?? view.title ?? "",
    artist: fixture?.artist ?? view.artist ?? "",
    cover: fixture?.cover ?? cover,
    // Every fixture cover is an image (`data:` SVG): the same path as a real cover, tint included.
    coverIsCss: false,
  });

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

  function seekToFraction(fraction: number) {
    if (durationMs > 0) act({ kind: "seek", positionMs: fraction * durationMs });
  }

  async function resize(next: Size) {
    await getCurrentWindow().setSize(new LogicalSize(next.width, next.height));
  }

  /** The smallest window (the bar and the mini-player must fit). */
  const MIN_SIZE: Size = { width: 320, height: 54 };

  /** Window geometry changes run one at a time, in order: two chains never interleave. */
  let geometry: Promise<unknown> = Promise.resolve();
  function inWindow(operation: () => Promise<unknown>): void {
    geometry = geometry.then(operation).catch(() => {});
  }

  /** Release the fixed size of the no-lyrics mini-player. */
  async function unfix() {
    const appWindow = getCurrentWindow();
    await appWindow.setMaxSize(null);
    await appWindow.setMinSize(new LogicalSize(MIN_SIZE.width, MIN_SIZE.height));
  }

  function saveSettings(next: Settings) {
    settings = next;
    void invoke("set_settings", { settings: next });
  }

  function dock() {
    inWindow(async () => {
      // From the mini-player, the size to come back to is the one before it.
      const tall: Size = compactApplied !== null && sizeBeforeCompact !== null ? sizeBeforeCompact : { ...size };
      if (compactApplied !== null) {
        compactApplied = null;
        await unfix();
      }
      // Shrink first, then lock: a resize event on the way would otherwise read a tall locked bar.
      await resize({ width: tall.width, height: DOCK_DEFAULT_HEIGHT });
      saveSettings(dockedSettings(settings, tall));
    });
  }

  function expand() {
    inWindow(async () => {
      const [width, height] = settings.lastTallSize ?? [600, 600];
      saveSettings({ ...settings, dockLocked: false });
      await resize({ width, height });
    });
  }

  // No lyrics: the window becomes the fixed mini-player; lyrics back: the size the owner had.
  let compactApplied: Size | null = null;
  let sizeBeforeCompact: Size | null = null;
  $effect(() => {
    if (fixture) return;
    // The YouTube mode has its own size and minimum: the mini-player rule stays out of it.
    const compact = compactFor(surface, lyricsPhase);
    if (compact === null) return;
    const timer = setTimeout(() => {
      inWindow(async () => {
        const appWindow = getCurrentWindow();
        if (compact && compactApplied === null) {
          sizeBeforeCompact = { ...size };
          compactApplied = { ...COMPACT_SIZE };
          // Fixed by equal min and max sizes, not setResizable(false): on GTK that pins the window
          // to whatever size it has at that instant, swallowing the resize still in flight (measured).
          const fixed = new LogicalSize(COMPACT_SIZE.width, COMPACT_SIZE.height);
          await resize(COMPACT_SIZE);
          await appWindow.setMinSize(fixed);
          await appWindow.setMaxSize(fixed);
        } else if (!compact && compactApplied !== null) {
          const restore = restoreStillValid(size, compactApplied) && !settings.dockLocked ? sizeBeforeCompact : null;
          compactApplied = null;
          await unfix();
          if (restore) await resize(restore);
        }
      });
    }, COMPACT_DEBOUNCE_MS);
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

  function enterPlayerSize() {
    leaveGuard = "off";
    inWindow(async () => {
      const appWindow = getCurrentWindow();
      const { back, target } = playerEntry({ size, compact: compactApplied, sizeBeforeCompact, lastPlayerSize: settings.lastPlayerSize });
      sizeBeforePlayer = back;
      // Release the mini-player's fixed size, if any, before its rule could run again.
      compactApplied = null;
      // The size, then the mode's minimum (in one step, and the minimum even if the resize fails).
      await enterPlayerWindow(
        {
          setMaxSize: (max) => appWindow.setMaxSize(max === null ? null : new LogicalSize(max.width, max.height)),
          setSize: (next) => resize(next),
          setMinSize: (min) => appWindow.setMinSize(new LogicalSize(min.width, min.height)),
        },
        target,
      );
    });
  }

  function leavePlayerSize() {
    leaveGuard = "leaving";
    inWindow(async () => {
      const appWindow = getCurrentWindow();
      saveSettings({ ...settings, lastPlayerSize: playerSizeToKeep(size) });
      // Where to: still no lyrics, straight to the mini-player (one landing); else back where it came from.
      const exit = playerExit(sizeBeforePlayer, size, compactFor(surface, lyricsPhase) === true);
      sizeBeforePlayer = null;
      await appWindow.setMinSize(new LogicalSize(MIN_SIZE.width, MIN_SIZE.height));
      // Set before asking: the event that answers the request may come before `setSize` resolves.
      leaveGuard = leaveGuardAfterRequest(size, exit.target);
      // Back to the bar, when it came from one: the lock was never released.
      if (exit.target) await resize(exit.target);
      if (exit.compactFrom !== null) {
        // The mini-player, as its own rule sets it (equal min and max), with the size it gives back.
        sizeBeforeCompact = exit.compactFrom;
        compactApplied = { ...COMPACT_SIZE };
        const fixed = new LogicalSize(COMPACT_SIZE.width, COMPACT_SIZE.height);
        await appWindow.setMinSize(fixed);
        await appWindow.setMaxSize(fixed);
      }
    });
  }

  function queueOp(op: QueueOp) {
    if (!fixture) void invoke<WirePlayer>("player_queue", { op }).catch(() => {});
  }

  /** A search result into the queue: "Play" puts it next and plays it, "Add" appends it. One call
   *  each: Rust adds and plays in one step, and builds the queue item from the result. */
  function addResult(result: SearchResult, play: boolean) {
    if (!fixture) void invoke<WirePlayer>("player_add", { result, next: play, play }).catch(() => {});
  }

  /** A result chosen in the regular window's search: Rust pauses the system player if it plays,
   *  opens the YouTube mode and plays the result (`player_choose`), in one call. */
  function chooseResult(result: SearchResult) {
    regularPanel = "lyrics";
    if (!fixture) void invoke<WirePlayer>("player_choose", { result }).catch(() => {});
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
      void invoke<Settings>("get_settings").then((saved) => {
        settings = saved;
        // Closed as a bar: open as a bar.
        if (saved.dockLocked) inWindow(() => resize({ width: size.width, height: DOCK_DEFAULT_HEIGHT }));
      });
    }
    const stop = fixture ? Promise.resolve(() => {}) : listen<WireState>("linea://state", (event) => onState(event.payload));
    const onResize = () => {
      size = { width: window.innerWidth, height: window.innerHeight };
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
        sync,
      }}
      isPlaying={fixture?.youtube ? fixture.youtube.status.status === "playing" : playing}
      fixture={fixture?.youtube ? { tab: fixture.youtube.tab, query: fixture.youtube.query, results: fixture.youtube.results } : null}
      onQueue={queueOp}
      onPlayResult={(result) => addResult(result, true)}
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
      cover={shown.cover}
      coverIsCss={shown.coverIsCss}
      currentLine={currentLine?.text ?? null}
      currentLineData={currentLine}
      currentLineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      currentWordIndex={currentWordIndex(displayLines, currentLineId, positionMs - offsetMs)}
      isPlaying={playing}
      {positionMs}
      {durationMs}
      calibrationOffsetMs={offsetMs}
      onPlayPause={() => act({ kind: "playPause" })}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      expandDestination={settings.lastTallSize && settings.lastTallSize[0] > 760 ? "twoColumn" : "oneColumn"}
      onExpand={fixture ? undefined : expand}
    />
  {:else}
    <FloatingPanel>
      {#if surface === "idle"}
        <div class="idle" data-tauri-drag-region>
          <p class="idle__title" data-tauri-drag-region>{t("nothingPlaying")}</p>
          <p class="idle__detail" data-tauri-drag-region>{t("playSomething")}</p>
          <button type="button" class="idle__player" data-action="openPlayer" onclick={() => playerMode(true)}>{t("openPlayer")}</button>
        </div>
        {#if regularPanel !== "lyrics"}
          <div class="regular-panel" style:top="{CHROME_ROW_HEIGHT}px">{@render regularBody()}</div>
        {/if}
      {:else}
        <PlayingTwoCol
          title={shown.title}
          artist={shown.artist}
          isPlaying={playing}
          {positionMs}
          {durationMs}
          calibrationOffsetMs={offsetMs}
          cover={shown.cover}
          coverIsCss={shown.coverIsCss}
          {lines}
          lyricsSynced={synced}
          syncText={synced ? null : syncPill(lines.length > 0, synced, sync)}
          {currentLineId}
          lyricsPhase={lyrics.phase}
          noLyricsCause={lyrics.cause}
          onPlayPause={() => act({ kind: "playPause" })}
          onPrevious={() => act({ kind: "previous" })}
          onNext={() => act({ kind: "next" })}
          onSeek={fixture ? undefined : seekToFraction}
          panel={regularPanel === "lyrics" ? undefined : regularBody}
        />
      {/if}
      <!-- The old bar, over the cover column (all of a one-column window): never over the lyrics,
           whose rectangle starts under it in one column (`lyricsRect`) and in the glass column in two. -->
      <div class="regular-chrome" style:width="{chromeWidth}px" style:height="{CHROME_ROW_HEIGHT}px">
        <PlayerChrome
          panel={regularPanel}
          groups={REGULAR_GROUPS}
          onPanel={(next) => (regularPanel = regularPanel === next ? "lyrics" : next)}
          onHide={() => {
            if (!fixture) void invoke("hide_main");
          }}
          onMinimize={() => {
            if (!fixture) void getCurrentWindow().minimize();
          }}
          onDock={surface === "nolyrics" ? undefined : fixture ? () => {} : dock}
        />
      </div>
    </FloatingPanel>
  {/if}
</main>

{#snippet regularBody()}
  {#if regularPanel === "search"}
    <SearchPanel session={regularSearch} onPlay={chooseResult} onAdd={(result) => addResult(result, false)} />
  {:else}
    <div class="regular-key"><KeySettings offline={fixture !== null} /></div>
  {/if}
{/snippet}

<style>
  #linea {
    position: fixed;
    inset: 0;
  }
  .regular-chrome {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 20;
  }
  .regular-panel {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    flex-direction: column;
  }
  .regular-panel > :global(*) {
    flex: 1;
    min-height: 0;
  }
  .regular-key {
    padding: 12px;
    overflow-y: auto;
  }
  .idle {
    display: grid;
    place-content: center;
    gap: 6px;
    height: 100%;
    padding: 24px;
    text-align: center;
  }
  .idle__title {
    margin: 0;
    font: var(--font-heading);
    color: var(--text-primary);
  }
  .idle__detail {
    margin: 0;
    font: var(--font-caption);
    color: var(--text-secondary);
  }
  .idle__player {
    justify-self: center;
    margin-top: 12px;
    height: 30px;
    padding: 0 14px;
    border: 0;
    border-radius: 15px;
    font: var(--font-chrome);
    color: var(--text-primary);
    background: var(--surface-control-fill);
    cursor: pointer;
  }
  .idle__player:hover {
    background: var(--surface-lit-fill);
  }
</style>
