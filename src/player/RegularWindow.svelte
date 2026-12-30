<script lang="ts">
  import type { AccountButton } from "../home/home";
  import type { Snippet } from "svelte";
  import { TOP_BAR } from "../lib/look";
  import type { FormButtons } from "../lib/forms";
  import type { QueueItem, QueueOp, SearchResult } from "../lib/state";
  import type { Panels } from "./panels.svelte";
  import PlayerChrome from "./PlayerChrome.svelte";
  import type { Radio } from "./queue";
  import QueuePanel from "./QueuePanel.svelte";
  import SearchPanel from "./SearchPanel.svelte";
  import { SEARCH_FIELD } from "./searchFit";

  /**
   * The top bar and the panels of the two screens with no lyrics, nothing playing and no lyrics found (the others are
   * `Playing.svelte`): the 48 px top bar (`PlayerChrome`) across the window and, while its tab is lit, Linea's queue
   * or the YouTube Music search (`Panels`, the window's one).
   *
   * Where the panel goes is one rule: in the place `content` gives it (Home's shelves wait under it); on the idle screen,
   * under the bar, in place of the idle text, which is not drawn while the panel is open (`idle`). The queue's list ends where the search's does,
   * 14 px above the panel's bottom (`SEARCH_FIELD.bar.bottom`), so the two panels share one frame.
   */
  let {
    panels,
    width,
    idle,
    queueOnTop,
    searches,
    forms,
    onHome,
    onHide,
    onMinimize,
    onChoose,
    onAddResult,
    queue,
    current,
    radio,
    onQueue,
    onAutoplay,
    account,
    bare = false,
    content,
  }: {
    panels: Panels;
    /** The bar's width: the window's. */
    width: number;
    idle: boolean;
    /** The bar has the ≡ (`PlayerChrome`): the surface has no transport of its own for it to be by. */
    queueOnTop: boolean;
    /** The bar has the 🔍 (`PlayerChrome`). */
    searches: boolean;
    /** The window's forms and the choice between the cover and the clip (App's). */
    forms: FormButtons | null;
    onHome?: () => void;
    onHide: () => void;
    onMinimize: () => void;
    /** A result of the search: it plays at once, in the form the window is in. */
    onChoose: (result: SearchResult) => void;
    /** The ＋: adds the result to the queue; resolves once the queue has it (the ＋ then shows ✓). */
    onAddResult: (result: SearchResult) => Promise<unknown>;
    /** Linea's queue and its current item. */
    queue: QueueItem[];
    current: number | null;
    /** The songs that go on after the chosen ones; `null` with no player of its own. */
    radio: Radio | null;
    /** A queue row's play, move or remove (App's one `player_queue`). */
    onQueue: (op: QueueOp) => void;
    onAutoplay: (on: boolean) => void;
    /** Home's (`PlayerChrome`). */
    account?: AccountButton;
    /** Its bar is not seen: the one of what goes over it is (`Playing`), on the way to Home and back. */
    bare?: boolean;
    /** The window's surface, given the panel to show in the lyrics' place (`undefined`: the lyrics). */
    content: Snippet<[Snippet | undefined]>;
  } = $props();

  const panel = $derived(panels.panel);
</script>

{#if idle && panel !== "lyrics"}
  <div class="panel" style:top="{TOP_BAR.height}px" data-regular-panel>{@render body()}</div>
{:else}
  {@render content(panel === "lyrics" ? undefined : body)}
{/if}
<!-- Across the window, above the lyrics, whose rectangle starts under it (`columnLayout`). -->
<div class="chrome" style:width="{width}px" style:height="{TOP_BAR.height}px" style:visibility={bare ? "hidden" : undefined} data-regular-chrome={bare ? undefined : ""}>
  <PlayerChrome {panel} onPanel={(next) => panels.press(next)} {onHide} {onMinimize} {onHome} {forms} {searches} queue={queueOnTop} {account} />
</div>

{#snippet body()}
  {#if panel === "queue"}
    <div class="queue-room" style:padding-bottom="{SEARCH_FIELD.bar.bottom}px">
      <QueuePanel {queue} {current} kept={panels} {radio} {onAutoplay} onSearch={() => void panels.goSearch(!searches)} onOp={onQueue} />
    </div>
  {:else}
    <SearchPanel session={panels.search} onPlay={onChoose} onAdd={onAddResult} />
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
