<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { type HSB, edgeTint, glassColorForWhiteLyrics, sampleEdgeHSB, surfaceGradient, waitUntilReadable } from "../lib/coverTint";
  import { QUEUE_PLATE } from "../lib/design";
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import { panelTintAlpha } from "../lib/panelContrast";
  import { type Stamp, stamped } from "../lib/stamp";
  import type { QueueOp, SearchResult, WirePlayer } from "../lib/state";
  import { BACKDROP, backdropDarken, readThumbnail } from "./backdrop";
  import { type Rect, playerLayout } from "./layout";
  import PlayerChrome, { type PlayerPanel } from "./PlayerChrome.svelte";
  import PlayerFrame from "./PlayerFrame.svelte";
  import PlayerLyrics from "./PlayerLyrics.svelte";
  import PlayerStrip from "./PlayerStrip.svelte";
  import QueuePanel from "./QueuePanel.svelte";
  import { createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";

  /**
   * The YouTube mode, in the old app's look (owner's decision, 2026-12-15): the glass pill bar on
   * top, the video, the title and transport strip right under it, and the panel (lyrics, queue,
   * search), each in its own rectangle (`playerLayout`). The whole surface is tinted by the
   * playing video's thumbnail (`coverTint`, as the old screens are by the cover); the video's area
   * (`layout.backdrop`) is the thumbnail itself, blurred and tinted, behind the pill bar, the video and
   * the strip, as the old cover column was the cover (`backdrop.ts`); beside the video the panel is
   * the old glass column.
   *
   * Nothing sits over the video: no glass, scrim, lens, drag area or control. The rectangles never
   * overlap it, and no element whose box holds it drags the window or filters what is behind it:
   * the pill bar, the strip and the backdrop's bands around the video (`layout.bands`) drag.
   */
  let {
    player,
    fallbackTitle,
    fallbackDetail,
    lyrics,
    isPlaying,
    fixture = null,
    onQueue,
    onPlayResult,
    onAddResult,
    onPlayPause,
    onPrevious,
    onNext,
    onLeave,
    onHide,
    onMinimize,
  }: {
    player: WirePlayer | null;
    /** The track's title and artist when the queue has none (the state's `nowPlaying`). */
    fallbackTitle: string;
    fallbackDetail: string;
    lyrics: {
      lines: LyricLine[];
      synced: boolean;
      currentLineId: string | null;
      positionMs: number;
      calibrationOffsetMs: number;
      phase: LyricsPhase;
      cause: NoLyricsCause;
      /** The pill over the lyrics (`cuedSyncPill`, App's), or `null`. */
      syncText: string | null;
    };
    /** What the play/pause button shows (`transportPlaying`). */
    isPlaying: boolean;
    /** The snapshot rig: the frame is an empty block, the panel and the search are given. */
    fixture?: { tab: "lyrics" | "queue" | "search"; query?: string; results?: SearchResult[] } | null;
    onQueue: (op: QueueOp) => void;
    onPlayResult: (result: SearchResult) => void;
    onAddResult: (result: SearchResult) => void;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
    onLeave: () => void;
    onHide: () => void;
    onMinimize: () => void;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  // svelte-ignore state_referenced_locally
  let panel = $state<PlayerPanel>(fixture?.tab ?? "lyrics");
  /** The search of this stay in the mode: here, not in the panel, so a panel switch keeps it. The
   *  rig's search is fixed for the page's life. */
  const search = untrack(() =>
    fixture
      ? createSearchSession(null, { query: fixture.query ?? "", results: fixture.results ?? [] })
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  const layout = $derived(playerLayout(width, height));
  /** The stay in the mode (Rust `PlayerState::session`): it keys the frame and is the frame's session. */
  const stay = $derived(player?.session ?? 0);
  /** Signing out of YouTube holds the frame down (Rust `PlayerState::framed`): the video's box stays
   *  empty, and once the frame of the last stay is gone from the page Rust hears it, before it removes
   *  YouTube's data (`player_unframed`). Effects run after the DOM update that took the frame out. */
  const framed = $derived(player?.framed ?? true);
  $effect(() => {
    if (framed || fixture !== null) return;
    void invoke("player_unframed", { session: stay }).catch(() => {});
  });
  const queue = $derived(player?.queue ?? []);
  const current = $derived(player?.current ?? null);
  const currentItem = $derived(current === null ? null : (queue[current] ?? null));
  const title = $derived(currentItem ? (currentItem.title ?? t("youtubeVideo")) : fallbackTitle);
  const detail = $derived(currentItem ? (currentItem.channel ?? null) : fallbackDetail || null);
  const status = $derived(player?.status ?? { status: "idle" as const });
  const note = $derived(status.status === "failed" ? t("playerFailed") : status.status === "loading" ? t("playerLoading") : null);

  // The tint (the edge of the playing video's thumbnail) and the backdrop (its picture, small, for the
  // page to blur, and the darkening white text needs on it), read once the thumbnail can be read (the
  // same path as the covers), stamped with the thumbnail they came from so a new video never wears
  // the last one's.
  const thumbnailUrl = $derived(currentItem?.thumbnailUrl ?? null);
  let tintStamp = $state<Stamp<HSB>>(null);
  const tint = $derived(stamped(tintStamp, thumbnailUrl));
  let backdropStamp = $state<Stamp<{ src: string; darken: number }>>(null);
  const backdrop = $derived(stamped(backdropStamp, thumbnailUrl));
  $effect(() => {
    const url = thumbnailUrl;
    if (url === null) return;
    let cancelled = false;
    void artworkDataUrl(url).then((dataUrl) => {
      if (cancelled || dataUrl === null) return;
      const image = new Image();
      image.onload = () => {
        void waitUntilReadable(image).then(() => {
          if (cancelled) return;
          const edge = sampleEdgeHSB(image);
          if (edge === null) return;
          const read = edgeTint(edge);
          const color = glassColorForWhiteLyrics(read.color, read.isLight);
          tintStamp = { key: url, value: color };
          const picture = readThumbnail(image);
          if (picture !== null) backdropStamp = { key: url, value: { src: picture.src, darken: backdropDarken(picture.cells, color) } };
        });
      };
      image.src = dataUrl;
    });
    return () => {
      cancelled = true;
    };
  });
  const gradient = $derived(tint === null ? { top: QUEUE_PLATE.fallbackColor, bottom: QUEUE_PLATE.fallbackColor } : surfaceGradient(tint));
  /** Darkening the glass column needs for white lyrics to keep 4.5:1 (`panelContrast`). */
  const glassDarken = $derived(tint === null ? 0 : panelTintAlpha(tint));

  const place = (r: Rect) => `left:${r.x}px;top:${r.y}px;width:${r.width}px;height:${r.height}px`;
</script>

<!-- `data-player-size` is the size the layout was computed from (`bind:clientWidth/clientHeight`, a
     ResizeObserver, which lands after the window's own size and `innerWidth`): the e2e reads a layout
     once it says the size the window was given. -->
<div
  class="yt"
  bind:clientWidth={width}
  bind:clientHeight={height}
  style:--tint-top={gradient.top}
  style:--tint-bottom={gradient.bottom}
  data-player-layout={layout.mode}
  data-player-size="{width}x{height}"
  data-player-status={status.status}
  data-player-reason={status.status === "failed" ? status.reason : undefined}
  data-player-tinted={tint === null ? "false" : "true"}
  data-player-backdrop={backdrop === null ? "false" : "true"}
>
  <!-- The video's area: the thumbnail, blurred and tinted, BEHIND the pill bar, the video and the
       strip (it comes first, and nothing in it takes the pointer). Without a thumbnail the surface's
       flat tint shows, as before. -->
  <div class="yt__backdrop" class:is-below={layout.mode === "below"} style={place(layout.backdrop)} aria-hidden="true">
    {#if backdrop}
      <img class="yt__backdrop-art" src={backdrop.src} alt="" style:filter="blur({BACKDROP.blurPx}px) saturate(1.15)" />
      <div class="yt__backdrop-tint" style:opacity={BACKDROP.tintOpacity}></div>
      <div class="yt__backdrop-darken" style:background="rgba(0,0,0,{backdrop.darken})"></div>
    {/if}
  </div>
  <!-- The bands the 16:9 video leaves in the backdrop drag the window, as the pill bar and the strip
       do: each is its own empty box, clear of the video and of every control (`layout.bands`). -->
  {#each layout.bands as band, index (index)}
    <div class="yt__band" style={place(band)} data-player-band data-tauri-drag-region></div>
  {/each}

  <!-- The glass column beside the video: in its own rectangle, under the panel's content. -->
  {#if layout.mode === "beside"}
    <div class="yt__glass" style={place(layout.panel)} aria-hidden="true">
      {#if glassDarken > 0}<div class="yt__glass-darken" style:background="rgba(0,0,0,{glassDarken})"></div>{/if}
    </div>
  {/if}

  <header class="yt__top" style={place(layout.header)}>
    <PlayerChrome {panel} onPanel={(next) => (panel = next)} {onHide} {onMinimize} {onLeave} />
  </header>

  <!-- One frame per stay in the mode: a stay the page never saw end (hidden and reopened within one
       state tick) still gets a new frame, whose `ready` is the one the player takes. -->
  {#key stay}
    <PlayerFrame rect={layout.video} session={stay} placeholder={fixture !== null || !framed} />
  {/key}

  <div class="yt__strip" style={place(layout.strip)}>
    <PlayerStrip {title} {detail} {note} {isPlaying} {onPlayPause} {onPrevious} {onNext} />
  </div>

  <section class="yt__panel" class:is-beside={layout.mode === "beside"} style={place(layout.panel)} role="tabpanel">
    {#if panel === "lyrics"}
      <PlayerLyrics {...lyrics} />
    {:else if panel === "queue"}
      <QueuePanel {queue} {current} onOp={onQueue} />
    {:else}
      <SearchPanel session={search} onPlay={onPlayResult} onAdd={onAddResult} />
    {/if}
  </section>
</div>

<style>
  /* The old screens: every surface is the cover's colour. Here the thumbnail's edge tint, top lighter
     and bottom darker, over the panel's dark floor, across the whole window: no grey band anywhere. */
  .yt {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    /* The video never reaches a corner (the pill bar is above it and the strip below:
       `the_video_never_reaches_a_rounded_corner`), so the window keeps its rounded corners. */
    border-radius: var(--panel-radius);
    background-color: #0b0b0f;
    background-image: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--tint-top) 62%, transparent),
      color-mix(in srgb, var(--tint-bottom) 62%, transparent)
    );
    box-shadow: inset 0 0 0 1px var(--surface-border);
  }
  .yt__top,
  .yt__strip,
  .yt__panel,
  .yt__glass,
  .yt__backdrop,
  .yt__band {
    position: absolute;
    box-sizing: border-box;
  }
  /* The old cover column (`.ptc__art`, `object-fit: cover`), blurred: scaled past its box so the
     blur's soft rim falls outside, clipped by the box. */
  .yt__backdrop {
    overflow: hidden;
    pointer-events: none;
  }
  /* Below, the panel's tint continues it: its foot fades into the panel instead of a hard edge. */
  .yt__backdrop.is-below {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 24px), transparent);
  }
  .yt__backdrop-art,
  .yt__backdrop-tint,
  .yt__backdrop-darken {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .yt__backdrop-art {
    object-fit: cover;
    transform: scale(1.2);
  }
  .yt__backdrop-tint {
    background-image: linear-gradient(to bottom, var(--tint-top), var(--tint-bottom));
  }
  /* `.ptc__glass`: the light base under the tint is what makes the column glass and not a grey
     slab; the 1 px highlight on its left edge is the seam. */
  .yt__glass {
    overflow: hidden;
    background-color: rgba(255, 255, 255, 0.34);
    background-image: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--tint-top) 62%, transparent),
      color-mix(in srgb, var(--tint-bottom) 62%, transparent)
    );
  }
  .yt__glass::before {
    content: "";
    position: absolute;
    inset: 0;
    padding: 0 0 0 1px;
    background: linear-gradient(to bottom, rgba(255, 255, 255, 0.28), rgba(255, 255, 255, 0.06), transparent);
    mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    -webkit-mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    mask-composite: exclude;
    -webkit-mask-composite: xor;
    pointer-events: none;
  }
  .yt__glass-darken {
    position: absolute;
    inset: 0;
  }
  .yt__panel {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .yt__panel > :global(*) {
    flex: 1;
    min-height: 0;
  }
</style>
