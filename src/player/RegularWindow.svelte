<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { type Snippet, untrack } from "svelte";
  import { TOP_BAR } from "../lib/look";
  import type { FormButtons } from "../lib/forms";
  import type { QueueItem, QueueOp, SearchResult, WirePlayer } from "../lib/state";
  import PlayerChrome, { type PlayerPanel, REGULAR_GROUPS } from "./PlayerChrome.svelte";
  import QueuePanel from "./QueuePanel.svelte";
  import { type SearchView, createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";
  import { SEARCH_FIELD } from "./searchFit";

  /**
   * The regular window's bar and its panels: the 48 px top bar (`PlayerChrome`: ✕, –, the window's forms, ≡ and 🔍)
   * across the window, and in the lyrics' place Linea's queue while ≡ is lit, or the YouTube Music search
   * while 🔍 is. Its search outlives closing the panel, like the YouTube mode's.
   *
   * Where the panel goes is one rule: over the lyrics, in their own rectangle (`content` gets it and
   * hands it to `PlayingTwoCol`); on the idle screen, under the bar, in place of the idle text, which
   * is not drawn while the panel is open (`idle`).
   *
   * A result chosen here plays at once (`player_choose`: Rust pauses the system player and plays it), in the form the
   * window is in, and the search closes once the song is on the screen. Its ＋ (`onAddResult`, App's one `player_add`)
   * appends it to Linea's queue and nothing else. The ＋ shows ✓ once the queue has it (spec 5.2, item 10).
   *
   * The queue is the YouTube mode's (`QueuePanel`, the same rows and operations, `onQueue`, App's one
   * `player_queue`), behind the ≡ the regular window's top bar draws (lote 1, frames 1, 2 and 4 right). Playing an item
   * goes through the queue's own rule: Rust plays it, and the window stays in its form.
   * Moving and removing an item change the queue and nothing else. Its list ends where the search's does,
   * 14 px above the panel's bottom (`SEARCH_FIELD.bar.bottom`), so the two panels share one frame.
   */
  let {
    initial,
    offline,
    width,
    idle,
    forms,
    playing,
    onHide,
    onMinimize,
    onAddResult,
    queue,
    current,
    onQueue,
    opening = undefined,
    onPanelOpen = undefined,
    content,
  }: {
    /** The snapshot rig's search, open and with its results; `null` opens on the lyrics. */
    initial: Partial<SearchView> | null;
    /** The snapshot rig: nothing is invoked and the search never runs. */
    offline: boolean;
    /** The bar's width: the window's. */
    width: number;
    idle: boolean;
    /** The window's forms and the choice between the cover and the clip (App's). */
    forms: FormButtons | null;
    /** The video Linea's player is on, when its track is the window's. */
    playing: string | null;
    onHide: () => void;
    onMinimize: () => void;
    /** The ＋: adds the result to the queue without opening the YouTube mode; resolves once the queue has it. */
    onAddResult: (result: SearchResult) => Promise<unknown>;
    /** Linea's queue and its current item, as the YouTube mode shows them. */
    queue: QueueItem[];
    current: number | null;
    /** A queue row's play, move or remove (App's one `player_queue`). */
    onQueue: (op: QueueOp) => void;
    /** The snapshot rig's open panel; absent, the search when `initial` is given, else the lyrics. */
    opening?: PlayerPanel;
    /** A panel is open over the surface, or not any more (the mini-player's height follows it, `compactSize`). */
    onPanelOpen?: (open: boolean) => void;
    /** The window's surface, given the panel to show in the lyrics' place (`undefined`: the lyrics). */
    content: Snippet<[Snippet | undefined]>;
  } = $props();

  let panel = $state<PlayerPanel>(untrack(() => opening ?? (initial ? "search" : "lyrics")));
  const search = untrack(() =>
    offline
      ? createSearchSession(null, initial)
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  const open = $derived(panel !== "lyrics");
  $effect(() => {
    onPanelOpen?.(open);
    // Gone with this window (the bar, the YouTube mode): no panel is open.
    return () => onPanelOpen?.(false);
  });

  // The page that plays takes seconds to come up: it does while the person types.
  $effect(() => {
    if (panel === "search" && !offline) void invoke("player_prepare").catch(() => {});
  });

  /** The result chosen, until the window is on it: another press waits, and the search stays open meanwhile (closing it
   *  at once gave the mini-player its small size back for an instant, on the way to the song's screen). */
  let chosen = $state<string | null>(null);
  $effect(() => {
    if (chosen !== null && playing === chosen) {
      chosen = null;
      panel = "lyrics";
    }
  });
  function choose(result: SearchResult) {
    if (offline || chosen !== null) return;
    chosen = result.videoId;
    void invoke<WirePlayer>("player_choose", { result }).catch(() => {
      chosen = null;
      panel = "lyrics";
    });
  }

  /** The search open, as its button opens it. */
  export function openSearch() {
    panel = "search";
  }
</script>

{#if idle && panel !== "lyrics"}
  <div class="panel" style:top="{TOP_BAR.height}px" data-regular-panel>{@render body()}</div>
{:else}
  {@render content(panel === "lyrics" ? undefined : body)}
{/if}
<!-- Across the window, above the lyrics, whose rectangle starts under it (`columnLayout`). -->
<div class="chrome" style:width="{width}px" style:height="{TOP_BAR.height}px" data-regular-chrome>
  <PlayerChrome {panel} groups={REGULAR_GROUPS} onPanel={(next) => (panel = panel === next ? "lyrics" : next)} {onHide} {onMinimize} {forms} />
</div>

{#snippet body()}
  {#if panel === "queue"}
    <div class="queue-room" style:padding-bottom="{SEARCH_FIELD.bar.bottom}px">
      <QueuePanel {queue} {current} onOp={onQueue} />
    </div>
  {:else}
    <SearchPanel session={search} onPlay={choose} onAdd={onAddResult} />
  {/if}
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
  .queue-room {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    height: 100%;
    min-height: 0;
  }
  .queue-room > :global(*) {
    flex: 1;
    min-height: 0;
  }
</style>
