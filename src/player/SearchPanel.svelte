<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/SearchBody.svelte (a variante de coluna, `InPlayerSearchColumn`: o campo no topo e a lista; o campo é um retângulo de 36 px de cantos de 10 e fundo branco 12%, a lista são linhas soltas sem cartão; a lupa é o botão de buscar e o ✕ do campo limpa o campo; sem véu, título clássico, pôster de retomada, álbum nem seleção por teclado; a busca roda no Enter ou na lupa, nunca a cada tecla) -->
<script lang="ts">
  import { untrack } from "svelte";
  import { FIELD } from "../home/home";
  import { t } from "../lib/i18n";
  import { SEARCH, TOP_BAR } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import type { SearchResult } from "../lib/state";
  import type { SearchSession, SearchView } from "./search";
  import { type SearchUnder, searchFieldRow } from "./searchFit";
  import SearchResults from "./SearchResults.svelte";

  /**
   * The YouTube search, in the panel: the old in-player search column. It runs on Enter or the
   * magnifier, never on every key. It searches YouTube Music, always (`music.rs`), and its error is
   * the code the command gives (`network | changed`), shown as it is. The results are loose rows in the
   * order YouTube Music gives them, with no sections, each with its ＋ (`onAdd`) in both windows: the
   * regular window's adds to the queue the YouTube mode shows (spec 5.2, item 10).
   */
  let {
    session,
    onPlay,
    onAdd,
    under = "bar",
  }: {
    /** The surface's search: it outlives this panel, so switching panels keeps the query and the results. */
    session: SearchSession;
    onPlay: (result: SearchResult) => void;
    /** Adds the result to the queue; resolves once the queue has it (the ＋ then shows ✓). */
    onAdd?: (result: SearchResult) => Promise<unknown>;
    /** What the panel starts under: the top bar (the regular window, beside the video) or the strip (below it). */
    under?: SearchUnder;
  } = $props();

  let view = $state<SearchView>(untrack(() => session.get()));
  $effect(() => session.subscribe((next) => (view = next)));
  let panelHeight = $state(0);
  let panelWidth = $state(0);
  /** Beside the smallest video the whole of it would be cut, as in Home's own field (`FIELD.short`). */
  const placeholder = $derived(t(panelWidth > 0 && panelWidth - 2 * SEARCH.fieldInsetX < FIELD.short ? "searchButton" : "searchPlaceholder"));
  /** The field row for what the panel is under, or the compact one where it would clip the first card (`searchFit.ts`). */
  const row = $derived(searchFieldRow(panelHeight, under));
</script>

<div class="search" bind:clientHeight={panelHeight} bind:clientWidth={panelWidth}>
  <form
    class="field-row"
    style:padding="{row.top}px {SEARCH.fieldInsetX}px {row.below}px"
    onsubmit={(event) => {
      event.preventDefault();
      void session.run();
    }}
  >
    <div class="field" data-field style:height="{row.height}px" style:border-radius="{SEARCH.fieldRadius}px" style:background={SEARCH.fieldFill}>
      <button class="field__icon" type="submit" style:color={TOP_BAR.color} aria-label={t("searchButton")} title={t("searchButton")} data-action="search">
        <StrokeIcon name="search" size={14} contrast="control" />
      </button>
      <input
        class="field__input"
        type="text"
        enterkeyhint="search"
        {placeholder}
        aria-label={t("searchPlaceholder")}
        value={view.query}
        oninput={(event) => session.setQuery(event.currentTarget.value)}
        data-contrast="meta"
        data-search-input
      />
      {#if view.query !== ""}
        <button class="field__close" type="button" style:color={TOP_BAR.color} aria-label={t("clearSearch")} title={t("clearSearch")} data-action="clearSearch" onclick={() => session.setQuery("")}>
          <StrokeIcon name="close" size={12} contrast="control" />
        </button>
      {/if}
    </div>
  </form>

  <div class="results" style:padding-bottom="{row.bottom}px">
    <SearchResults {view} onRetry={() => void session.retry()} {onPlay} {onAdd} />
  </div>
</div>

<style>
  .search {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  /* `SEARCH.fieldInsetX` at the sides; above and below the field, `searchFieldRow`'s numbers (4 under the
     top bar, 12 under the strip; compact in the short panels). */
  .field-row {
    flex: none;
    margin: 0;
    padding: 12px 16px 10px;
  }

  /* No border, no glass: the fill is white 12% (`SEARCH.fieldFill`). */
  .field {
    display: flex;
    align-items: center;
    width: 100%;
    box-sizing: border-box;
  }

  .field__icon,
  .field__close {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background: none;
    cursor: pointer;
  }

  .field__input {
    flex: 1;
    min-width: 0;
    padding: 0 8px 0 0;
    border: 0;
    /* `input` does not inherit the font: without this the field types in Arial. */
    font-family: inherit;
    font-size: 14px;
    font-weight: 500;
    color: #fff;
    background: none;
  }
  .field__input::placeholder {
    color: rgba(255, 255, 255, 0.6);
  }

  /* The rows start 12 in, 4 outside the field's edges, each with its own 10 inside (the thumbnails 22 in); in two columns
     the thumbnails start at the field's own edge (`LIST.sideBesideX`). */
  .results {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 0 var(--list-side, 12px) 14px;
  }
</style>
