<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import type { Size } from "../player/fit";
  import { SHEET, type SheetOf, sheetBox, type SignIn } from "./home";

  /**
   * The sheet of Google's sign-in, or of YouTube's question of consent (`ytmusic/account.rs`), over the whole window. Its head and its foot are Linea's; what
   * is between them is Google's own page, a webview over this one, which Rust puts there once it has loaded (`open`).
   * Until then, and after it, there is a skeleton. Cancel, Esc and a press outside close it.
   */
  let { at, of, windowSize, offline, onCancel, onRetry }: { at: Exclude<SignIn, "closed">; of: SheetOf; windowSize: Size; offline: boolean; onCancel: () => void; onRetry: () => void } = $props();

  const title = $derived(t(of === "consent" ? "consentTitle" : "signInTitle"));
  const box = $derived(sheetBox(windowSize));
  $effect(() => {
    const rect = box.page;
    if (!offline) void invoke("music_sign_in_place", { rect });
  });
  let cancel: HTMLButtonElement;
  onMount(() => cancel.focus());
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === "Escape") onCancel();
  }}
/>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="dim" onclick={onCancel}></div>
<div
  class="sheet"
  role="dialog"
  aria-modal="true"
  aria-label={title}
  data-sign-in={at}
  data-sheet-of={of}
  style:left="{box.x}px"
  style:top="{box.y}px"
  style:width="{box.width}px"
  style:height="{box.height}px"
  style:border-radius="{SHEET.radius}px"
>
  <header style:height="{SHEET.head}px" data-tauri-drag-region>
    <button bind:this={cancel} type="button" data-action="signInCancel" data-contrast="meta" onclick={onCancel}>{t("cancel")}</button>
    <b data-contrast="meta" data-tauri-drag-region>{title}</b>
  </header>
  {#if at === "failed" || at === "company"}
    <div class="failed" role="alert">
      <b data-contrast="meta">{t(at === "company" ? "companyAccount" : of === "consent" ? "homeFailed" : "signInFailed")}</b>
      {#if at === "company"}<span data-contrast="meta">{t("companyAccountWhy")}</span>{/if}
      <button type="button" data-action="signInRetry" data-contrast="meta" onclick={onRetry}>{t(at === "company" ? "otherAccount" : "retry")}</button>
    </div>
  {:else}
    <div class="ghosts" role="status" aria-label={t("signInLoading")}>
      <i style:width="92px" style:height="26px"></i><i style:width="150px"></i><i style:width="210px"></i><i class="field"></i>
    </div>
  {/if}
</div>

<style>
  .dim {
    position: absolute;
    inset: 0;
    background: rgba(6, 5, 9, 0.5);
    animation: appear 300ms;
  }
  /* Google's page follows the system's light or dark: the sheet's head and foot are of the same paper. */
  .sheet {
    --paper: #fff;
    --ink: #1c1c1f;
    /* The one ring of the app (`tokens.css`), in this paper's ink. */
    --focus: color-mix(in srgb, var(--ink) 72%, transparent);
    --quiet: #5b5b62;
    --ghost: #e9e9ee;
    position: absolute;
    overflow: hidden;
    color: var(--ink);
    background: var(--paper);
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.55);
    animation: rise 450ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  @media (prefers-color-scheme: dark) {
    .sheet {
      --paper: #0e0e0e;
      --ink: #e8e8ea;
      --quiet: #a5a5ac;
      --ghost: #26262a;
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(40px) scale(0.96);
    }
  }
  header {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    border-bottom: 0.5px solid color-mix(in srgb, var(--ink) 14%, transparent);
    font-size: 13.5px;
  }
  header b {
    font-weight: 650;
  }
  header button {
    position: absolute;
    left: 8px;
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    color: var(--quiet);
    background: none;
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  .ghosts {
    display: grid;
    justify-items: center;
    gap: 11px;
    padding: 34px;
  }
  i {
    height: 11px;
    border-radius: 6px;
    background: var(--ghost);
    animation: breathe 1.6s ease-in-out infinite alternate;
  }
  i:first-child {
    margin-bottom: 9px;
    border-radius: 8px;
  }
  .field {
    width: 100%;
    height: 46px;
    margin-top: 15px;
    border-radius: 9px;
  }
  @keyframes breathe {
    to {
      opacity: 0.5;
    }
  }
  .failed {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 16px;
    height: 70%;
    padding: 0 32px;
    font-size: 15px;
    text-align: center;
  }
  .failed span {
    margin-top: -10px;
    color: var(--quiet);
    font-size: 13.5px;
  }
  .failed button {
    height: 36px;
    padding: 0 20px;
    border: 0;
    border-radius: 18px;
    color: var(--paper);
    background: var(--ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 600;
    cursor: pointer;
  }
  .failed button:focus-visible {
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .dim,
    .sheet,
    i {
      animation: none;
    }
  }
</style>
