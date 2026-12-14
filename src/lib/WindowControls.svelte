<script lang="ts">
  import Icon from "./Icon.svelte";
  import { t } from "./i18n";

  /**
   * The window's own controls (there is no title bar): close hides the window — the tray brings it
   * back — and shrink turns it into the bar. They sit directly on the window, top right, and show on
   * hover only: no frame, no card.
   */
  let { visible, onClose, onDock }: { visible: boolean; onClose: () => void; onDock?: () => void } = $props();
</script>

<div class="wc" class:is-visible={visible} data-window-controls>
  {#if onDock}
    <button type="button" class="wc__button" aria-label={t("dock")} data-action="dock" onclick={onDock}>
      <Icon name="dock" size={12} />
    </button>
  {/if}
  <button type="button" class="wc__button" aria-label={t("close")} data-action="close" onclick={onClose}>
    <Icon name="close" size={12} />
  </button>
</div>

<style>
  .wc {
    position: absolute;
    top: 10px;
    right: 10px;
    z-index: 20;
    display: flex;
    gap: 6px;
    opacity: 0;
    transition: opacity 160ms ease;
    pointer-events: none;
  }
  .wc.is-visible {
    opacity: 1;
    pointer-events: auto;
  }
  .wc__button {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
    background: rgba(0, 0, 0, 0.32);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    cursor: pointer;
  }
  .wc__button:hover {
    background: rgba(0, 0, 0, 0.5);
  }
  @media (prefers-reduced-motion: reduce) {
    .wc {
      transition: none;
    }
  }
</style>
