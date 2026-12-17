<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { type Snippet, untrack } from "svelte";
  import { CHROME_ROW_HEIGHT } from "../lib/design";
  import type { SearchResult, WirePlayer } from "../lib/state";
  import PlayerChrome, { type PlayerPanel, REGULAR_GROUPS } from "./PlayerChrome.svelte";
  import { createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";

  /**
   * The regular window's bar and its one panel: the old bar (`PlayerChrome`: ✕, —, the "dock"
   * bubble and 🔍) over the cover column, and the YouTube Music search in the lyrics' place while
   * 🔍 is lit. Its search outlives closing the panel, like the YouTube mode's.
   *
   * Where the panel goes is one rule: over the lyrics, in their own rectangle (`content` gets it and
   * hands it to `PlayingTwoCol`); on the idle screen, under the bar, in place of the idle text, which
   * is not drawn while the panel is open (`idle`).
   *
   * A result chosen here plays at once (`player_choose`: Rust pauses the system player, opens the
   * YouTube mode and plays it). The cards have no ＋ here: this window shows no queue, so adding to
   * one would be an action with nothing to see (owner's decision for review M6, 2026-12-15).
   */
  let {
    initial,
    offline,
    width,
    idle,
    onDock,
    onHide,
    onMinimize,
    content,
  }: {
    /** The snapshot rig's search, open and with its results; `null` opens on the lyrics. */
    initial: { query?: string; results?: SearchResult[] } | null;
    /** The snapshot rig: nothing is invoked and the search never runs. */
    offline: boolean;
    /** The bar's width: the cover column's. */
    width: number;
    idle: boolean;
    onDock?: () => void;
    onHide: () => void;
    onMinimize: () => void;
    /** The window's surface, given the panel to show in the lyrics' place (`undefined`: the lyrics). */
    content: Snippet<[Snippet | undefined]>;
  } = $props();

  let panel = $state<PlayerPanel>(untrack(() => (initial ? "search" : "lyrics")));
  const search = untrack(() =>
    offline
      ? createSearchSession(null, { query: initial?.query ?? "", results: initial?.results ?? [] })
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  function choose(result: SearchResult) {
    panel = "lyrics";
    if (!offline) void invoke<WirePlayer>("player_choose", { result }).catch(() => {});
  }
</script>

{#if idle && panel !== "lyrics"}
  <div class="panel" style:top="{CHROME_ROW_HEIGHT}px" data-regular-panel>{@render body()}</div>
{:else}
  {@render content(panel === "lyrics" ? undefined : body)}
{/if}
<!-- Over the cover column (all of a one-column window): never over the lyrics, whose rectangle starts
     under it in one column (`lyricsRect`) and in the glass column in two. -->
<div class="chrome" style:width="{width}px" style:height="{CHROME_ROW_HEIGHT}px" data-regular-chrome>
  <PlayerChrome {panel} groups={REGULAR_GROUPS} onPanel={(next) => (panel = panel === next ? "lyrics" : next)} {onHide} {onMinimize} {onDock} />
</div>

{#snippet body()}
  <SearchPanel session={search} onPlay={choose} />
{/snippet}

<style>
  .chrome {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 20;
  }
  .panel {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    flex-direction: column;
  }
  .panel > :global(*) {
    flex: 1;
    min-height: 0;
  }
</style>
