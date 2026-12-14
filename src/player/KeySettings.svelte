<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";

  /**
   * "Use my own YouTube API key": a field, save, remove, and whether a key is saved. The saved key is
   * never shown, never read back: the page only learns whether there is one.
   */
  let { offline = false }: { /** The snapshot rig: no Tauri behind the page. */ offline?: boolean } = $props();

  let present = $state(false);
  let draft = $state("");
  let failed = $state(false);

  async function refresh() {
    present = await invoke<boolean>("youtube_key_present");
  }

  async function save(key: string | null) {
    const saved = await invoke<boolean>("set_youtube_key", { key });
    failed = !saved;
    if (saved) draft = "";
    await refresh();
  }

  onMount(() => {
    if (!offline) void refresh().catch(() => {});
  });
</script>

<form
  class="key"
  data-key-settings
  onsubmit={(event) => {
    event.preventDefault();
    const key = draft.trim();
    if (key !== "" && !offline) void save(key).catch(() => (failed = true));
  }}
>
  <p class="key__title">{t("keyTitle")}</p>
  <p class="key__state" data-key-present={present ? "true" : "false"}>{t(present ? "keyPresent" : "keyAbsent")}</p>
  <div class="key__row">
    <input class="key__input" type="password" autocomplete="off" spellcheck="false" placeholder={t("keyPlaceholder")} aria-label={t("keyPlaceholder")} bind:value={draft} />
    <button class="key__button" type="submit" data-action="saveKey" disabled={draft.trim() === ""}>{t("keySave")}</button>
  </div>
  {#if present}
    <button class="key__remove" type="button" data-action="removeKey" onclick={() => void save(null).catch(() => (failed = true))}>{t("keyRemove")}</button>
  {/if}
  {#if failed}
    <p class="key__error" role="alert">{t("keySaveFailed")}</p>
  {/if}
</form>

<style>
  .key {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 12px;
    border-radius: 10px;
    background: var(--surface-row-highlight);
  }
  .key__title {
    margin: 0;
    font: var(--font-body-emphasis);
    color: var(--text-primary);
  }
  .key__state,
  .key__error {
    margin: 0;
    font: var(--font-caption);
    color: var(--text-secondary);
  }
  .key__error {
    color: #f0a35b;
  }
  .key__row {
    display: flex;
    gap: 8px;
  }
  .key__input {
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
  .key__button,
  .key__remove {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    font: var(--font-body-emphasis);
    color: var(--text-primary);
    background: var(--surface-lit-fill);
    cursor: pointer;
  }
  .key__remove {
    align-self: flex-start;
    background: transparent;
    color: var(--text-secondary);
  }
  .key__button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
