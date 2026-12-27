<script lang="ts" module>
  import type { WireVolume } from "./state";

  /** The volume of whoever plays: how loud (0 is a mute), and what the person does to it (`VolumeControl`). */
  export interface VolumeFace {
    level: WireVolume;
    step: (by: number) => void;
    to: (percent: number) => void;
    drag: (percent: number) => void;
    release: () => void;
    mute: () => void;
    /** The gallery's: the pill is open. */
    held?: boolean;
  }
</script>

<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { t } from "./i18n";
  import { ENDS, VOLUME_PILL } from "./look";
  import { fractionAtX, volumeFractionToPercent } from "./transport";

  /**
   * The speaker at the right end of the transport's row, and the volume that opens in its place (direction A, approved on
   * 2026-12-27): a pill of glass that grows to the left from the icon, with the level in it. The icon is always there and
   * stays where it is; it shows the level, and a press mutes or brings back what was heard. The pill opens under the
   * pointer or with the focus, and goes by itself `LEAVES_MS` after both left; closed, only the icon takes the pointer, so
   * the button the pill goes over (`open`, which the row reads to clear it) is as reachable as the others.
   *
   * It is put at a point: where the speaker's ink ends, in the middle of the row.
   */
  let {
    volume,
    size,
    width,
    flat = false,
    still = true,
    open = $bindable(false),
  }: {
    volume: VolumeFace;
    /** The icon's box. */
    size: number;
    /** The open pill's. */
    width: number;
    /** No shadow outside the pill: the video is right over it. */
    flat?: boolean;
    /** Not on its way between two forms, where nothing opens. */
    still?: boolean;
    open?: boolean;
  } = $props();

  const LEAVES_MS = 700;
  /** A finger leaves as it lifts: the pill waits for it to come back to the level. */
  const TOUCH_LEAVES_MS = 3_000;
  const STEP = 5;
  /** A notch of the wheel, 100 px, is 5%; a line is what a browser scrolls for it. */
  const WHEEL_PX = 20;
  const LINE_PX = 33;

  let root = $state<HTMLElement | null>(null);
  let track = $state<HTMLElement | null>(null);
  let leaving: ReturnType<typeof setTimeout> | undefined;
  let inside = false;
  /** The finger that opened it does not mute as well. */
  let opened = false;
  /** `null`: nobody knows it until the person uses it. The speaker is as one that sounds, and the level has no fill. */
  const level = $derived(volume.level === "unasked" ? null : Math.round(volume.level));
  const opens = $derived(still && (open || volume.held === true));
  const icon = $derived(t(level === 0 ? "unmute" : "mute"));
  /** Where the icon's box ends past its ink. */
  const over = $derived(size * (1 - ENDS.ink));

  $effect(() => {
    if (!still) shut();
  });
  // Closed as it comes: one that left open, with a player that has no volume, does not come back so.
  onMount(shut);
  onDestroy(() => clearTimeout(leaving));

  function shut() {
    clearTimeout(leaving);
    open = false;
  }
  function show() {
    clearTimeout(leaving);
    open = still;
  }
  function leaves(after = LEAVES_MS) {
    clearTimeout(leaving);
    leaving = setTimeout(() => {
      if (!inside && !root?.querySelector(":focus-visible")) open = false;
    }, after);
  }

  let grabbed = false;
  const at = (event: PointerEvent) => {
    const { left, width } = track!.getBoundingClientRect();
    return volumeFractionToPercent(fractionAtX(event.clientX, left, width));
  };
  function grab(event: PointerEvent) {
    if (event.button !== 0) return;
    grabbed = true;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    volume.drag(at(event));
  }
  function letGo() {
    if (!grabbed) return;
    grabbed = false;
    volume.release();
  }

  /** What the wheel has not made a whole step yet. */
  let wheeled = 0;
  function wheel(event: WheelEvent) {
    event.preventDefault();
    wheeled -= (event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? event.deltaY : event.deltaY * LINE_PX) / WHEEL_PX;
    const by = Math.trunc(wheeled);
    if (by === 0) return;
    wheeled -= by;
    volume.step(by);
  }

  function key(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const by = { ArrowRight: STEP, ArrowUp: STEP, ArrowLeft: -STEP, ArrowDown: -STEP }[event.key];
    const to = { Home: 0, End: 100 }[event.key];
    if (by !== undefined) volume.step(by);
    else if (to !== undefined) volume.to(to);
    else return;
    event.preventDefault();
  }
  const mac = /Mac/.test(navigator.platform);
  /** ⌘↑ and ⌘↓ on a Mac, whose Ctrl with them is the system's, and Ctrl elsewhere: from anywhere but where one types. */
  function shortcut(event: KeyboardEvent) {
    if (!(mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) || event.altKey || event.shiftKey) return;
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    if (event.target instanceof Element && event.target.closest("input, textarea, [contenteditable]")) return;
    event.preventDefault();
    volume.step(event.key === "ArrowUp" ? STEP : -STEP);
    show();
    leaves();
  }
