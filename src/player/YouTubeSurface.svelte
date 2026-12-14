<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import type { QueueOp, SearchResult, SyncStatus, WirePlayer } from "../lib/state";
  import { playerLayout } from "./layout";
  import PlayerFrame from "./PlayerFrame.svelte";
  import PlayerLyrics from "./PlayerLyrics.svelte";
  import QueuePanel from "./QueuePanel.svelte";
  import { createSearchSession } from "./search";
  import SearchPanel from "./SearchPanel.svelte";

  /**
   * The YouTube mode: the top strip, the video and the panel (lyrics, queue, search), each in its own
   * rectangle (`playerLayout`). Nothing sits over the video: no glass, scrim, lens, drag area or
   * control, and the background is opaque. Only the top strip drags the window.
   */
  type Tab = "lyrics" | "queue" | "search";

  let {
    player,
    fallbackTitle,
    lyrics,
    fixture = null,
    onQueue,
    onPlayResult,
    onAddResult,
    onLeave,
    onHide,
  }: {
    player: WirePlayer | null;
    /** The track's title when the queue has none (the state's `nowPlaying`). */
    fallbackTitle: string;
    lyrics: {
      lines: LyricLine[];
      synced: boolean;
      currentLineId: string | null;
      positionMs: number;
      calibrationOffsetMs: number;
      phase: LyricsPhase;
      cause: NoLyricsCause;
      sync: SyncStatus | null;
    };
    /** The snapshot rig: the frame is an empty block, the tab and the search are given. */
    fixture?: { tab: Tab; query?: string; results?: SearchResult[] } | null;
    onQueue: (op: QueueOp) => void;
    onPlayResult: (result: SearchResult) => void;
    onAddResult: (result: SearchResult) => void;
    onLeave: () => void;
    onHide: () => void;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  // svelte-ignore state_referenced_locally
  let tab = $state<Tab>(fixture?.tab ?? "lyrics");
  /** The search of this stay in the mode: here, not in the tab, so a tab switch keeps it. The rig's
   *  search is fixed for the page's life. */
  const search = untrack(() =>
    fixture
      ? createSearchSession(null, { query: fixture.query ?? "", results: fixture.results ?? [] })
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
  );

  const layout = $derived(playerLayout(width, height));
  /** The stay in the mode (Rust `PlayerState::session`): it keys the frame and is the frame's session. */
  const stay = $derived(player?.session ?? 0);
  const queue = $derived(player?.queue ?? []);
  const current = $derived(player?.current ?? null);
  const currentItem = $derived(current === null ? null : (queue[current] ?? null));
  const title = $derived(currentItem ? (currentItem.title ?? t("youtubeVideo")) : fallbackTitle);
  const status = $derived(player?.status ?? { status: "idle" as const });
  const note = $derived(status.status === "failed" ? t("playerFailed") : status.status === "loading" ? t("playerLoading") : null);

  const TABS: { id: Tab; label: "tabLyrics" | "tabQueue" | "tabSearch" }[] = [
    { id: "lyrics", label: "tabLyrics" },
    { id: "queue", label: "tabQueue" },
    { id: "search", label: "tabSearch" },
  ];
</script>

<div
  class="yt"
  bind:clientWidth={width}
  bind:clientHeight={height}
  data-player-layout={layout.mode}
  data-player-status={status.status}
  data-player-reason={status.status === "failed" ? status.reason : undefined}
>
  <header
    class="yt__top"
    style:left="{layout.header.x}px"
    style:top="{layout.header.y}px"
    style:width="{layout.header.width}px"
    style:height="{layout.header.height}px"
    data-tauri-drag-region
  >
    <button type="button" class="yt__button" aria-label={t("leavePlayer")} title={t("leavePlayer")} data-action="leavePlayer" onclick={onLeave}>
      <Icon name="lyrics" size={14} />
    </button>
    <p class="yt__title" data-tauri-drag-region>
      <span data-tauri-drag-region>{title}</span>
      {#if note}<span class="yt__note" data-tauri-drag-region>{note}</span>{/if}
    </p>
    <button type="button" class="yt__button" aria-label={t("hideWindow")} title={t("hideWindow")} data-action="hideWindow" onclick={onHide}>
      <Icon name="close" size={12} />
    </button>
  </header>

  <!-- One frame per stay in the mode: a stay the page never saw end (hidden and reopened within one
       state tick) still gets a new frame, whose `ready` is the one the player takes. -->
  {#key stay}
    <PlayerFrame rect={layout.video} session={stay} placeholder={fixture !== null} />
  {/key}

  <section
    class="yt__panel"
    class:is-below={layout.mode === "below"}
    style:left="{layout.panel.x}px"
    style:top="{layout.panel.y}px"
    style:width="{layout.panel.width}px"
    style:height="{layout.panel.height}px"
  >
    <div class="yt__tabs" role="tablist">
      {#each TABS as entry (entry.id)}
        <button
          type="button"
          role="tab"
          class="yt__tab"
          class:is-active={tab === entry.id}
          aria-selected={tab === entry.id}
          data-player-tab={entry.id}
          onclick={() => (tab = entry.id)}
        >
          {t(entry.label)}
        </button>
      {/each}
    </div>
    <div class="yt__body" role="tabpanel">
      {#if tab === "lyrics"}
        <PlayerLyrics {...lyrics} />
      {:else if tab === "queue"}
        <QueuePanel {queue} {current} onOp={onQueue} />
      {:else}
        <SearchPanel session={search} offline={fixture !== null} onPlay={onPlayResult} onAdd={onAddResult} />
      {/if}
    </div>
  </section>
</div>

<style>
  .yt {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    /* Square corners: a rounded clip would cut the video's corners, and nothing covers the video. */
    border-radius: 0;
    background: var(--surface-base);
  }
  .yt__top {
    position: absolute;
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    padding: 0 8px;
    border-bottom: 1px solid var(--surface-divider);
  }
  .yt__title {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    font: var(--font-body-emphasis);
    color: var(--text-primary);
    white-space: nowrap;
  }
  .yt__title > span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .yt__note {
    flex: none;
    font: var(--font-caption);
    color: var(--text-secondary);
  }
  .yt__button {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    color: var(--text-control-label);
    background: var(--surface-control-fill);
    cursor: pointer;
  }
  .yt__button:hover {
    background: var(--surface-lit-fill);
  }
  .yt__panel {
    position: absolute;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    border-left: 1px solid var(--surface-divider);
  }
  .yt__panel.is-below {
    border-left: 0;
    border-top: 1px solid var(--surface-divider);
  }
  .yt__tabs {
    display: flex;
    flex: none;
    gap: 4px;
    padding: 12px 12px 0;
  }
  .yt__tab {
    height: 28px;
    padding: 0 12px;
    border: 0;
    border-radius: 14px;
    font: var(--font-chrome);
    color: var(--text-secondary);
    background: transparent;
    cursor: pointer;
  }
  .yt__tab.is-active {
    color: var(--text-primary);
    background: var(--surface-lit-fill);
  }
  .yt__body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
</style>
