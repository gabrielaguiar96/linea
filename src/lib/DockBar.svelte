<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/DockBar.svelte -->
<script lang="ts">
  import Backdrop from "./Backdrop.svelte";
  import { DOCK, DOCK_RESIZE_EDGE, dockBarHeight, dockCenter, dockProgressRect } from "./dock";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import type { LyricLine } from "./instrumental";
  import { PROGRESS, TOP_BAR, TRANSPORT, wordMark } from "./look";
  import StrokeIcon from "./StrokeIcon.svelte";
  import Transport from "./Transport.svelte";
  import { WORD_TONE_COLORS, wordPieces } from "./wordHighlight";

  /**
   * The bar: the whole window is one strip. The cover (46), the current line big on one row (ellipsis, never
   * shrunk), the next line under it, and on the right previous, play/pause, next and expand, always drawn.
   * The progress runs inside the bar, from after the cover to before the transport, 2 px tall and 7 px above
   * its bottom edge (`DOCK.progressInset`), so it never crosses the rounded corners. One backdrop, the same as every screen.
   *
   * With no track (`hasTrack` false, the locked bar with nothing playing) it stays a bar: an empty cover, "Nothing
   * playing" where the line goes, only the expand on the right and no progress.
   *
   * The whole window drags, except its bottom 8 px: that strip stays the window's resize edge, and the
   * progress inside it is only an indicator, never a target.
   */
  let {
    title,
    hasTrack,
    cover = null,
    /** The current line's text (the parent resolves its id); `null` falls back to the title. */
    currentLine = null,
    /** The whole current line: it carries `words` and `isInstrumental`. */
    currentLineData = null,
    /** The next non-instrumental line after the current one. */
    nextLine = null,
    currentLineEndsAtMs = null,
    currentWordIndex = null,
    /** Changing track: the skips dim and take no click. */
    skipDisabled = false,
    isPlaying = true,
    positionMs = 0,
    /** Lyric time = track position − offset: the dots run on lyric time. */
    calibrationOffsetMs = 0,
    durationMs = 0,
    onPlayPause = () => {},
    onPrevious = () => {},
    onNext = () => {},
    /** The tall mode it goes to, so the button names where it leads. */
    expandDestination = null,
    onExpand,
  }: {
    title: string;
    /** Whether there is a track at all: `title` is only what is displayed, an empty one is still a track. */
    hasTrack: boolean;
    cover?: string | null;
    currentLine?: string | null;
    currentLineData?: LyricLine | null;
    nextLine?: string | null;
    currentLineEndsAtMs?: number | null;
    currentWordIndex?: number | null;
    skipDisabled?: boolean;
    isPlaying?: boolean;
    positionMs?: number;
    calibrationOffsetMs?: number;
    durationMs?: number;
    onPlayPause?: () => void;
    onPrevious?: () => void;
    onNext?: () => void;
    expandDestination?: "oneColumn" | "twoColumn" | null;
    onExpand: () => void;
  } = $props();

  const expandLabel = $derived(expandDestination === "twoColumn" ? t("expandWide") : t("expandColumn"));

  let frameWidth = $state(0);
  let frameHeight = $state(0);
  let controlsWidth = $state(0);

  const center = $derived(dockCenter({ hasTrack, title, currentLine }));
  const noTrack = $derived(center === "idle");
  /** `barH = min(size.height, heightDock)`: the strip inside the window (a locked bar may still be tall mid-morph). */
  const barHeight = $derived(dockBarHeight(frameHeight));
  const showLine = $derived(center === "line");
  const played = $derived(durationMs > 0 ? Math.min(1, Math.max(0, positionMs / durationMs)) : 0);
  const progress = $derived(dockProgressRect(frameWidth, barHeight, frameWidth - DOCK.padX - controlsWidth));
  /** The controls are measured by a resize observer: until then the progress would run under them. */
  const progressShown = $derived(controlsWidth > 0 && frameWidth > 0);
  const words = $derived(showLine ? (currentLineData?.words ?? []) : []);
  /** The expand button is a glyph with the transport's hit area, so glyph to glyph is the transport's gap. */
  const HIT = 12;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dock window-shape" bind:clientWidth={frameWidth} bind:clientHeight={frameHeight} data-tauri-drag-region>
  <Backdrop src={cover} aspect="square" />

  <div class="dock__strip" style:height="{barHeight}px">
    <div class="dock__row" style:padding="0 {DOCK.padX}px" style:gap="{DOCK.gap}px" data-tauri-drag-region>
      {#if cover}
        <img
          class="dock__cover"
          style:width="{DOCK.cover}px"
          style:height="{DOCK.cover}px"
          style:border-radius="{DOCK.coverRadius}px"
          src={cover}
          alt=""
          data-tauri-drag-region
        />
      {:else}
        <!-- The note is decorative: it carries no contrast mark. -->
        <div
          class="dock__cover dock__cover--empty"
          style:width="{DOCK.cover}px"
          style:height="{DOCK.cover}px"
          style:border-radius="{DOCK.coverRadius}px"
          data-tauri-drag-region
        >
          <StrokeIcon name="note" size={Math.round(DOCK.cover / 2)} />
        </div>
      {/if}

      <div class="dock__text" data-tauri-drag-region>
        {#if noTrack}
          <div class="dock__line" style:font-size="{DOCK.linePx}px" style:font-weight={DOCK.lineWeight} data-contrast="current" data-tauri-drag-region>
            {t("nothingPlaying")}
          </div>
        {:else if currentLineData?.isInstrumental}
          <div class="dock__line dock__line--dots" style:font-size="{DOCK.linePx}px" data-tauri-drag-region>
            <InstrumentalDots
              startMs={currentLineData.timestampMs ?? 0}
              endsAtMs={currentLineEndsAtMs}
              positionMs={positionMs - calibrationOffsetMs}
            />
          </div>
        {:else if words.length > 0}
          <div class="dock__line" style:font-size="{DOCK.linePx}px" style:font-weight={DOCK.lineWeight} data-content data-tauri-drag-region>
            {#each wordPieces(words, currentWordIndex, "current") as piece, i (i)}<span
                style:color={WORD_TONE_COLORS[piece.tone]}
                data-contrast={wordMark("current", piece.tone)}
                data-tauri-drag-region>{piece.text}</span
              >{/each}
          </div>
        {:else}
          <div class="dock__line" style:font-size="{DOCK.linePx}px" style:font-weight={DOCK.lineWeight} data-contrast="current" data-content data-tauri-drag-region>
            {showLine ? currentLine : title}
          </div>
        {/if}
        {#if !noTrack && nextLine}
          <!-- The next lyric line: it recedes as every line off the current one does (`inactive`). -->
          <div
            class="dock__next"
            style:font-size="{DOCK.nextPx}px"
            style:color="rgba(255,255,255,{DOCK.nextAlpha})"
            data-contrast="inactive"
            data-content
            data-tauri-drag-region
          >
            {nextLine}
          </div>
        {/if}
      </div>

      <div class="dock__controls" bind:clientWidth={controlsWidth} style:gap="{TRANSPORT.bar.gap - HIT}px">
        {#if !noTrack}
          <Transport {isPlaying} size="bar" {onPrevious} {onPlayPause} {onNext} {skipDisabled} />
        {/if}
        <button
          class="dock__expand"
          type="button"
          style:width="{TRANSPORT.bar.skip + HIT}px"
          style:color={TOP_BAR.activeColor}
          onclick={onExpand}
          title={expandLabel}
          aria-label={expandLabel}
          data-action="expand"
        >
          <StrokeIcon name="expand" size={TRANSPORT.bar.skip} contrast="control" />
        </button>
      </div>
    </div>

    <!-- The window's bottom edge stays its resize: this strip has no drag mark, and the progress over it
         takes no pointer. -->
    <div class="dock__edge" style:height="{DOCK_RESIZE_EDGE}px" aria-hidden="true"></div>
    {#if !noTrack && progressShown}
      <div
        class="dock__progress"
        style:left="{progress.x}px"
        style:top="{progress.y}px"
        style:width="{progress.width}px"
        style:height="{progress.height}px"
        style:background={PROGRESS.track}
        aria-hidden="true"
      >
        <span style:width="{played * 100}%" style:background={PROGRESS.fill}></span>
      </div>
    {/if}
  </div>
</div>

<style>
  .dock {
    position: relative;
    width: 100%;
    height: 100%;
    /* The rounded edge, its own layer and its clip: `.window-shape` (tokens.css). */
    display: flex;
    flex-direction: column;
    justify-content: center;
    color: #fff;
  }

  .dock__strip {
    position: relative;
    flex: none;
  }

  .dock__row {
    position: relative;
    display: flex;
    height: 100%;
    align-items: center;
    box-sizing: border-box;
  }

  .dock__cover {
    flex: none;
    object-fit: cover;
    box-shadow: 0 1px 8px rgba(0, 0, 0, 0.3);
  }
  .dock__cover--empty {
    display: grid;
    place-items: center;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.75);
    box-shadow: none;
  }

  .dock__text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dock__line,
  .dock__next {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: start;
  }
  .dock__line {
    color: #fff;
    letter-spacing: -0.01em;
    line-height: 1.2;
  }
  .dock__line--dots {
    min-height: 1.2em;
    display: flex;
    align-items: center;
  }
  .dock__next {
    line-height: 1.3;
  }

  .dock__controls {
    flex: none;
    display: flex;
    align-items: center;
  }
  .dock__expand {
    display: grid;
    flex: none;
    place-items: center;
    height: 100%;
    min-height: 32px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .dock__expand:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
    border-radius: 6px;
  }

  .dock__edge {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
  }
  .dock__progress {
    position: absolute;
    border-radius: 1px;
    overflow: hidden;
    pointer-events: none;
  }
  .dock__progress span {
    display: block;
    height: 100%;
  }
</style>
