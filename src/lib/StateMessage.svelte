<script lang="ts">
  import { BUSY_ACTION_ALPHA } from "./look";

  /**
   * A state in place of the lyrics or of a panel's list (looking for the lyrics, a search that found
   * nothing): an optional spinning ring, a title, a detail and a white pill button. `lyric` is the size
   * in the lyrics' place (19 px title, 22 px ring); `panel`, in a list's (15 px title). Centred in its
   * parent; the window drags through everything but the button.
   */
  let {
    spinner = false,
    title,
    detail = null,
    action = null,
    size,
  }: {
    spinner?: boolean;
    title: string;
    detail?: string | null;
    /** `name` is the button's `data-action`; `disabled` locks and dims it (the work it asks is running). */
    action?: { label: string; onClick: () => void; name?: string; disabled?: boolean } | null;
    size: "lyric" | "panel";
  } = $props();
</script>

<div class="state" class:is-panel={size === "panel"} data-tauri-drag-region>
  {#if spinner}
    <span class="state__spinner" aria-hidden="true"></span>
  {/if}
  <p class="state__title" data-contrast="meta" data-tauri-drag-region>{title}</p>
  {#if detail}
    <p class="state__detail" data-contrast="meta" data-tauri-drag-region>{detail}</p>
  {/if}
  {#if action}
    <button
      class="state__action"
      type="button"
      onclick={action.onClick}
      disabled={action.disabled ?? false}
      style:opacity={action.disabled ? BUSY_ACTION_ALPHA : 1}
      data-action={action.name}
    >
      <span data-contrast={action.disabled ? "inactive" : "control"}>{action.label}</span>
    </button>
  {/if}
</div>

<style>
  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 0 24px;
    text-align: center;
  }
  .state__spinner {
    width: 22px;
    height: 22px;
    margin-bottom: 6px;
    box-sizing: border-box;
    border: 2px solid rgba(255, 255, 255, 0.25);
    border-top-color: #fff;
    border-radius: 50%;
    animation: state-spin 0.9s linear infinite;
  }
  .state__title {
    margin: 0;
    color: #fff;
    font-size: 19px;
    font-weight: 650;
    line-height: 1.25;
  }
  .is-panel .state__title {
    font-size: 15px;
    font-weight: 600;
  }
  .state__detail {
    margin: 0;
    color: rgba(255, 255, 255, 0.6);
    font-size: 14px;
    line-height: 1.3;
  }
  .state__action {
    height: 40px;
    margin-top: 8px;
    padding: 0 20px;
    border: 0;
    border-radius: 999px;
    color: #111;
    background: #fff;
    font-family: inherit;
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
  }
  .state__action:disabled {
    cursor: default;
  }
  @keyframes state-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .state__spinner {
      animation: none;
    }
  }
</style>
