<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/ChromeBar.svelte (✕ esconde, — minimiza, o terceiro botão, ⤡, sai do modo YouTube e volta à letra; na janela comum, o seletor de layout fica só com o "dock", numa bolha antes da 🔍; as pílulas trocam o painel entre letra, fila, busca e chave, e a janela comum só tem 🔍 e ⚙; sem recado, marca de serviço, "Tocar no Linea", spinner nem auto-hide do dock) -->
<script lang="ts" module>
  /** What the panel shows: the pills' tabs. */
  export type PlayerPanel = "lyrics" | "queue" | "search" | "key";
  /** The YouTube mode's pills: ♫ ☰, then 🔍, then ⚙. */
  export const PLAYER_GROUPS: PlayerPanel[][] = [["lyrics", "queue"], ["search"], ["key"]];
  /** The regular window's: 🔍, then ⚙ (its lyrics are the window itself, and it has no queue). */
  export const REGULAR_GROUPS: PlayerPanel[][] = [["search"], ["key"]];
</script>

<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import {
    CHROME_BUBBLE,
    CHROME_BUTTON,
    CHROME_BUTTON_COLORS,
    CHROME_LEADING_INSET,
    CHROME_ROW_HEIGHT,
    CHROME_TOP_INSET,
    CHROME_TRAILING_INSET,
  } from "../lib/design";
  import { t } from "../lib/i18n";

  /**
   * The chrome bar: what makes the window a window (hide, minimize, and a third button) and the
   * pills that switch the panel. In the YouTube mode it sits in its own rectangle above the video
   * (`playerLayout().header`), never over it, the third button leaves the mode and the pills are
   * ♫ ☰, 🔍, ⚙. In the regular window it sits over the cover column (`App.svelte`), above the
   * lyrics' rectangle, has no third button but the old layout selector's "dock" in its own bubble
   * (`onDock`), and its pills are 🔍 and ⚙ only (`groups`).
   *
   * The old bar's grammar, unchanged: bare 28 × 24 buttons, neutral white, never a brand colour; the
   * state reads by LIGHT (lit = full white on the 0.16 capsule). The glass bubbles group them: ♫ ☰,
   * then 🔍, then ⚙. The pills are tabs of the panel (`role="tab"`, `data-player-tab`).
   *
   * Dragging the bar moves the window: the bar and its spacer carry `data-tauri-drag-region`; the
   * buttons do not, so they click.
   */
  let {
    panel,
    onPanel,
    onHide,
    onMinimize,
    onLeave,
    onDock,
    groups = PLAYER_GROUPS,
  }: {
    panel: PlayerPanel;
    onPanel: (panel: PlayerPanel) => void;
    onHide: () => void;
    onMinimize: () => void;
    /** ⤡: leaves the YouTube mode. */
    onLeave?: () => void;
    /** The regular window's "shrink to the bar", a bubble before the pills; none where it cannot. */
    onDock?: () => void;
    /** The pills, by glass bubble. */
    groups?: PlayerPanel[][];
  } = $props();

  const PILLS: Record<PlayerPanel, { icon: "lyrics" | "queue" | "search" | "settings"; label: () => string }> = {
    lyrics: { icon: "lyrics", label: () => t("tabLyrics") },
    queue: { icon: "queue", label: () => t("tabQueue") },
    search: { icon: "search", label: () => t("tabSearch") },
    key: { icon: "settings", label: () => t("keySettings") },
  };
  const bubbles = $derived(groups.map((group) => group.map((id) => ({ id, icon: PILLS[id].icon, label: PILLS[id].label() }))));
</script>

<div
  class="bar"
  style:height="{CHROME_ROW_HEIGHT}px"
  style:padding-left="{CHROME_LEADING_INSET}px"
  style:padding-right="{CHROME_TRAILING_INSET}px"
  style:padding-top="{CHROME_TOP_INSET}px"
  style:--btn-w="{CHROME_BUTTON.width}px"
  style:--btn-h="{CHROME_BUTTON.height}px"
  style:--btn-idle={CHROME_BUTTON_COLORS.idle}
  style:--btn-hover={CHROME_BUTTON_COLORS.hover}
  style:--btn-lit={CHROME_BUTTON_COLORS.lit}
  style:--btn-lit-fill={CHROME_BUTTON_COLORS.litFill}
  style:--btn-hover-fill={CHROME_BUTTON_COLORS.hoverFill}
  style:--bubble-pad-x="{CHROME_BUBBLE.paddingX}px"
  style:--bubble-pad-y="{CHROME_BUBBLE.paddingY}px"
  style:--bubble-fill="rgba(255,255,255,{CHROME_BUBBLE.fillOpacity})"
  style:--bubble-material="rgba(255,255,255,{CHROME_BUBBLE.materialOpacity})"
  style:--bubble-border-top={CHROME_BUBBLE.borderTop}
  style:--bubble-border-bottom={CHROME_BUBBLE.borderBottom}
  style:--bubble-border-w="{CHROME_BUBBLE.borderWidth}px"
  data-tauri-drag-region
