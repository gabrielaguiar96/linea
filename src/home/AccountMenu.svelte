<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, untrack } from "svelte";
  import { t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { type AccountButton, type AppItem, appItems, type AppMenu } from "./home";

  /** The account at Home, last in the window's bar: "…" for who is signed in, and in it the way out; a person for who is not, and the way in. On a desktop with no tray it is Linea's menu too: "…" whoever is in, with the items of the tray's that are nowhere else. A press anywhere else, or Esc, closes it. */
  let { account, given, onOpen, onSignIn, onSignOut }: AccountButton = $props();

  let open = $state(untrack(() => given !== undefined));
  let app = $state<AppMenu | null>(untrack(() => given?.menu ?? null));
  const items = $derived(app && appItems(app));
  let root: HTMLElement;
  let menu = $state<HTMLElement>();
  $effect(() => {
    if (!given) menu?.querySelector("button")?.focus();
  });
  $effect(() => {
    onOpen?.(open);
    return () => onOpen?.(false);
  });
  const ask = async () => {
    if (!given) app = await invoke<AppMenu | null>("app_menu").catch(() => null);
  };
  onMount(ask);
  function toggle() {
    open = !open;
    if (open) void ask();
  }
  async function press(item: string) {
    open = false;
    if (given) return;
    await invoke("app_menu_press", { item });
    await ask();
  }
  function onKey(event: KeyboardEvent) {
    if (!open) return;
    if (menu && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      const items = [...menu.querySelectorAll("button")];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      return items.at((at + (event.key === "ArrowDown" ? 1 : -1)) % items.length)?.focus();
    }
    if (event.key !== "Escape") return;
    event.preventDefault(); // this one is the menu's, and not the search's under it (`windowKey`)
    open = false;
    root.querySelector("button")?.focus();
  }
</script>

<svelte:window
  onpointerdown={(event) => {
    if (!root.contains(event.target as Node)) open = false;
  }}
  onkeydowncapture={onKey}
/>

{#snippet row({ item, text, on }: AppItem)}
  <button type="button" role={on === undefined ? "menuitem" : "menuitemcheckbox"} aria-checked={on} data-menu-item={item} onclick={() => void press(item)}>
    {t(text)}{#if on}<StrokeIcon name="check" size={14} />{/if}
  </button>
{/snippet}

<div
  class="account"
  class:unsaid={account === null && app === null}
  data-account={account}
  style:--btn="{TOP_BAR.button}px"
  style:--btn-color={TOP_BAR.color}
  style:--btn-lit-color={TOP_BAR.activeColor}
  style:--btn-lit-fill={TOP_BAR.activeFill}
  style:--btn-radius="{TOP_BAR.activeRadius}px"
  bind:this={root}
>
  <button class="more" class:open type="button" aria-label={t(app ? "menu" : "account")} title={t(app ? "menu" : "account")} aria-haspopup="menu" aria-expanded={open} data-action="account" onclick={toggle}>
    {#if account === "in" || app}
      <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" data-contrast="control"><circle cx="3" cy="8" r="1.4" /><circle cx="8" cy="8" r="1.4" /><circle cx="13" cy="8" r="1.4" /></svg>
    {:else}<StrokeIcon name="person" contrast="control" />{/if}
  </button>
  {#if open}
    <div class="menu" role="menu" bind:this={menu}>
      {#if items}
        {#each items.settings as item (item.item)}{@render row(item)}{/each}
        <hr />
      {/if}
      {#if account === "in"}
        <button type="button" role="menuitem" data-action="signOut" onclick={() => ((open = false), onSignOut())}>{t("signOut")}</button>
      {:else}
        <button type="button" role="menuitem" data-action="signIn" aria-disabled={account !== "out"} onclick={() => account === "out" && ((open = false), onSignIn())}>{t("signInTitle")}</button>
      {/if}
      {#if items}
        <hr />
        {#each items.app as item (item.item)}{@render row(item)}{/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .account {
    position: relative;
    flex: none;
  }
  /* Its place in the bar is there before it is known which it is. */
  .unsaid {
    visibility: hidden;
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
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    width: 100%;
    height: 32px;
    padding: 0 14px;
    border-radius: 8px;
    color: #fff;
    font-size: 13.5px;
    font-weight: 550;
    white-space: nowrap;
  }
  hr {
    height: 0.5px;
    margin: 5px 14px;
    border: 0;
    background: rgba(255, 255, 255, 0.2);
  }
  .menu button[aria-disabled="true"] {
    opacity: 0.5;
    cursor: default;
  }
  .menu button:not([aria-disabled="true"]):hover {
    background: rgba(255, 255, 255, 0.12);
  }
</style>
