<script lang="ts">
  import { t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";

  /** What the Home has for who is signed in, last in the window's bar: "…", and in it the way out of the account. A press anywhere else, or Esc, closes it. */
  let { onSignOut }: { onSignOut: () => void } = $props();

  let open = $state(false);
  let root: HTMLElement;
  let item = $state<HTMLButtonElement>();
  $effect(() => item?.focus());
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!root.contains(event.target as Node)) open = false;
  }}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="account"
  style:--btn="{TOP_BAR.button}px"
  style:--btn-color={TOP_BAR.color}
  style:--btn-lit-color={TOP_BAR.activeColor}
  style:--btn-lit-fill={TOP_BAR.activeFill}
  style:--btn-radius="{TOP_BAR.activeRadius}px"
  bind:this={root}
  onkeydown={(event) => {
    if (event.key !== "Escape" || !open) return;
    open = false;
    root.querySelector("button")?.focus();
  }}
>
  <button class="more" class:open type="button" aria-label={t("account")} title={t("account")} aria-haspopup="menu" aria-expanded={open} data-action="account" onclick={() => (open = !open)}>
    <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" data-contrast="control"><circle cx="3" cy="8" r="1.4" /><circle cx="8" cy="8" r="1.4" /><circle cx="13" cy="8" r="1.4" /></svg>
  </button>
  {#if open}
    <div class="menu" role="menu">
      <button bind:this={item} type="button" role="menuitem" data-action="signOut" onclick={() => ((open = false), onSignOut())}>{t("signOut")}</button>
    </div>
  {/if}
</div>

<style>
  .account {
    position: relative;
    flex: none;
  }
  button {
    border: 0;
    color: var(--btn-color);
    background: none;
    font: inherit;
    cursor: pointer;
  }
  .more {
    display: grid;
    place-items: center;
    width: var(--btn);
    height: var(--btn);
    padding: 0;
    border-radius: var(--btn-radius);
  }
  .more:hover {
    color: var(--btn-lit-color);
  }
  .more.open {
    color: var(--btn-lit-color);
    background: var(--btn-lit-fill);
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: -2px;
  }
  .menu {
    position: absolute;
    top: 34px;
    right: 0;
    z-index: 5;
    padding: 5px;
    border-radius: 12px;
    background: #3a3540;
    box-shadow:
      0 14px 40px rgba(0, 0, 0, 0.4),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.2);
  }
  .menu button {
    height: 32px;
    padding: 0 14px;
    border-radius: 8px;
    color: #fff;
    font-size: 13.5px;
    font-weight: 550;
    white-space: nowrap;
  }
  .menu button:hover {
    background: rgba(255, 255, 255, 0.12);
  }
</style>
