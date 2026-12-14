<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { connectFrame, frameAttributes, type PlayerConfig } from "./frameBridge";
  import type { Rect } from "./layout";

  /**
   * The frame that holds the YouTube player, at the video's rectangle and nothing over it. It exists
   * only while the YouTube mode is open: leaving the mode unmounts it, and an unmounted player never
   * plays. The iframe's `src` is set only once the page listens to the player's commands.
   *
   * `placeholder` (the snapshot rig's `?fixture=`): an empty block of the same size, no network.
   */
  let { rect, placeholder = false }: { rect: Rect; placeholder?: boolean } = $props();

  const attributes = frameAttributes();
  let iframe = $state<HTMLIFrameElement | null>(null);
  let src = $state<string | null>(null);

  onMount(() => {
    if (placeholder) return;
    let disconnect: (() => void) | null = null;
    let unmounted = false;
    void (async () => {
      const config = await invoke<PlayerConfig>("player_config");
      const off = await connectFrame({
        frameOrigin: config.frameOrigin,
        target: () => iframe?.contentWindow ?? null,
        window,
        invoke,
        listen,
      });
      if (unmounted) return off();
      disconnect = off;
      src = config.frameUrl;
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
  ></div>
{:else if src !== null}
  <iframe
    bind:this={iframe}
    class="frame"
    data-yt-player
    title="YouTube"
    {src}
    sandbox={attributes.sandbox}
    allow={attributes.allow}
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
</style>
