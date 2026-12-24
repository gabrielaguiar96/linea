<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { EMPTY_COVER } from "../lib/look";
  import StateMessage from "../lib/StateMessage.svelte";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { connectFrame, frameAttributes, type PlayerConfig } from "./frameBridge";
  import { type Rect, VIDEO_RADIUS, videoFits } from "./layout";

  /**
   * The video's place. What plays in it is the YouTube Music page, a webview that Rust puts over this rectangle while
   * it has a frame to show (`player_place`, `linea://video-seen`), and under it is what shows while it has none: the
   * song's cover, or `failure` with its "Try again". With no page (`player_config` gives a frame: the tests of the
   * player before it), it is as follows.
   *
   * The frame that holds the YouTube player, at the video's rectangle and nothing over it. It exists
   * only while the YouTube mode is open: leaving the mode unmounts it, and an unmounted player never
   * plays. The iframe's `src` is set only once the page listens to the player's commands and the
   * video's box is at least 480 × 270 (the page not laid out yet, or the window still growing into
   * the mode, never loads a smaller player); from then on it stays.
   *
   * Its rounded corners and its shadow, as drawn (lote 2, frames 5 and 6), are its ancestors', never
   * anything over it: the box at the rectangle casts the shadow outside itself, and inside it a clip
   * (`clip-path`, applied when the layers are composited, so the iframe's own layer is clipped too, as
   * `.window-shape` clips the window) rounds the player's corners by `VIDEO_RADIUS`. The clip sits inside
   * the shadow's box: a `clip-path` would cut its own element's shadow.
   *
   * `empty` (nothing to play yet, `videoAsked`): the empty cover's note in the video's place, and no iframe:
   * nothing is ever drawn over a player. The first video asked for mounts it, and from then on it stays.
   *
   * `placeholder` (the snapshot rig's `?fixture=`): a block of the same size, no network, showing the
   * current item's thumbnail (`thumbnail`) where the video would be, for the comparison with the design.
   */
  let {
    rect,
    session,
    empty = false,
    placeholder = false,
    thumbnail = null,
    failure = null,
    still = true,
  }: {
    rect: Rect;
    session: number;
    empty?: boolean;
    placeholder?: boolean;
    thumbnail?: string | null;
    failure?: { text: string; retry: string; onRetry: () => void } | null;
    /** The video's place is where it stays; on its way between two forms the picture is there, and no page over it. */
    still?: boolean;
  } = $props();

  const attributes = frameAttributes();
  let iframe = $state<HTMLIFrameElement | null>(null);
  let frameUrl = $state<string | null>(null);
  /** The page plays, not a frame. */
  let paged = $state(false);
  /** The page is over this rectangle now. */
  let seen = $state(false);
  /** Latched: the box reached 480 × 270 once. */
  let fitted = $state(false);
  $effect(() => {
    if (!fitted && videoFits(rect)) fitted = true;
  });
  /** Latched: a video was asked for once in this stay. */
  let asked = $state(false);
  $effect(() => {
    if (!asked && !empty) asked = true;
  });
  const src = $derived(fitted && asked ? frameUrl : null);

  onMount(() => {
    if (placeholder) return;
    let disconnect: (() => void) | null = null;
    let unmounted = false;
    void (async () => {
      const config = await invoke<PlayerConfig | null>("player_config");
      if (config === null) {
        // It may be there before this screen is: what was last said is asked for, once nothing more can be missed.
        let told = false;
        const off = await listen<boolean>("linea://video-seen", ({ payload }) => {
          told = true;
          seen = payload;
        });
        if (unmounted) return off();
        disconnect = off;
        const now = await invoke<boolean>("player_video_seen");
        if (!told) seen = now;
        paged = true;
        return;
      }
      const off = await connectFrame({
        frameOrigin: config.frameOrigin,
        session,
        target: () => iframe?.contentWindow ?? null,
        window,
        invoke,
        listen,
      });
      if (unmounted) return off();
      disconnect = off;
      frameUrl = config.frameUrl;
    })().catch(() => {});
    return () => {
      unmounted = true;
      disconnect?.();
    };
  });
</script>

<!-- The box at the video's rectangle: its shadow, and the clip that rounds what it holds. -->
<div
  class="frame"
  style:left="{rect.x}px"
  style:top="{rect.y}px"
  style:width="{rect.width}px"
  style:height="{rect.height}px"
  style:--video-radius="{VIDEO_RADIUS}px"
>
  <div class="frame__clip">
    {#if empty && !asked}
      <div class="frame__video frame__empty" style:color={EMPTY_COVER.note} style:background={EMPTY_COVER.fill} data-yt-empty data-tauri-drag-region>
        <!-- Decorative: the panel beside it says what to do. -->
        <StrokeIcon name="note" size={Math.round(rect.height / 4)} strokePx={EMPTY_COVER.strokePx} />
      </div>
    {:else if placeholder}
      <div class="frame__video" data-yt-player>
        {#if thumbnail}<img class="frame__thumbnail" src={thumbnail} alt="" />{/if}
      </div>
    {:else if paged}
      <!-- Black only where the video is: a cover of any shape is whole, on the window's own background. -->
      <div class="frame__video" class:frame__cover={!seen || !still} data-yt-place data-tauri-drag-region>
        {#if failure}
          <StateMessage title={failure.text} action={{ label: failure.retry, onClick: failure.onRetry, name: "retryPlayer" }} size="panel" />
        {:else if (!seen || !still) && thumbnail}
          <img class="frame__thumbnail" src={thumbnail} alt="" data-tauri-drag-region />
        {/if}
      </div>
    {:else if src !== null}
      <iframe
        bind:this={iframe}
        class="frame__video"
        data-yt-player
        title="YouTube"
        {src}
        sandbox={attributes.sandbox}
        allow={attributes.allow}
        referrerpolicy={attributes.referrerpolicy}
      ></iframe>
    {:else}
      <div class="frame__video"></div>
    {/if}
  </div>
</div>

<style>
  /* The shadow under the video, measured on the drawings: 25% darker at its bottom edge, gone ~27 px
     below it, faint on its sides. Outside the box only: nothing of it is over the video. */
  .frame {
    position: absolute;
    border-radius: var(--video-radius);
    box-shadow: 0 9px 24px rgba(0, 0, 0, 0.32);
  }
  .frame__clip {
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--video-radius);
    clip-path: inset(0 round var(--video-radius));
  }
  .frame__video {
    display: block;
    width: 100%;
    height: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    background: #000;
  }
  .frame__empty {
    display: grid;
    place-items: center;
  }
  .frame__cover {
    background: rgba(0, 0, 0, 0.22);
  }
  .frame__cover .frame__thumbnail {
    object-fit: contain;
  }
  .frame__thumbnail {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
