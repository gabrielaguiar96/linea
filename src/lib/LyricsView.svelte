<script lang="ts">
  import type { ViewState } from "./state";

  let { view }: { view: ViewState } = $props();
</script>

<!-- DOM contract used by the e2e (tests/e2e): data-lyrics-state, data-line-index, data-active. -->
<section class="lyrics" data-lyrics-state={view.status}>
  {#if view.title}
    <header>
      <strong>{view.title}</strong>
      <span>{view.artist}</span>
    </header>
  {/if}

  {#if view.status === "found"}
    <ol>
      {#each view.lines as line, index (line.id)}
        <li data-line-index={index} data-active={index === view.activeIndex ? "true" : "false"}>{line.text}</li>
      {/each}
    </ol>
  {:else if view.status === "loading"}
    <p class="hint">…</p>
  {:else if view.status === "not-found"}
    <p class="hint">No lyrics found.</p>
  {:else if view.status === "retrying"}
    <p class="hint">Lyrics sources unreachable. Trying again…</p>
  {/if}
</section>

<style>
  .lyrics {
    font-family: system-ui, sans-serif;
    padding: 16px;
    color: #eee;
  }
  header {
    display: flex;
    flex-direction: column;
    margin-bottom: 12px;
    opacity: 0.8;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    padding: 4px 0;
    opacity: 0.45;
  }
  li[data-active="true"] {
    opacity: 1;
    font-weight: 600;
  }
  .hint {
    opacity: 0.6;
  }
</style>
