<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { createTicker } from "../lib/ticker";
  import type { Size } from "../player/fit";
  import { around, INK, inkAt, LYRICS_WITHIN_MS, openAt, SOONER_MS, stageIn } from "./onboarding";

  /**
   * How Linea opens the first time: the mark is drawn in one stroke, runs off its own way into a line, and the line opens
   * onto the window under it, whatever that shows by then.
   */
  let {
    windowSize,
    active,
    sooner,
    waits,
    given = null,
    onOpens,
    onGone,
  }: {
    windowSize: Size;
    /** The window is on the screen, and somebody may see it: nothing moves before. */
    active: boolean;
    /** A song plays already. */
    sooner: boolean;
    /** Its lyrics are still being looked for: the mark stays a little for them. */
    waits: boolean;
    /** The gallery's: a moment of it, still. */
    given?: number | null;
    /** The line opens; what is under it begins `inMs` from now. */
    onOpens: (inMs: number) => void;
    onGone: () => void;
  } = $props();

  /** A frame held up makes it longer, never a jump. */
  const LATE_FRAME_MS = 60;
  /** Until here the mark is whole. */
  const HOLDS_AT = INK.unnamed[0];
  const skips = untrack(() => (sooner ? SOONER_MS : 0));

  let ms = $state(untrack(() => given ?? 0));
  let held = 0;
  let last: number | null = null;
  let told = false;
  const ticker = createTicker({ request: (frame) => requestAnimationFrame(frame), cancel: (handle) => cancelAnimationFrame(handle as number), onFrame: step });
  $effect(() => {
    last = null;
    ticker.setActive(given === null && active);
  });
  onDestroy(() => ticker.setActive(false));

  function step() {
    const now = performance.now();
    const passed = last === null ? 0 : Math.min(LATE_FRAME_MS, now - last);
    last = now;
    const rests = HOLDS_AT - skips;
    if (ms <= rests && ms + passed > rests) {
      if (waits && held < LYRICS_WITHIN_MS) return void (held += passed);
      // The rest of the mark's stay is not for who has a song on.
      ms += skips;
    }
    ms += passed;
    if (!told && ms >= INK.opens[0]) {
      told = true;
      onOpens(INK.sings - ms);
    }
    if (ms >= INK.opens[1]) onGone();
  }

  const ink = $derived(inkAt(ms));
  const open = $derived(openAt(ms, windowSize));
  const stage = $derived(stageIn(windowSize));
</script>

<div class="ink window-shape" role="img" aria-label="Linea" data-ink data-tauri-drag-region>
  <div class="ink__all" style:clip-path={open ? around(open, windowSize) : undefined}>
    {#if open === null}
      <svg width={windowSize.width} height={windowSize.height} aria-hidden="true">
        <g transform="translate({stage.x} {stage.y}) scale({stage.scale})">
          {#if ink.drawn > 0}<path d={ink.path} pathLength="1" stroke-dasharray={ink.drawn < 1 ? `${ink.drawn} 2` : undefined} stroke-width={ink.stroke} />{/if}
          <text x="356" y={350 + (1 - ink.name) * 8} opacity={ink.name}>Linea</text>
        </g>
      </svg>
    {/if}
  </div>
  {#if open !== null && !open.over}
    <svg width={windowSize.width} height={windowSize.height} aria-hidden="true">
      {#each [open.top, open.bottom] as y, edge (edge)}<path d="M{open.left} {y}H{open.right}" stroke-width={ink.stroke} opacity={open.edges} />{/each}
    </svg>
  {/if}
</div>

<style>
  .ink,
  .ink__all {
    position: absolute;
    inset: 0;
  }
  /* Over the screens' own layers, and under Google's sheet (`App.svelte`). */
  .ink {
    z-index: 30;
  }
  .ink__all {
    background: radial-gradient(120% 120% at 22% 0%, #4667f6, #1f31c6 58%, #141f8f);
    pointer-events: none;
  }
  svg {
    position: absolute;
    inset: 0;
    fill: none;
    stroke: #fff;
    stroke-linecap: round;
    stroke-linejoin: round;
    pointer-events: none;
  }
  text {
    fill: #fff;
    stroke: none;
    font-size: 44px;
    font-weight: 680;
    letter-spacing: -1.4px;
    text-anchor: middle;
  }
</style>
