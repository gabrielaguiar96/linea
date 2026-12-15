<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";

  /**
   * "Use my own YouTube API key": a field, save, remove, and whether a key is saved. The saved key is
   * never shown, never read back: the page only learns whether there is one. It is the panel the ⚙
   * pill opens, a glass card like the queue's and the search's.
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
  /* The old glass card (`rowGlass`) with the search's dark-plated pill field and capsule buttons. */
  .key {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 14px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.1);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    box-shadow: inset 0 0.8px 0 rgba(255, 255, 255, 0.22);
  }
  .key__title {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    color: #fff;
  }
  .key__state,
  .key__error {
    margin: 0;
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.62);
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
    height: 36px;
    box-sizing: border-box;
    padding: 0 14px;
    border: 0.5px solid rgba(255, 255, 255, 0.22);
    border-radius: 999px;
    outline: none;
    font-family: inherit;
    font-size: 14px;
    color: #fff;
    background:
      linear-gradient(rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.1)),
      rgba(0, 0, 0, 0.42);
  }
  .key__input::placeholder {
    color: rgba(255, 255, 255, 0.5);
  }
  .key__button,
  .key__remove {
    height: 36px;
    padding: 0 16px;
    border: 0;
    border-radius: 999px;
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
    background: rgba(255, 255, 255, 0.16);
    cursor: pointer;
  }
  .key__button:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.24);
  }
  .key__remove {
    align-self: flex-start;
    height: 30px;
    padding: 0 12px;
    color: rgba(255, 255, 255, 0.72);
    background: rgba(255, 255, 255, 0.08);
  }
  .key__button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
