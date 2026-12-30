<script lang="ts">
  import { t } from "../lib/i18n";
  import StateMessage from "../lib/StateMessage.svelte";
  import type { SearchResult } from "../lib/state";
  import { listFade } from "./listFade";
  import type { SearchView } from "./search";
  import SearchResultRow from "./SearchResultRow.svelte";

  /** What a search found, or what it is at: the panel's (`SearchPanel`) and the Home's (`src/home/Home.svelte`), in a flex column. */
  let {
    view,
    onRetry,
    onPlay,
    onAdd,
  }: { view: SearchView; /** The search that failed, again. */ onRetry: () => void; onPlay: (result: SearchResult) => void; onAdd?: (result: SearchResult) => Promise<unknown> } = $props();

  const nothing = $derived(!view.searching && view.error === null && view.results?.length === 0);
</script>

<!-- There before its words are: a screen reader tells what comes into it, and not what comes with it. -->
<div class="state" class:is-silent={!view.searching && !nothing} role="status">
  {#if view.searching}
    <StateMessage size="panel" spinner title={t("searching")} />
  {:else if nothing}
    <StateMessage size="panel" title={t("searchNothing")} />
  {/if}
</div>
{#if !view.searching && view.error !== null}
  <div class="state" data-search-error={view.error} role="alert">
    <!-- One that another Linea is needed for has nothing to try again. -->
    {#if view.error === "changed"}
      <StateMessage size="panel" title={t("searchChanged")} />
    {:else}
      <StateMessage size="panel" title={t("ytmusicOffline")} action={{ label: t("retry"), onClick: onRetry, name: "retrySearch" }} />
    {/if}
  </div>
{:else if !view.searching && view.results !== null && !nothing}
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
  .is-silent {
    flex: none;
  }
</style>
