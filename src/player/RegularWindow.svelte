<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { type Snippet, untrack } from "svelte";
  import { TOP_BAR } from "../lib/look";
  import type { SearchResult, WirePlayer } from "../lib/state";
  import PlayerChrome, { type PlayerPanel, REGULAR_GROUPS } from "./PlayerChrome.svelte";
  import { type SearchView, createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";

  /**
   * The regular window's bar and its one panel: the 48 px top bar (`PlayerChrome`: ✕, –, "dock" and
   * 🔍) across the window, and the YouTube Music search in the lyrics' place while 🔍 is lit. Its search
   * outlives closing the panel, like the YouTube mode's.
   *
   * Where the panel goes is one rule: over the lyrics, in their own rectangle (`content` gets it and
   * hands it to `PlayingTwoCol`); on the idle screen, under the bar, in place of the idle text, which
   * is not drawn while the panel is open (`idle`).
   *
   * A result chosen here plays at once (`player_choose`: Rust pauses the system player, opens the
   * YouTube mode and plays it). Its ＋ (`onAddResult`, App's one `player_add`) appends it to Linea's queue
   * and nothing else: the mode stays closed and nothing plays; the person finds it under "Up next" when
   * the YouTube mode opens. The ＋ shows ✓ once the queue has it, as in the YouTube mode (spec 5.2, item 10
   * and lote 2, frame 7 draw it in both; this replaces review M6's "no ＋ here", 2026-12-15).
   */
  let {
    initial,
    offline,
    width,
    idle,
    onDock,
    onHide,
    onMinimize,
    onAddResult,
    content,
  }: {
    /** The snapshot rig's search, open and with its results; `null` opens on the lyrics. */
    initial: Partial<SearchView> | null;
    /** The snapshot rig: nothing is invoked and the search never runs. */
    offline: boolean;
    /** The bar's width: the window's. */
    width: number;
    idle: boolean;
    onDock?: () => void;
    onHide: () => void;
    onMinimize: () => void;
    /** The ＋: adds the result to the queue without opening the YouTube mode; resolves once the queue has it. */
    onAddResult: (result: SearchResult) => Promise<unknown>;
    /** The window's surface, given the panel to show in the lyrics' place (`undefined`: the lyrics). */
    content: Snippet<[Snippet | undefined]>;
  } = $props();

  let panel = $state<PlayerPanel>(untrack(() => (initial ? "search" : "lyrics")));
  const search = untrack(() =>
    offline
      ? createSearchSession(null, initial)
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  function choose(result: SearchResult) {
    panel = "lyrics";
    if (!offline) void invoke<WirePlayer>("player_choose", { result }).catch(() => {});
  }
</script>

{#if idle && panel !== "lyrics"}
  <div class="panel" style:top="{TOP_BAR.height}px" data-regular-panel>{@render body()}</div>
{:else}
  {@render content(panel === "lyrics" ? undefined : body)}
{/if}
<!-- Across the window, above the lyrics, whose rectangle starts under it (`columnLayout`). -->
<div class="chrome" style:width="{width}px" style:height="{TOP_BAR.height}px" data-regular-chrome>
  <PlayerChrome {panel} groups={REGULAR_GROUPS} onPanel={(next) => (panel = panel === next ? "lyrics" : next)} {onHide} {onMinimize} {onDock} />
</div>

{#snippet body()}
  <SearchPanel session={search} onPlay={choose} onAdd={onAddResult} />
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