>
  <div class="group">
    <button class="btn" type="button" onclick={onHide} aria-label={t("hideWindow")} title={t("hideWindow")} data-action="hideWindow">
      <Icon name="close" size={CHROME_BUTTON.iconSize} />
    </button>
    <button class="btn" type="button" onclick={onMinimize} aria-label={t("minimize")} title={t("minimize")} data-action="minimize">
      <Icon name="minimize" size={CHROME_BUTTON.iconSize} />
    </button>
    <!-- ⤡, arrows pointing in: leaving the mode shrinks the window back to the lyrics. The old slot
         here was "full screen"; a plain square would read as maximize, the opposite of what it does. -->
    {#if onLeave}
      <button class="btn" type="button" onclick={onLeave} aria-label={t("leavePlayer")} title={t("leavePlayer")} data-action="leavePlayer">
        <Icon name="collapse" size={CHROME_BUTTON.iconSize} />
      </button>
    {/if}
  </div>

  <div class="spacer" data-tauri-drag-region></div>

  {#if onDock}
    <!-- The old bar's layout selector kept its "dock" preset only: a bubble of its own, before 🔍. In
         the leading group a rectangle would read as the window's maximize. -->
    <div class="bubble">
      <button class="btn" type="button" onclick={onDock} aria-label={t("dock")} title={t("dock")} data-action="dock">
        <Icon name="dock" size={CHROME_BUTTON.iconSize} />
      </button>
    </div>
  {/if}

  <div class="tabs" role="tablist">
  {#each bubbles as group, index (index)}
    <div class="bubble">
      {#each group as entry (entry.id)}
        <button
          class="btn"
          class:lit={panel === entry.id}
          type="button"
          role="tab"
          aria-selected={panel === entry.id}
          aria-label={entry.label}
          title={entry.label}
          data-player-tab={entry.id}
          data-action={entry.id === "key" ? "keySettings" : undefined}
          onclick={() => onPanel(entry.id)}
        >
          <Icon name={entry.icon} size={CHROME_BUTTON.iconSize} />
        </button>
      {/each}
    </div>
  {/each}
  </div>
</div>

<style>
  .bar {
    position: absolute;
    inset: 0;
    display: flex;
    /* Centred inside the content area (38 − 8 of top = 30): the bubble (24 + 3 + 3) sets the row. */
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
  }

  .spacer {
    flex: 1;
    align-self: stretch;
    min-width: 8px;
  }

  .tabs {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  .group {
    display: flex;
    flex: none;
    gap: 2px;
  }

  /* `liquidGlassBubble` + `AlbumGlassSurface.chromeBubble`: blur, the weak white fill, an inner
     highlight on the top edge and a short shadow that lifts it off the tint. */
  .bubble {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    padding: var(--bubble-pad-y) var(--bubble-pad-x);
    border-radius: 999px;
    background: linear-gradient(var(--bubble-fill), var(--bubble-fill)), var(--bubble-material);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    box-shadow:
      inset 0 0.8px 0 rgba(255, 255, 255, 0.22),
      inset 0 -0.8px 0 rgba(255, 255, 255, 0.05),
      0 1px 4px rgba(0, 0, 0, 0.18);
  }
  /* The border is a 0.6 px ring cut by a mask: a border gradient under a translucent fill would
     show through the whole bubble. */
  .bubble::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    padding: var(--bubble-border-w);
    background: linear-gradient(to bottom, var(--bubble-border-top), var(--bubble-border-bottom));
    mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    -webkit-mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    mask-composite: exclude;
    -webkit-mask-composite: xor;
    pointer-events: none;
  }

  .btn {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--btn-w);
    height: var(--btn-h);
    padding: 0;
    border: 0;
    border-radius: 999px;
    color: var(--btn-idle);
    background: transparent;
    cursor: pointer;
    transition:
      color 120ms cubic-bezier(0.2, 0.8, 0.2, 1),
      background-color 120ms cubic-bezier(0.2, 0.8, 0.2, 1),
      transform 120ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .btn:hover {
    color: var(--btn-hover);
    background: var(--btn-hover-fill);
  }
  .btn:active {
    transform: scale(0.96);
  }
  /* Lit = full white on the capsule. Never a colour: the bar is neutral white. */
  .btn.lit {
    color: var(--btn-lit);
    background: var(--btn-lit-fill);
  }

  @media (prefers-reduced-motion: reduce) {
    .btn {
      transition: none;
    }
    .btn:active {
      transform: none;
    }
  }
</style>
