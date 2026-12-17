<script lang="ts">
  import { t } from "./i18n";
  import { EMPTY_COVER, IDLE, TOP_BAR } from "./look";
  import StrokeIcon from "./StrokeIcon.svelte";
  import YouTubeMark from "./YouTubeMark.svelte";

  /**
   * Nothing playing (spec 5.2, item 5), in the mini-player's 320 × 528: an empty cover with the note, what
   * to do, and the white pill that opens Linea's YouTube player, over the gradient of the brand's accent
   * (`IDLE.background`), which is the window's (`FloatingPanel`'s), so the bar's search keeps it. The
   * top bar over it has ✕, –, the queue and the search (`App` gives no "dock" here).
   */
  let { onOpenPlayer }: { onOpenPlayer: () => void } = $props();
</script>

<div
  class="idle"
  style:padding="{TOP_BAR.height + IDLE.top}px {IDLE.sideX}px {IDLE.bottom}px"
  data-tauri-drag-region
>
  <div class="idle__body" data-tauri-drag-region>
    <div
      class="idle__cover"
      style:width="{IDLE.cover}px"
      style:height="{IDLE.cover}px"
      style:border-radius="{IDLE.coverRadius}px"
      style:margin-bottom="{IDLE.coverGap}px"
      style:color={EMPTY_COVER.note}
      style:background={IDLE.coverFill}
      style:box-shadow={IDLE.coverRim}
      data-tauri-drag-region
    >
      <!-- Decorative: the empty cover's note says nothing the text below does not, so it carries no mark. -->
      <StrokeIcon name="note" size={IDLE.note} strokePx={EMPTY_COVER.strokePx} />
    </div>
    <p class="idle__title" style:font-size="{IDLE.titlePx}px" style:font-weight={IDLE.titleWeight} data-contrast="meta" data-tauri-drag-region>
      {t("nothingPlaying")}
    </p>
    <p class="idle__detail" style:font-size="{IDLE.detailPx}px" style:margin-top="{IDLE.detailGap}px" style:color="rgba(255,255,255,{IDLE.detailAlpha})" data-contrast="meta" data-tauri-drag-region>
      {t("playSomething")}
    </p>
  </div>
  <!-- No drag region on the button: the drag would swallow the click. -->
  <button type="button" class="idle__player" style:height="{IDLE.button}px" data-action="openPlayer" onclick={onOpenPlayer}>
    <YouTubeMark />
    <span data-contrast="control">{t("openPlayer")}</span>
  </button>
</div>

<style>
  .idle {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: space-between;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    text-align: center;
  }
  .idle__body {
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .idle__cover {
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
