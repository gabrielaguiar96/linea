<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { connectFrame, frameAttributes, type PlayerConfig } from "./frameBridge";
  import { type Rect, videoFits } from "./layout";

  /**
   * The frame that holds the YouTube player, at the video's rectangle and nothing over it. It exists
   * only while the YouTube mode is open: leaving the mode unmounts it, and an unmounted player never
   * plays. The iframe's `src` is set only once the page listens to the player's commands and the
   * video's box is at least 480 × 270 (the page not laid out yet, or the window still growing into
   * the mode, never loads a smaller player); from then on it stays.
   *
   * `placeholder` (the snapshot rig's `?fixture=`): a block of the same size, no network, showing the
   * current item's thumbnail (`thumbnail`) where the video would be, for the comparison with the design.
   */
  let {
    rect,
    session,
    placeholder = false,
    thumbnail = null,
  }: { rect: Rect; session: number; placeholder?: boolean; thumbnail?: string | null } = $props();

  const attributes = frameAttributes();
  let iframe = $state<HTMLIFrameElement | null>(null);
  let frameUrl = $state<string | null>(null);
  /** Latched: the box reached 480 × 270 once. */
  let fitted = $state(false);
  $effect(() => {
    if (!fitted && videoFits(rect)) fitted = true;
  });
  const src = $derived(fitted ? frameUrl : null);

  onMount(() => {
    if (placeholder) return;
    let disconnect: (() => void) | null = null;
    let unmounted = false;
    void (async () => {
      const config = await invoke<PlayerConfig>("player_config");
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

{#if placeholder}
  <div
    class="frame"
    data-yt-player
    style:left="{rect.x}px"
    style:top="{rect.y}px"
    style:width="{rect.width}px"
    style:height="{rect.height}px"
  >
    {#if thumbnail}<img class="frame__thumbnail" src={thumbnail} alt="" />{/if}
  </div>
{:else if src !== null}
  <iframe
    bind:this={iframe}
    class="frame"
    data-yt-player
    title="YouTube"
    {src}
    sandbox={attributes.sandbox}
    allow={attributes.allow}
    referrerpolicy={attributes.referrerpolicy}
    style:left="{rect.x}px"
    style:top="{rect.y}px"
    style:width="{rect.width}px"
    style:height="{rect.height}px"
  ></iframe>
{:else}
  <div
    class="frame"
    style:left="{rect.x}px"
    style:top="{rect.y}px"
    style:width="{rect.width}px"
    style:height="{rect.height}px"
  ></div>
{/if}

<style>
  .frame {
    position: absolute;
    display: block;
    margin: 0;
    padding: 0;
    border: 0;
    background: #000;
  }
  .frame__thumbnail {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
