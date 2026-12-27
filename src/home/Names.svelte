<script lang="ts">
  import type { Words } from "./words";

  /** The names of a card (`wordsIn`): each line as it was measured, which the page does not break again, or one name over two. */
  let { words }: { words: Words } = $props();
</script>

{#if words.nameLines > words.names.length}
  <span class="broken" dir="auto" style:-webkit-line-clamp={words.nameLines}>{words.names[0]}</span>
{:else}
  {#each words.names as line, at (at)}<span class="line" dir="auto">{line}</span>{/each}
{/if}

<style>
  /* Each in its own script's direction, for its commas, and all from the cover's left. */
  span {
    text-align: left;
  }
  .broken {
    display: -webkit-box;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
  }
  .line {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
