<script lang="ts">
  import { t } from "./i18n";
  import { IDLE, TOP_BAR } from "./look";
  import StrokeIcon from "./StrokeIcon.svelte";

  /**
   * Nothing playing (spec 10.2), in its own 320 × 300 (`compactSize`): the note, what to do, and the white
   * pill that leads to Linea's Home, right under one another, over the brand's blue glow
   * (`IDLE.background`), which is the window's (`FloatingPanel`'s), so the bar's search keeps it. The
   * top bar over it has ✕, –, the queue and the search (`App` gives no "dock" here). Who never had the
   * browser's extension has a line that leads to it (`onOpenExtension`).
   */
  let { onOpenHome, onOpenExtension }: { onOpenHome: () => void; onOpenExtension?: () => void } = $props();
</script>

<div class="idle" style:padding="{TOP_BAR.height + IDLE.top}px {IDLE.sideX}px 0" data-tauri-drag-region>
  <!-- Decorative: the note says nothing the text below does not, so it carries no mark. -->
  <span class="idle__note" style:margin-bottom="{IDLE.noteGap}px" style:color="rgba(255,255,255,{IDLE.noteAlpha})" data-tauri-drag-region>
    <StrokeIcon name="note" size={IDLE.note} strokePx={IDLE.noteStroke} />
  </span>
  <p class="idle__title" style:font-size="{IDLE.titlePx}px" style:font-weight={IDLE.titleWeight} data-contrast="meta" data-tauri-drag-region>
    {t("nothingPlaying")}
  </p>
  <p class="idle__detail" style:font-size="{IDLE.detailPx}px" style:margin-top="{IDLE.detailGap}px" style:color="rgba(255,255,255,{IDLE.detailAlpha})" data-contrast="meta" data-tauri-drag-region>
    {t("playSomething")}
  </p>
  <!-- No drag region on the button: the drag would swallow the click. -->
  <button type="button" class="idle__home" style:margin-top="{IDLE.buttonGap}px" style:height="{IDLE.button}px" data-action="openHome" onclick={onOpenHome}>
    <span data-contrast="control">{t("openHome")}</span>
  </button>
  {#if onOpenExtension}
    <button type="button" class="idle__link" style:margin-top="{IDLE.linkGap}px" style:font-size="{IDLE.linkPx}px" style:color="rgba(255,255,255,{IDLE.linkAlpha})" data-action="openExtensionPage" data-contrast="meta" onclick={onOpenExtension}>
      {t("openExtensionPage")}
    </button>
  {/if}
</div>

<style>
  .idle {
    display: flex;
    flex-direction: column;
    align-items: center;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    text-align: center;
  }
  .idle__note {
    display: grid;
    place-items: center;
  }
  .idle__title {
    margin: 0;
    color: #fff;
    line-height: 1.25;
  }
  .idle__detail {
    margin-bottom: 0;
    line-height: 1.35;
  }
  .idle__home {
    display: flex;
    flex: none;
    align-items: center;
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
  .idle__link {
    flex: none;
    padding: 4px 8px;
    border: 0;
    background: none;
    font-family: inherit;
    line-height: 1.3;
    white-space: nowrap;
    cursor: pointer;
  }
  .idle__home:active {
    transform: scale(0.97);
  }
  .idle__home:focus-visible,
  .idle__link:focus-visible {
    outline: 2px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
</style>
