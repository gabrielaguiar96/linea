<script lang="ts">
  // The floating window: one state event in, one surface out (spec 4.1). The surfaces are the
  // ported ones; this file only derives their props and turns their gestures into `control_media`.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import DockBar from "./lib/DockBar.svelte";
  import FloatingPanel from "./lib/FloatingPanel.svelte";
  import PlayingTwoCol from "./lib/PlayingTwoCol.svelte";
  import WindowControls from "./lib/WindowControls.svelte";
  import { activeLineId } from "./lib/activeLine";
  import { artworkDataUrl } from "./lib/artwork";
  import { COMPACT_DEBOUNCE_MS, COMPACT_SIZE, restoreStillValid, wantsCompact } from "./lib/autoCompact";
  import { DOCK_DEFAULT_HEIGHT } from "./lib/dock";
  import { PFB_FIXTURES } from "./lib/fixtures";
  import { type Hold, armHold, consumeHold, seekArrived } from "./lib/hold";
  import { t } from "./lib/i18n";
  import { instrumentalDisplayLines, instrumentalEndsAtMs, type LyricLine } from "./lib/instrumental";
  import { interpolatedPositionMs } from "./lib/playhead";
  import { applyState, clockInput, initialView, type WireState } from "./lib/state";
  import { lyricsPhaseFor, surfaceFor } from "./lib/surface";
  import { type SurfaceAction, toControl } from "./lib/surfaceAction";
  import { currentWordIndex } from "./lib/wordHighlight";

  type Size = { width: number; height: number };
  type Settings = { dockLocked: boolean; lastTallSize: [number, number] | null };

  /** `?fixture=<name>` renders a fixed surface (the snapshot rig); it changes nothing else. */
  const fixture = PFB_FIXTURES[new URLSearchParams(location.search).get("fixture") ?? ""] ?? null;

  let view = $state(initialView);
  let cover = $state<string | null>(null);
  let now = $state(Date.now());
  let size = $state<Size>({ width: window.innerWidth, height: window.innerHeight });
  let settings = $state<Settings>({ dockLocked: false, lastTallSize: null });
  let hovering = $state(false);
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
  const surface = $derived(
    fixture?.surface === "dock"
      ? "bar"
      : fixture?.surface === "twoColumn"
        ? "wide"
        : surfaceFor({ width: size.width, height: size.height, hasTrack, phase: lyricsPhase, dockLocked: settings.dockLocked }),
  );

  const playing = $derived(fixture ? false : (playHold?.target ?? view.clock?.playing ?? false));
  const positionMs = $derived.by(() => {
    if (fixture) return fixture.positionMs;
    if (seekShownAt) return seekShownAt.positionMs + (playing ? now - seekShownAt.atMs : 0);
    return view.clock ? interpolatedPositionMs(clockInput(view.clock), now) : 0;
  });
  const durationMs = $derived(fixture ? fixture.durationMs : (view.clock?.durationMs ?? 0));
  const synced = $derived(fixture ? true : view.synced);
  const offsetMs = $derived(fixture ? 0 : view.calibrationOffsetMs);
  const lines = $derived<LyricLine[]>(fixture ? fixture.lines : view.lines);
  // The surfaces add instrumental rows; the active line is resolved over that same list.
  const displayLines = $derived(instrumentalDisplayLines(lines, { synced, approximateTiming: false, durationMs }));
  const currentLineId = $derived(fixture ? fixture.currentLineId : activeLineId(displayLines, positionMs, offsetMs, synced));
  const currentIndex = $derived(displayLines.findIndex((line) => line.id === currentLineId));
  const currentLine = $derived(currentIndex >= 0 ? displayLines[currentIndex] : null);

  const shown = $derived({
    title: fixture?.title ?? view.title ?? "",
    artist: fixture?.artist ?? view.artist ?? "",
    cover: fixture?.cover ?? cover,
    // Every fixture cover is an image (`data:` SVG): the same path as a real cover, tint included.
    coverIsCss: false,
  });

  function act(action: SurfaceAction) {
    if (fixture) return;
    const request = toControl(action, playing);
    if (request.action === "play" || request.action === "pause") playHold = armHold(request.action === "play");
    if (request.action === "seek" && request.positionMs !== undefined) {
      seekHold = armHold(request.positionMs);
      seekShownAt = { positionMs: request.positionMs, atMs: Date.now() };
    }
    void invoke<boolean>("control_media", { action: request.action, positionMs: request.positionMs });
  }

  function seekToFraction(fraction: number) {
    if (durationMs > 0) act({ kind: "seek", positionMs: fraction * durationMs });
  }

  async function resize(next: Size) {
    await getCurrentWindow().setSize(new LogicalSize(next.width, next.height));
  }

  /** The smallest window (the bar and the mini-player must fit). */
  const MIN_SIZE: Size = { width: 320, height: 54 };

  function saveSettings(next: Settings) {
    settings = next;
    void invoke("set_settings", { settings: next });
  }

  function dock() {
    saveSettings({ dockLocked: true, lastTallSize: [Math.round(size.width), Math.round(size.height)] });
    void resize({ width: size.width, height: DOCK_DEFAULT_HEIGHT });
  }

  function expand() {
    const [width, height] = settings.lastTallSize ?? [600, 600];
    saveSettings({ ...settings, dockLocked: false });
    void resize({ width, height });
  }

  // No lyrics: the window becomes the fixed mini-player; lyrics back: the size the owner had.
  let compactApplied: Size | null = null;
  let sizeBeforeCompact: Size | null = null;
  $effect(() => {
    if (fixture) return;
    const compact = wantsCompact(lyricsPhase, false, surface === "bar");
    const timer = setTimeout(() => {
      const appWindow = getCurrentWindow();
      if (compact && compactApplied === null) {
        sizeBeforeCompact = { ...size };
        compactApplied = { ...COMPACT_SIZE };
        // Fixed by equal min and max sizes, not setResizable(false): on GTK that pins the window to
        // whatever size it has at that instant, swallowing the resize still in flight (measured).
        const fixed = new LogicalSize(COMPACT_SIZE.width, COMPACT_SIZE.height);
        void resize(COMPACT_SIZE).then(() => appWindow.setMinSize(fixed)).then(() => appWindow.setMaxSize(fixed));
      } else if (!compact && compactApplied !== null) {
        const restore = restoreStillValid(size, compactApplied) ? sizeBeforeCompact : null;
        compactApplied = null;
        void appWindow
          .setMaxSize(null)
          .then(() => appWindow.setMinSize(new LogicalSize(MIN_SIZE.width, MIN_SIZE.height)))
          .then(() => (restore ? resize(restore) : undefined));
      }
    }, COMPACT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  // The cover follows the track; a late answer for a previous track is dropped.
  $effect(() => {
    const url = view.artwork.status === "found" ? view.artwork.url : null;
    if (url === null) {
      cover = null;
      return;
    }
    let current = true;
    void artworkDataUrl(url).then((dataUrl) => {
      if (current) cover = dataUrl;
    });
    return () => {
      current = false;
    };
  });

  function onState(next: WireState) {
    view = applyState(view, next);
    if (playHold !== null) playHold = consumeHold(playHold, view.clock?.playing ?? false).hold;
    if (seekHold !== null) {
      const polled = view.clock ? interpolatedPositionMs(clockInput(view.clock), Date.now()) : 0;
      const target = seekShownAt ? seekShownAt.positionMs + (playing ? Date.now() - seekShownAt.atMs : 0) : seekHold.target;
      const { hold, apply } = consumeHold({ ...seekHold, target }, polled, seekArrived);
      seekHold = hold;
      if (apply) seekShownAt = null;
    }
  }

  onMount(() => {
    if (!fixture) {
      void invoke<WireState>("get_state").then(onState);
      void invoke<Settings>("get_settings").then((saved) => (settings = saved));
    }
    const stop = fixture ? Promise.resolve(() => {}) : listen<WireState>("linea://state", (event) => onState(event.payload));
    const onResize = () => (size = { width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", onResize);
    // The playhead: requestAnimationFrame stops in a hidden window; the position is read from
    // absolute time, so the first frame back lands on the right spot.
    let frame = requestAnimationFrame(function tick() {
      now = Date.now();
      frame = requestAnimationFrame(tick);
    });
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("resize", onResize);
      void stop.then((unlisten) => unlisten());
    };
  });
</script>

<main
  id="linea"
  data-surface={surface}
  data-lyrics-state={fixture ? "found" : view.status}
  onpointerenter={() => (hovering = true)}
  onpointerleave={() => (hovering = false)}
>
  {#if surface === "bar"}
    <DockBar
      title={shown.title}
      cover={shown.cover}
      coverIsCss={shown.coverIsCss}
      currentLine={currentLine?.text ?? null}
      currentLineData={currentLine}
      currentLineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      currentWordIndex={currentWordIndex(displayLines, currentLineId, positionMs)}
      isPlaying={playing}
      {positionMs}
      {durationMs}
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
        </div>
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
          {currentLineId}
          lyricsPhase={lyrics.phase}
          noLyricsCause={lyrics.cause}
          onPlayPause={() => act({ kind: "playPause" })}
          onPrevious={() => act({ kind: "previous" })}
          onNext={() => act({ kind: "next" })}
          onSeek={fixture ? undefined : seekToFraction}
        />
      {/if}
      {#if !fixture}
        <WindowControls visible={hovering} onClose={() => void getCurrentWindow().hide()} onDock={surface === "nolyrics" ? undefined : dock} />
      {/if}
    </FloatingPanel>
  {/if}
</main>

<style>
  #linea {
    position: fixed;
    inset: 0;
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
</style>
