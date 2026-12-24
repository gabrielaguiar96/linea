<script lang="ts">
  import { type StringKey, t } from "../lib/i18n";
  import StateMessage from "../lib/StateMessage.svelte";
  import type { SearchResult } from "../lib/state";
  import { listFade } from "./listFade";
  import type { SearchView } from "./search";
  import SearchResultRow from "./SearchResultRow.svelte";

  /** What a search found, or what it is at: the panel's (`SearchPanel`) and the Home's (`src/home/Home.svelte`), in a flex column. */
  let { view, onPlay, onAdd }: { view: SearchView; onPlay: (result: SearchResult) => void; onAdd?: (result: SearchResult) => Promise<unknown> } = $props();

  const ERRORS: Record<string, StringKey> = {
    network: "searchNetwork",
    changed: "searchChanged",
  };
</script>

{#if view.searching}
  <StateMessage size="panel" spinner title={t("searching")} />
{:else if view.error !== null}
  <div class="state" data-search-error={view.error} role="alert">
    <StateMessage size="panel" title={t(ERRORS[view.error] ?? "searchNetwork")} />
  </div>
{:else if view.results !== null && view.results.length === 0}
  <StateMessage size="panel" title={t("searchNothing")} />
{:else if view.results !== null}
  <ol class="list" use:listFade>
    {#each view.results as result, index (`${index}:${result.videoId}`)}
      <li data-result-index={index}>
        <SearchResultRow {result} onPlay={() => onPlay(result)} onAdd={onAdd ? () => onAdd(result) : undefined} />
      </li>
    {/each}
  </ol>
{/if}

<style>
  /* The rows abut: their own 8 px above and below make the drawn 16 between thumbnails. */
  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    scrollbar-width: none;
  }
  .list::-webkit-scrollbar {
    display: none;
  }
  .list > li {
    display: flex;
    flex-direction: column;
    flex: none;
  }

  .state {
    flex: 1;
    min-height: 0;
  }
</style>
