<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import LyricsView from "./lib/LyricsView.svelte";
  import { applyState, initialView, type WireState } from "./lib/state";

  let view = $state(initialView);

  onMount(() => {
    invoke<WireState>("get_state").then((state) => (view = applyState(view, state)));
    const unlisten = listen<WireState>("linea://state", (event) => (view = applyState(view, event.payload)));
    return () => {
      unlisten.then((stop) => stop());
    };
  });
</script>

<main id="linea">
  <LyricsView {view} />
</main>

<style>
  :global(body) {
    margin: 0;
    background: #111;
  }
</style>
