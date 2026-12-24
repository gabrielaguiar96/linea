<script lang="ts">
  import { t } from "./i18n";
  import { IDLE, TOP_BAR } from "./look";
  import StrokeIcon from "./StrokeIcon.svelte";
  import YouTubeMark from "./YouTubeMark.svelte";

  /**
   * Nothing playing (spec 10.2), in its own 320 × 300 (`compactSize`): the note, what to do, and the white
   * pill that opens Linea's YouTube player, right under one another, over the brand's blue glow
   * (`IDLE.background`), which is the window's (`FloatingPanel`'s), so the bar's search keeps it. The
   * top bar over it has ✕, –, the queue and the search (`App` gives no "dock" here).
   */
  let { onOpenPlayer, home = false }: { onOpenPlayer: () => void; /** The pill leads to Linea's Home, not to its player. */ home?: boolean } = $props();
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
  <button type="button" class="idle__player" style:margin-top="{IDLE.buttonGap}px" style:height="{IDLE.button}px" data-action="openPlayer" onclick={onOpenPlayer}>
    {#if !home}<YouTubeMark />{/if}
    <span data-contrast="control">{t(home ? "openHome" : "openPlayer")}</span>
  </button>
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
  .idle__player {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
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
  .idle__player:active {
    transform: scale(0.97);
  }
  .idle__player:focus-visible {
    outline: 2px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
</style>
