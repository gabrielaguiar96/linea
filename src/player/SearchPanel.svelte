<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { formatTime } from "../lib/design";
  import { type StringKey, t } from "../lib/i18n";
  import type { SearchResult } from "../lib/state";
  import KeySettings from "./KeySettings.svelte";

  /**
   * The YouTube search: it runs on Enter or the button, never on every key. Each result has its
   * 128 × 72 thumbnail (through the same `data:` command as the covers), its title, channel and
   * duration, "Play" (added as next, and played) and "Add to queue". The search error is the code
   * the command gives (`network | changed | quota | key-rejected`), shown as it is: one backend
   * never falls back to the other.
   */
  let {
    onPlay,
    onAdd,
    initial = null,
  }: {
    onPlay: (result: SearchResult) => void;
    onAdd: (result: SearchResult) => void;
    /** The snapshot rig's search: shown as is, with no Tauri behind the page. */
    initial?: { query: string; results: SearchResult[] } | null;
  } = $props();

  // The rig's search is fixed for the page's life.
  const given = untrack(() => initial);
  const offline = given !== null;
  let query = $state(given?.query ?? "");
  let results = $state<SearchResult[] | null>(given?.results ?? null);
  let error = $state<string | null>(null);
  let searching = $state(false);
  let showKey = $state(false);
  let thumbnails = $state<Record<string, string>>({});
  /** Only the last search lands. */
  let generation = 0;

  const ERRORS: Record<string, StringKey> = {
    network: "searchNetwork",
    changed: "searchChanged",
    quota: "searchQuota",
    "key-rejected": "searchKeyRejected",
  };

  async function search() {
    const asked = query.trim();
    if (asked === "" || offline) return;
    const mine = ++generation;
    searching = true;
    error = null;
    try {
      const found = await invoke<SearchResult[]>("player_search", { query: asked });
      if (mine !== generation) return;
      results = found;
    } catch (code) {
      if (mine !== generation) return;
      results = null;
      error = typeof code === "string" ? code : "network";
    } finally {
      if (mine === generation) searching = false;
    }
  }

  // Thumbnails as `data:`, in the page's memory only (the command keeps i.ytimg.com off the disk).
  $effect(() => {
    for (const result of results ?? []) {
      const url = result.thumbnailUrl;
      if (!url || thumbnails[url]) continue;
      void artworkDataUrl(url).then((dataUrl) => {
        if (dataUrl) thumbnails = { ...thumbnails, [url]: dataUrl };
      });
    }
  });
</script>

<div class="s">
  <form
    class="s__bar"
    onsubmit={(event) => {
      event.preventDefault();
      void search();
    }}
  >
    <input class="s__input" type="search" placeholder={t("searchPlaceholder")} aria-label={t("searchPlaceholder")} bind:value={query} data-search-input />
    <button class="s__button" type="submit" aria-label={t("searchButton")} data-action="search">
      <Icon name="search" size={14} />
    </button>
    <button class="s__button" type="button" aria-label={t("keySettings")} aria-expanded={showKey} data-action="keySettings" onclick={() => (showKey = !showKey)}>
      <Icon name="settings" size={14} />
    </button>
  </form>

  {#if showKey}
    <KeySettings {offline} />
  {/if}

  {#if searching}
    <p class="s__note">{t("searching")}</p>
  {:else if error !== null}
    <p class="s__note s__note--error" data-search-error={error} role="alert">{t(ERRORS[error] ?? "searchNetwork")}</p>
  {:else if results !== null && results.length === 0}
    <p class="s__note">{t("searchNothing")}</p>
  {:else if results !== null}
    <ol class="s__results">
      {#each results as result, index (`${index}:${result.videoId}`)}
        {@const thumbnail = result.thumbnailUrl ? (thumbnails[result.thumbnailUrl] ?? null) : null}
        <li class="s__result" data-result-index={index}>
          {#if thumbnail}
            <img class="s__thumb" src={thumbnail} alt="" />
          {:else}
            <div class="s__thumb" aria-hidden="true"></div>
          {/if}
          <div class="s__text">
            <span class="s__title">{result.title}</span>
            <span class="s__detail">{result.channel} · {formatTime(result.durationMs)}</span>
            <div class="s__actions">
              <button class="s__action s__action--play" type="button" data-action="resultPlay" onclick={() => onPlay(result)}>
                <Icon name="play" size={11} />
                {t("play")}
              </button>
              <button class="s__action" type="button" data-action="resultAdd" onclick={() => onAdd(result)}>{t("addToQueue")}</button>
            </div>
          </div>
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  .s {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
  }
  .s__bar {
    display: flex;
    gap: 8px;
    margin: 0;
  }
  .s__input {
    flex: 1;
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--surface-border);
    border-radius: 8px;
    font: var(--font-body);
    color: var(--text-primary);
    background: var(--surface-control-fill);
  }
  .s__button {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: 8px;
    color: var(--text-control-label);
    background: var(--surface-control-fill);
    cursor: pointer;
  }
  .s__button:hover {
    background: var(--surface-lit-fill);
  }
  .s__note {
    margin: 0;
    padding: 12px 4px;
    font: var(--font-body);
    color: var(--text-secondary);
    text-align: center;
  }
  .s__note--error {
    color: #f0a35b;
  }
  .s__results {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .s__result {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  /* YouTube's rule for a thumbnail that starts playback: at least 120 × 70. Linea uses 128 × 72. */
  .s__thumb {
    flex: none;
    width: 128px;
    height: 72px;
    min-width: 120px;
    min-height: 70px;
    border-radius: 6px;
    object-fit: cover;
    background: var(--surface-control-fill);
  }
  .s__text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .s__title {
    display: -webkit-box;
    overflow: hidden;
    font: var(--font-body-emphasis);
    color: var(--text-primary);
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .s__detail {
    overflow: hidden;
    font: var(--font-caption);
    color: var(--text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .s__actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .s__action {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: 13px;
    font: var(--font-chrome);
    color: var(--text-primary);
    background: var(--surface-control-fill);
    cursor: pointer;
  }
  .s__action--play {
    background: var(--brand-accent);
  }
  .s__action:hover {
    filter: brightness(1.15);
  }
</style>
