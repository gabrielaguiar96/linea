<script lang="ts">
  import { slide } from "svelte/transition";
  import { t } from "../lib/i18n";
  import StrokeIcon from "../lib/StrokeIcon.svelte";

  /** The first times Linea opens: how it is used, over the first shelf and gone with it as they scroll. Until it is closed, or another player's song comes. */
  let { onClose }: { onClose: () => void } = $props();
  const FOLD_MS = 220;
  const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
</script>

<section class="welcome" data-home-welcome data-tauri-drag-region out:slide={{ duration: calm() ? 0 : FOLD_MS }}>
  <div class="text" data-tauri-drag-region>
    <h1 data-contrast="meta">{t("welcomeTitle")}</h1>
    <p data-contrast="meta">{t("welcomeDetail")}</p>
  </div>
  <button type="button" aria-label={t("welcomeClose")} title={t("welcomeClose")} data-action="closeWelcome" onclick={onClose}><StrokeIcon name="close" size={14} contrast="control" /></button>
</section>

<style>
  .welcome {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    box-sizing: border-box;
    padding: 6px calc(var(--side) - 6px) 18px var(--side);
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
    line-height: 24px;
    text-wrap: balance;
  }
  p {
    margin: 4px 0 0;
    color: rgba(255, 255, 255, 0.78);
    font-size: 13.5px;
    line-height: 19px;
    text-wrap: pretty;
  }
  button {
    display: grid;
    flex: none;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    color: rgba(255, 255, 255, 0.75);
    background: none;
    cursor: pointer;
  }
  button:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.16);
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
</style>
