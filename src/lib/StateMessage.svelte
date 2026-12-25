<script lang="ts">
  import { BUSY_ACTION_ALPHA, STATE_MESSAGE } from "./look";

  /**
   * A state in place of the lyrics or of a panel's list (looking for the lyrics, a search that found
   * nothing): an optional spinning ring, a title, a detail and a white pill button, by `STATE_MESSAGE`'s
   * numbers. `lyric` is the size in the lyrics' place (22 px title, 31 px ring, the group's middle at 41% of
   * the height, as drawn); `panel`, in a list's (15 px title, 22 px ring, centred). The window drags through
   * everything but the button.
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

  const look = $derived(STATE_MESSAGE[size]);
</script>

<!-- The group is placed by its middle (`look.middle` of the height): centred in a panel, above the middle in
     the lyrics' place. Positioned only there, where the parent has a height of its own (the lyrics' rectangle):
     a panel's state keeps its place in the flow. -->
<div
  class="state"
  class:is-lyric={size === "lyric"}
  style:--spinner="{look.spinner}px"
  style:--spinner-below="{look.spinnerBelow}px"
  style:--middle="{look.middle * 100}%"
  data-tauri-drag-region
>
  <div class="state__group" data-tauri-drag-region>
    {#if spinner}
      <span class="state__spinner" aria-hidden="true"></span>
    {/if}
    <p class="state__title" style:font-size="{look.titlePx}px" style:font-weight={look.titleWeight} data-contrast="meta" data-tauri-drag-region>{title}</p>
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
</div>

<style>
  .state {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 0 24px;
    text-align: center;
  }
  .state__group {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  /* In the lyrics' place: the group's middle at `--middle` of the rectangle's height. */
  .is-lyric .state__group {
    position: absolute;
    top: var(--middle);
    left: 24px;
    right: 24px;
    width: auto;
    transform: translateY(-50%);
  }
  .state__spinner {
    width: var(--spinner);
    height: var(--spinner);
    margin-bottom: var(--spinner-below);
    box-sizing: border-box;
    border: 2px solid rgba(255, 255, 255, 0.25);
    border-top-color: #fff;
    border-radius: 50%;
    animation: state-spin 0.9s linear infinite;
  }
  .state__title {
    margin: 0;
    color: #fff;
    line-height: 1.25;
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
