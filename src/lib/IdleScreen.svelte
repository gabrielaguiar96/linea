<script lang="ts">
  import { t } from "./i18n";

  /** Nothing playing: what to do, and the button that opens Linea's YouTube player. */
  let { onOpenPlayer }: { onOpenPlayer: () => void } = $props();
</script>

<div class="idle" data-tauri-drag-region>
  <p class="idle__title" data-tauri-drag-region>{t("nothingPlaying")}</p>
  <p class="idle__detail" data-tauri-drag-region>{t("playSomething")}</p>
  <button type="button" class="idle__player" data-action="openPlayer" onclick={onOpenPlayer}>{t("openPlayer")}</button>
</div>

<style>
  .idle {
    display: grid;
    place-content: center;
    gap: 6px;
    height: 100%;
    padding: 24px;
    text-align: center;
  }
  .idle__title {
    margin: 0;
    font: var(--font-heading);
    color: var(--text-primary);
  }
  .idle__detail {
    margin: 0;
    font: var(--font-caption);
    color: var(--text-secondary);
  }
  .idle__player {
    justify-self: center;
    margin-top: 12px;
    height: 30px;
    padding: 0 14px;
    border: 0;
    border-radius: 15px;
    font: var(--font-chrome);
    color: var(--text-primary);
    background: var(--surface-control-fill);
    cursor: pointer;
  }
  .idle__player:hover {
    background: var(--surface-lit-fill);
  }
</style>
