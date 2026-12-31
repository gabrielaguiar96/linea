<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import StateMessage from "../lib/StateMessage.svelte";
  import type { Rect } from "./layout";

  /**
   * The video's place. What plays in it is the YouTube Music page, a webview that Rust puts at this rectangle while
   * it has a picture to show (`player_place`, `linea://video-seen`): over it, or under it where Linea has controls over the clip, and
   * then the screen opens this place (`through.svelte.ts`). Here is what shows while it has none: the
   * clip's still, or the song's cover, or `failure` with its "Try again". The picture stays there under the page: as that one
   * leaves, a frame or two before anyone here is told, there is no black.
   *
   * Its rounded corners and its shadow, as drawn (lote 2, frames 5 and 6), are its place's, none where it reaches the window's
   * edges: the box at the rectangle casts the shadow outside itself, and inside it a clip rounds what it holds. The clip sits inside the shadow's box:
   * a `clip-path` would cut its own element's shadow.
   *
   * `placeholder` (the snapshot rig's `?fixture=`): no page, and the current item's picture (`thumbnail`) where the
   * video would be, for the comparison with the design.
   */
  let {
    rect,
    radius,
    shadow,
    placeholder = false,
    thumbnail = null,
    fills = false,
    failure = null,
    still = true,
  }: {
    rect: Rect;
    radius: number;
    /** The CSS of its shadow, or none. */
    shadow: string | undefined;
    placeholder?: boolean;
    thumbnail?: string | null;
    /** It is the video's own still, which is the place's whole picture also on the way there; a cover is whole in it. */
    fills?: boolean;
    failure?: { text: string; retry: string; onRetry: () => void } | null;
    /** The video's place is where it stays; on its way between two forms the picture is there, and no page over it. */
    still?: boolean;
  } = $props();

  /** The page is at this rectangle now, over it or under it. */
  let seen = $state(false);
  /** The video, or the picture that stands for it in the rig, fills the place. */
  const filled = $derived(placeholder ? failure === null : seen && still);

  onMount(() => {
    if (placeholder) return;
    let off: (() => void) | null = null;
    let unmounted = false;
    void (async () => {
      // It may be there before this screen is: what was last said is asked for, once nothing more can be missed.
      let told = false;
      const stop = await listen<boolean>("linea://video-seen", ({ payload }) => {
        told = true;
        seen = payload;
      });
      if (unmounted) return stop();
      off = stop;
      const now = await invoke<boolean>("player_video_seen");
      if (!told) seen = now;
    })().catch(() => {});
    return () => {
      unmounted = true;
      off?.();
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
  style:border-radius="{radius}px"
  style:box-shadow={shadow}
>
  <!-- Its own, and not one the two inherit: on the way it is another at each frame. -->
  <div class="frame__clip" style:border-radius="{radius}px" style:clip-path="inset(0 round {radius}px)">
    <!-- Black only where the video is: a cover of any shape is whole, on the window's own background. -->
    <div class="frame__video" class:frame__cover={!filled} data-yt-place data-filled={filled ? "" : undefined} data-tauri-drag-region>
      {#if failure}
        <StateMessage title={failure.text} action={{ label: failure.retry, onClick: failure.onRetry, name: "retryPlayer" }} size="panel" />
      {:else if thumbnail}
        <img class="frame__thumbnail" class:is-whole={!fills && !filled} src={thumbnail} alt="" data-tauri-drag-region />
      {/if}
    </div>
  </div>
</div>

<style>
  /* The shadow under the video (`CLIP_SHADOW`), measured on the drawings: 25% darker at its bottom edge, gone ~27 px
     below it, faint on its sides. Outside the box only: nothing of it is over the video. */
  .frame {
    position: absolute;
  }
  .frame__clip {
    width: 100%;
    height: 100%;
    overflow: hidden;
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
  .frame__cover {
    background: rgba(0, 0, 0, 0.22);
  }
  .frame__thumbnail {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .frame__thumbnail.is-whole {
    object-fit: contain;
  }
</style>
