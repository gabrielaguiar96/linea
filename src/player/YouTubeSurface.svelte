<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy, untrack } from "svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import Backdrop from "../lib/Backdrop.svelte";
  import type { FormButtons } from "../lib/forms";
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import type { Stage } from "../lib/lineStep";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import { type Stamp, stamped } from "../lib/stamp";
  import type { QueueOp, SearchResult, WirePlayer } from "../lib/state";
  import { type Rect, lyricsAnchor, lyricsAnchorEdge, lyricsText, pillTopOf, playerLayout, videoFits } from "./layout";
  import PlayerChrome, { type PlayerPanel } from "./PlayerChrome.svelte";
  import PlayerFrame from "./PlayerFrame.svelte";
  import PlayerLyrics from "./PlayerLyrics.svelte";
  import PlayerStrip from "./PlayerStrip.svelte";
  import QueuePanel from "./QueuePanel.svelte";
  import { PAGE_FAILURES, UNPLAYABLE_REASONS, openingPanel, queueLead, videoAsked } from "./queue";
  import { createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";

  /**
   * The YouTube mode (spec 5.2, screens 8, 9 and 11): one background for the whole window, the playing
   * video's thumbnail blurred (`Backdrop`, as the other screens wear the cover), with no tinted band and
   * no glass; on it, the 48 px top bar across the window, the video right under it, the info strip right
   * under the video (title, channel or the player's state, transport, display-only progress) and
   * the panel (lyrics, queue, search), each in its own rectangle (`playerLayout`).
   *
   * Nothing sits over the video: no glass, scrim, drag area or control. The rectangles never overlap it,
   * and no element whose box holds it drags the window or filters what is behind it: the bar, the strip
   * and what the video leaves in its column (`layout.bands`) drag. The player's states
   * (loading, failed, the current item marked unplayable) are said in the strip, in the channel's place;
   * the frame stays mounted and visible. The YouTube Music page's failures are said in the video's place, which is
   * empty then, with "Try again" (`onPlay`).
   *
   * Before any video was asked for there is no player to show: its rectangle has the empty cover (`videoAsked`),
   * and with an empty queue the mode opens on the search (`openingPanel`).
   */
  let {
    player,
    windowSize,
    fallbackTitle,
    fallbackDetail,
    lyrics,
    durationMs,
    isPlaying,
    retrying = false,
    fixture = null,
    onQueue,
    onPlayResult,
    onAddResult,
    onPlayPause,
    onPlay,
    onPrevious,
    onNext,
    onRetry,
    forms,
    onHide,
    onMinimize,
  }: {
    player: WirePlayer | null;
    /** The window's size, which this fills: App's, as every surface's. A page never shown yet has none of its own, or
     *  the one before the window's first (App's `openFirst`). */
    windowSize: { width: number; height: number };
    /** The track's title and artist when the queue has none (the state's `nowPlaying`); empty, nothing plays. */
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
      /** The pill over the lyrics (`cuedSyncPill`, App's, drawn by `syncPillKind`), or `null`. */
      pill: { text: string; kind: "working" | "done" | "plain"; label?: string | null; percent?: number | null } | null;
      /** `LyricLines`' `stage`. */
      stage?: Stage;
    };
    /** The track's length, for the strip's progress. */
    durationMs: number;
    /** What the play/pause button shows (`transportPlaying`). */
    isPlaying: boolean;
    /** The lyrics' "Try again" is running (App's, the no-lyrics screen's). */
    retrying?: boolean;
    /** The snapshot rig: the frame is a block with the thumbnail, the panel and the search are given. */
    fixture?: { tab: "lyrics" | "queue" | "search"; query?: string; results?: SearchResult[]; searching?: boolean; error?: "network" | "changed" } | null;
    onQueue: (op: QueueOp) => void;
    onPlayResult: (result: SearchResult) => void;
    /** The ＋: adds the result to the queue; resolves once the queue has it. */
    onAddResult: (result: SearchResult) => Promise<unknown>;
    onPlayPause: () => void;
    /** Play, whatever the button shows: the failed player's "Try again" goes on from the same place. */
    onPlay: () => void;
    onPrevious: () => void;
    onNext: () => void;
    /** The lyrics' "Try again" (`retry_lyrics`, App's `retryNow`). */
    onRetry: () => void;
    /** The window's forms and the choice between the cover and the clip (App's). */
    forms: FormButtons | null;
    onHide: () => void;
    onMinimize: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let panel = $state<PlayerPanel>(fixture?.tab ?? openingPanel(player));
  /** The search of this stay in the mode: here, not in the panel, so a panel switch keeps it. The
   *  rig's search is fixed for the page's life. */
  const search = untrack(() =>
    fixture
      ? createSearchSession(null, { query: fixture.query ?? "", results: fixture.results, searching: fixture.searching, error: fixture.error })
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  const layout = $derived(playerLayout(windowSize.width, windowSize.height));
  /** The stay in the mode (Rust `PlayerState::session`): it keys the frame and is the frame's session. */
  const stay = $derived(player?.session ?? 0);
  const queue = $derived(player?.queue ?? []);
  const current = $derived(player?.current ?? null);
  const currentItem = $derived(current === null ? null : (queue[current] ?? null));
  const title = $derived(currentItem ? (currentItem.title ?? t("youtubeVideo")) : fallbackTitle || t("nothingPlaying"));
  const detail = $derived(currentItem ? (currentItem.channel ?? null) : fallbackDetail || null);
  const status = $derived(player?.status ?? { status: "idle" as const });
  /** Where the YouTube Music page puts the video, while this is on the screen. */
  $effect(() => {
    if (fixture === null) void invoke("player_place", { rect: videoFits(layout.video) ? { ...layout.video } : null }).catch(() => {});
  });
  onDestroy(() => {
    if (fixture === null) void invoke("player_place", { rect: null }).catch(() => {});
  });
  /** The page's failure, said in the video's place. */
  const pageFailure = $derived(status.status === "failed" ? (PAGE_FAILURES[status.reason] ?? null) : null);
  /**
   * What the player says in the channel's place: loading (quietly, as the channel), failed, or why the
   * current item cannot play (both an alert).
   */
  const note = $derived.by((): { text: string; spinner: boolean; alert: boolean } | null => {
    if (status.status === "loading") return { text: t("playerLoading"), spinner: true, alert: false };
    if (pageFailure) return null;
    if (status.status === "failed") return { text: t("playerFailed"), spinner: false, alert: true };
    if (currentItem?.unplayable) return { text: t(UNPLAYABLE_REASONS[currentItem.unplayable]), spinner: false, alert: true };
    return null;
  });

  // The playing video's thumbnail, as a `data:` URL (the page's images are `'self' data:` only), stamped
  // with the thumbnail it came from so a new video never wears the last one's.
  const thumbnailUrl = $derived(currentItem?.thumbnailUrl ?? null);
  let thumbnailLoad = $state<Stamp<string>>(null);
  const thumbnail = $derived(stamped(thumbnailLoad, thumbnailUrl));
  $effect(() => {
    const url = thumbnailUrl;
    if (url === null) return;
    let cancelled = false;
    void artworkDataUrl(url).then((dataUrl) => {
      if (!cancelled && dataUrl !== null) thumbnailLoad = { key: url, value: dataUrl };
    });
    return () => {
      cancelled = true;
    };
  });
  /** The `Backdrop` read this thumbnail (`data-player-tinted` and `data-player-backdrop` say it). */
  let thumbnailRead = $state(false);

  /** The lyrics' type and side padding (`lyricsText`): below, they start where the strip's text does. */
  const text = $derived(lyricsText(layout));
  /** The strip's text and transport where the layout puts them (`layout.text`): on the video's edges, or 16
   *  px from the window's side where the video reaches it; its line starts `layout.stripGap` under the video. */
  const stripPad = $derived({
    left: layout.text.left - layout.strip.x,
    right: layout.strip.x + layout.strip.width - layout.text.right,
  });

  const place = (r: Rect) => `left:${r.x}px;top:${r.y}px;width:${r.width}px;height:${r.height}px`;
</script>

<!-- `data-player-size` is the size the layout was computed from: the e2e reads a layout once it says the size the
     window was given. -->
<div
  class="yt window-shape"
  data-player-layout={layout.mode}
  data-player-size="{windowSize.width}x{windowSize.height}"
  data-player-status={status.status}
  data-player-reason={status.status === "failed" ? status.reason : undefined}
  data-player-tinted={String(thumbnailRead)}
  data-player-backdrop={String(thumbnailRead)}
>
  <!-- The window's one background, behind everything (it comes first and takes no pointer). -->
  <Backdrop src={thumbnail} aspect="16:9" bind:cellsRead={thumbnailRead} />
  <!-- The space the 16:9 video leaves in its column drags the window, as the bar and the strip do: each
       is its own empty box, clear of the video and of every control (`layout.bands`). -->
  {#each layout.bands as band, index (index)}
    <div class="yt__band" style={place(band)} data-player-band data-tauri-drag-region></div>
  {/each}

  <header class="yt__top" style={place(layout.header)}>
    <PlayerChrome {panel} onPanel={(next) => (panel = next)} {onHide} {onMinimize} {forms} />
  </header>

  <!-- One frame per stay in the mode: a stay the page never saw end (hidden and reopened within one
       state tick) still gets a new frame, whose `ready` is the one the player takes. -->
  {#key stay}
    <PlayerFrame rect={layout.video} session={stay} empty={!videoAsked(player)} placeholder={fixture !== null} {thumbnail} failure={pageFailure && { text: t(pageFailure), retry: t("retry"), onRetry: onPlay }} />
  {/key}

  <div class="yt__strip" style={place(layout.strip)} style:padding="{layout.stripGap}px {stripPad.right}px 0 {stripPad.left}px">
    <PlayerStrip {title} {detail} {note} {isPlaying} positionMs={lyrics.positionMs} {durationMs} shape={layout.stripShape} scale={layout.scale} {onPlayPause} {onPrevious} {onNext} />
  </div>

  <section class="yt__panel" class:is-beside={layout.mode === "beside"} style={place(layout.panel)} role="tabpanel">
    {#if panel === "lyrics"}
      <PlayerLyrics {...lyrics} fontPx={text.fontPx} padX={text.padX} anchor={lyricsAnchor(layout)} anchorEdge={lyricsAnchorEdge(layout)} pillTop={pillTopOf(layout)} {retrying} {queue} {current} lead={queueLead(layout.mode, layout.panel.height)} {onQueue} {onRetry} />
    {:else if panel === "queue"}
      <QueuePanel {queue} {current} lead={queueLead(layout.mode, layout.panel.height)} onOp={onQueue} />
    {:else}
      <SearchPanel session={search} onPlay={onPlayResult} onAdd={onAddResult} under={layout.mode === "below" ? "strip" : "bar"} />
    {/if}
  </section>
</div>

<style>
  .yt {
    position: relative;
    width: 100%;
    height: 100%;
    /* The rounded edge, its own layer and its clip: `.window-shape` (tokens.css). The video never
       reaches a corner (the bar is above it and the strip below:
       `the_video_never_reaches_a_rounded_corner`), so the window keeps its rounded corners. No rim, as
       drawn. */
  }
  .yt__top,
  .yt__strip,
  .yt__panel,
  .yt__band {
    position: absolute;
    box-sizing: border-box;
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
