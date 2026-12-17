<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/SearchBody.svelte (a variante de coluna, `InPlayerSearchColumn`: o campo-pílula de vidro no topo e a lista de cartões; a lupa é o botão de buscar e o ✕ da pílula limpa o campo; sem véu, título clássico, pôster de retomada, álbum nem seleção por teclado; a busca roda no Enter ou na lupa, nunca a cada tecla) -->
<script lang="ts">
  import { untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { type StringKey, t } from "../lib/i18n";
  import type { SearchResult } from "../lib/state";
  import type { SearchSession, SearchView } from "./search";
  import { searchFieldRow } from "./searchFit";
  import SearchResultRow from "./SearchResultRow.svelte";

  /**
   * The YouTube search, in the panel: the old in-player search column. It runs on Enter or the
   * magnifier, never on every key. It searches YouTube Music, always (`music.rs`), and its error is
   * the code the command gives (`network | changed`), shown as it is. Where no queue is shown (the
   * regular window), `onAdd` is absent and the cards have no ＋.
   */
  let {
    session,
    onPlay,
    onAdd,
  }: {
    /** The surface's search: it outlives this panel, so switching panels keeps the query and the results. */
    session: SearchSession;
    onPlay: (result: SearchResult) => void;
    onAdd?: (result: SearchResult) => void;
  } = $props();

  let view = $state<SearchView>(untrack(() => session.get()));
  $effect(() => session.subscribe((next) => (view = next)));
  const results = $derived(view.results);
  let panelHeight = $state(0);
  /** The old spacing, or the compact one where it would clip the first card (`searchFit.ts`). */
  const row = $derived(searchFieldRow(panelHeight));

  const ERRORS: Record<string, StringKey> = {
    network: "searchNetwork",
    changed: "searchChanged",
  };
</script>

<div class="search" bind:clientHeight={panelHeight}>
  <form
    class="field-row"
    style:padding="{row.top}px 12px {row.below}px"
    onsubmit={(event) => {
      event.preventDefault();
      void session.run();
    }}
  >
    <!-- `resumeGlassBackground(Capsule, darkPlate: true)`: a black plate under the glass, so white
         text stays legible on a light tint. -->
    <div class="field" style:height="{row.height}px">
      <button class="field__icon" type="submit" aria-label={t("searchButton")} title={t("searchButton")} data-action="search">
        <Icon name="search" size={14} />
      </button>
      <input
        class="field__input"
        type="text"
        enterkeyhint="search"
        placeholder={t("searchPlaceholder")}
        aria-label={t("searchPlaceholder")}
        value={view.query}
        oninput={(event) => session.setQuery(event.currentTarget.value)}
        data-search-input
      />
      {#if view.query !== ""}
        <span class="field__divider"></span>
        <button class="field__close" type="button" aria-label={t("clearSearch")} title={t("clearSearch")} data-action="clearSearch" onclick={() => session.setQuery("")}>
          <Icon name="close" size={11} />
        </button>
      {/if}
    </div>
  </form>

  <div class="results" style:padding-bottom="{row.bottom}px">
    {#if view.searching}
      <div class="searching">
        <svg class="spinner" viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
          <circle cx="12" cy="12" r="10.9" pathLength="100" stroke-dasharray="70 30" stroke-dashoffset="-8" transform="rotate(-90 12 12)" />
        </svg>
        <p class="searching__label">{t("searching")}</p>
      </div>
    {:else if view.error !== null}
      <p class="hint hint--error" data-search-error={view.error} role="alert">{t(ERRORS[view.error] ?? "searchNetwork")}</p>
    {:else if results !== null && results.length === 0}
      <p class="hint">{t("searchNothing")}</p>
    {:else if results !== null}
      <ol class="list">
        {#each results as result, index (`${index}:${result.videoId}`)}
          <li data-result-index={index}>
            <SearchResultRow {result} onPlay={() => onPlay(result)} onAdd={onAdd ? () => onAdd(result) : undefined} />
          </li>
        {/each}
      </ol>
    {/if}
  </div>
</div>

<style>
  .search {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  /* `InPlayerSearchColumn`: 12 at the sides; 12 above (16 in the old column, which had no bar over it
     in the beside layout; here the pill bar or the strip is the neighbour) and 10 below the field.
     The vertical numbers come from `searchFieldRow` (compact in the short panels below the video). */
  .field-row {
    flex: none;
    margin: 0;
    padding: 12px 12px 10px;
  }

  .field {
    display: flex;
    align-items: center;
    width: 100%;
    height: 44px;
    box-sizing: border-box;
    border: 0.5px solid rgba(255, 255, 255, 0.22);
    border-radius: 999px;
    background:
      linear-gradient(rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.1)),
      rgba(0, 0, 0, 0.42);
    backdrop-filter: blur(20px) saturate(130%);
    -webkit-backdrop-filter: blur(20px) saturate(130%);
  }

  .field__icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: min(36px, 100%);
    margin-left: 6px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.7);
    background: none;
    cursor: pointer;
  }
  .field__icon:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.08);
  }

  .field__input {
    flex: 1;
    min-width: 0;
    padding: 0 10px 0 4px;
    border: 0;
    outline: none;
    /* `input` does not inherit the font: without this the field types in Arial. */
    font-family: inherit;
    font-size: 15px;
    font-weight: 500;
    color: #fff;
    background: none;
  }
  .field__input::placeholder {
    color: rgba(255, 255, 255, 0.5);
  }

  .field__divider {
    flex: none;
    width: 1px;
    height: 18px;
    margin-right: 4px;
    background: rgba(255, 255, 255, 0.18);
  }

  /* ✕ of 11 in a 36 × 36 target, inside the same capsule. */
  .field__close {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: min(36px, 100%);
    margin-right: 4px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.78);
    background: none;
    cursor: pointer;
  }

  /* `SearchResultsList`: 10 at the sides (the old column), 14 below (or 4, compact). */
  .results {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 0 10px 14px;
  }

  /* `LazyVStack(spacing: 8)` + `.padding(.horizontal, 4)`. */
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    margin: 0;
    padding: 0 4px;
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

  .hint {
    display: grid;
    flex: 1;
    place-items: center;
    margin: 0;
    padding: 0 16px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.7);
    text-align: center;
  }
  .hint--error {
    color: #f0a35b;
  }

  .searching {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    pointer-events: none;
  }
  .searching__label {
    margin: 0;
    font-size: 13px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.72);
  }
  .spinner {
    display: block;
    fill: none;
    stroke: rgba(255, 255, 255, 0.92);
    stroke-width: 2.2;
    stroke-linecap: round;
    animation: spin 0.85s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>