</script>

<svelte:window onkeydown={shortcut} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={root}
  class="volume"
  class:open={opens}
  class:flat
  style:width="{width}px"
  style:right="{-VOLUME_PILL.past}px"
  data-volume={level ?? "unasked"}
  data-volume-open={opens ? "" : undefined}
  onpointerenter={(event) => {
    inside = event.pointerType !== "touch";
    opened = !inside && !open;
    show();
  }}
  onpointerleave={(event) => {
    inside = false;
    leaves(event.pointerType === "touch" ? TOUCH_LEAVES_MS : LEAVES_MS);
  }}
  onfocusin={(event) => {
    if ((event.target as HTMLElement).matches(":focus-visible")) show();
  }}
  onfocusout={() => leaves(0)}
  onwheel={wheel}
>
  <div class="pill"></div>
  <button
    class="mute"
    type="button"
    aria-label={icon}
    title={icon}
    data-action="mute"
    onclick={() => {
      if (!opened) volume.mute();
      opened = false;
    }}
  >
    <svg class="speaker" viewBox="0 0 24 24" width={size} height={size} style:right="{VOLUME_PILL.past - over}px" aria-hidden="true" data-contrast="control">
      <path class="speaker__body" d="M3.3 9.4H6.6L11 5.6V18.4L6.6 14.6H3.3Z" />
      <path class="speaker__part" style:opacity={level === 0 ? 0 : 1} d="M14.6 9.2a4 4 0 0 1 0 5.6" />
      <path class="speaker__part" style:opacity={level === 0 ? 0 : level === null || level > 50 ? 1 : 0.32} d="M17.4 6.6a7.7 7.7 0 0 1 0 10.8" />
      <path class="speaker__part" style:opacity={level === 0 ? 1 : 0} d="M15.2 9.4l5.2 5.2M20.4 9.4l-5.2 5.2" />
    </svg>
  </button>
  <div
    class="slide"
    style:padding="0 {VOLUME_PILL.right - 44}px 0 {VOLUME_PILL.left}px"
    role="slider"
    tabindex={opens ? 0 : -1}
    aria-label={t("volume")}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={level ?? undefined}
    aria-valuetext={level === null ? t("levelUnknown") : level === 0 ? t("muted") : `${level}%`}
    onpointerdown={grab}
    onpointermove={(event) => grabbed && volume.drag(at(event))}
    onpointerup={letGo}
    onpointercancel={letGo}
    onlostpointercapture={letGo}
    onkeydown={key}
  >
    <div class="track" bind:this={track} style:height="{VOLUME_PILL.track}px"><i style:width="{level ?? 0}%"></i></div>
  </div>
</div>

<style>
  .volume {
    position: absolute;
    top: -18px;
    height: 36px;
    border-radius: 18px;
    pointer-events: none;
  }
  .volume.open {
    pointer-events: auto;
  }
  /* The house's glass, and its order (`home/Invite.svelte`). */
  .pill {
    position: absolute;
    top: 0;
    right: 0;
    width: 44px;
    height: 36px;
    border-radius: 18px;
    background: rgba(48, 42, 50, 0.74);
    -webkit-backdrop-filter: blur(26px) saturate(1.4);
    backdrop-filter: blur(26px) saturate(1.4);
    box-shadow:
      0 14px 40px rgba(0, 0, 0, 0.4),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.2);
    opacity: 0;
    transition:
      width 340ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 140ms;
  }
  .flat .pill {
    box-shadow: inset 0 0 0 0.5px rgba(255, 255, 255, 0.2);
  }
  .open .pill {
    width: 100%;
    opacity: 1;
  }
  .slide {
    position: absolute;
    top: 0;
    right: 44px;
    left: 0;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    height: 36px;
    border-radius: 18px;
    opacity: 0;
    cursor: pointer;
    touch-action: none;
    transition: opacity 120ms;
  }
  .open .slide {
    opacity: 1;
    transition-delay: 120ms;
  }
  .track {
    flex: 1;
    overflow: hidden;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.22);
  }
  .track i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: #fff;
  }
  .mute {
    position: absolute;
    top: -2px;
    right: 0;
    width: 44px;
    height: 40px;
    padding: 0;
    border: 0;
    border-radius: 18px;
    color: #fff;
    background: none;
    cursor: pointer;
    pointer-events: auto;
  }
  .speaker {
    position: absolute;
    top: 50%;
    display: block;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transform: translateY(-50%);
  }
  .speaker__body {
    fill: currentColor;
    stroke-width: 1.6;
  }
  .speaker__part {
    transition: opacity 150ms;
  }
  .mute:focus-visible,
  .slide:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .pill,
    .slide,
    .speaker__part {
      transition: none !important;
    }
  }
</style>
