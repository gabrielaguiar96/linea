<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/ChromeBar.svelte (✕ esconde, — minimiza; à direita, o "sair do modo YouTube" ou o "dock" da janela comum, e as abas que trocam o painel entre letra, fila e busca (o ⚙ da chave saiu com a opção da chave), e a janela comum tem a fila e a 🔍; sem recado, marca de serviço, "Tocar no Linea", spinner nem auto-hide do dock; no redesenho, ícones de traço sem bolhas, numa barra de 48 px) -->
<script lang="ts" module>
  /** What the panel shows: the pills' tabs. */
  export type PlayerPanel = "lyrics" | "queue" | "search";
  /** The YouTube mode's tabs: ♫ ≡, then 🔍. */
  export const PLAYER_GROUPS: PlayerPanel[][] = [["lyrics", "queue"], ["search"]];
  /**
   * The regular window's: ≡, then 🔍 (its lyrics are the window itself, so no ♫). "Shrink to the bar"
   * sits between the two where the window can shrink, as drawn (lote 1, frames 1 and 2: ≡ ▭ ⌕).
   */
  export const REGULAR_GROUPS: PlayerPanel[][] = [["queue"], ["search"]];
</script>

<script lang="ts">
  import { t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";

  /**
   * The top bar of the redesign (spec 5.1): ✕ and – on the left; on the right, the actions the window has,
   * then the panel's tabs. In the YouTube mode it sits in its own rectangle above the video
   * (`playerLayout().header`), never over it: "leave the mode", then ♫ ≡ 🔍. In the regular window it is
   * the whole window's width, above the lyrics' rectangle (`RegularWindow.svelte`): ≡, "shrink to the bar"
   * (`onDock`, where the window can shrink) and 🔍. "Shrink to the bar" follows the first group of tabs.
   *
   * Bare stroke icons (16 px, 1.6 wide, white 75%), no circle, no border, no glass bubble; the open
   * panel's tab is lit with a white 16% fill and 7 px corners. Every button keeps its `aria-label` and
   * its `title`. It takes the height its parent gives (`height: 100%`): 48 px in the regular window.
   * The two groups sit in one wrapper 10 px in from each side, the bar's optical group (`top-bar`). The
   * buttons are 30 px apart centre to centre (`TOP_BAR.gap`), and "leave the mode" 52 from the first tab,
   * as drawn. Each group of tabs is its own tablist.
   *
   * Dragging the bar moves the window: the bar, the wrapper and its spacer carry `data-tauri-drag-region`;
   * the buttons do not, so they click.
   */
  let {
    panel,
    onPanel,
    onHide,
    onMinimize,
    onHome,
    onLeave,
    onDock,
    groups = PLAYER_GROUPS,
  }: {
    panel: PlayerPanel;
    onPanel: (panel: PlayerPanel) => void;
    onHide: () => void;
    onMinimize: () => void;
    /** To Linea's Home, with the music going on; none where it is already. */
    onHome?: () => void;
    /** Leaves the YouTube mode. */
    onLeave?: () => void;
    /** The regular window's "shrink to the bar"; none where it cannot. */
    onDock?: () => void;
    /** The tabs, in order (one group per old bubble). */
    groups?: PlayerPanel[][];
  } = $props();

  const TABS: Record<PlayerPanel, { icon: "lyrics" | "queue" | "search"; label: () => string }> = {
    lyrics: { icon: "lyrics", label: () => t("tabLyrics") },
    queue: { icon: "queue", label: () => t("tabQueue") },
    search: { icon: "search", label: () => t("tabSearch") },
  };
</script>

<div
  class="bar"
  style:--btn={`${TOP_BAR.button}px`}
  style:--btn-color={TOP_BAR.color}
  style:--btn-lit-color={TOP_BAR.activeColor}
  style:--btn-lit-fill={TOP_BAR.activeFill}
  style:--btn-radius={`${TOP_BAR.activeRadius}px`}
  style:--btn-gap={`${TOP_BAR.gap}px`}
  data-tauri-drag-region
>
  <div class="bar__inner" style:margin="0 {TOP_BAR.padX}px" data-optic="top-bar" data-tauri-drag-region>
    <div class="group">
      <button class="btn" type="button" onclick={onHide} aria-label={t("hideWindow")} title={t("hideWindow")} data-action="hideWindow">
        <StrokeIcon name="close" contrast="control" />
      </button>
      <button class="btn" type="button" onclick={onMinimize} aria-label={t("minimize")} title={t("minimize")} data-action="minimize">
        <StrokeIcon name="minimize" contrast="control" />
      </button>
      {#if onHome}
        <!-- Apart from the window's own two, as drawn (38 px centre to centre). -->
        <button class="btn" type="button" onclick={onHome} aria-label={t("home")} title={t("home")} data-action="home" style:margin-inline-start="8px">
          <StrokeIcon name="home" contrast="control" />
        </button>
      {/if}
    </div>

    <div class="spacer" data-tauri-drag-region></div>

    <div class="group">
      {#if onLeave}
        <!-- Arrows pointing out (↗↙), as drawn. It stands apart from the tabs (`TOP_BAR.leaveGap`). -->
        <button
          class="btn"
          type="button"
          onclick={onLeave}
          aria-label={t("leavePlayer")}
          title={t("leavePlayer")}
          data-action="leavePlayer"
          style:margin-inline-end="{TOP_BAR.leaveGap - TOP_BAR.gap}px"
        >
          <StrokeIcon name="leave" contrast="control" />
        </button>
      {/if}
      {#each groups as group, groupIndex (groupIndex)}
        <div class="group" role="tablist">
          {#each group.map((id) => ({ id, icon: TABS[id].icon, label: TABS[id].label() })) as tab (tab.id)}
            <button
              class="btn"
              class:lit={panel === tab.id}
              type="button"
              role="tab"
              aria-selected={panel === tab.id}
              aria-label={tab.label}
              title={tab.label}
              data-player-tab={tab.id}
              onclick={() => onPanel(tab.id)}
            >
              <StrokeIcon name={tab.icon} contrast="control" />
            </button>
          {/each}
        </div>
        {#if groupIndex === 0 && onDock}
          <button class="btn" type="button" onclick={onDock} aria-label={t("dock")} title={t("dock")} data-action="dock">
            <StrokeIcon name="dock" contrast="control" />
          </button>
        {/if}
      {/each}
    </div>
  </div>
</div>

<style>
  .bar {
    position: absolute;
    inset: 0;
    display: flex;
    box-sizing: border-box;
  }

  .bar__inner {
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
    height: 100%;
  }

  .spacer {
    flex: 1;
    align-self: stretch;
    min-width: 8px;
  }

  .group {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--btn-gap);
  }

  .btn {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--btn);
    height: var(--btn);
    padding: 0;
    border: 0;
    border-radius: var(--btn-radius);
    color: var(--btn-color);
    background: transparent;
    cursor: pointer;
    transition:
      color 120ms cubic-bezier(0.2, 0.8, 0.2, 1),
      background-color 120ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .btn:hover {
    color: var(--btn-lit-color);
  }
  /* The open panel: full white on the 16% fill. Never a colour: the bar is neutral white. */
  .btn.lit {
    color: var(--btn-lit-color);
    background: var(--btn-lit-fill);
  }
  .btn:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 1px;
  }

  @media (prefers-reduced-motion: reduce) {
    .btn {
      transition: none;
    }
  }
</style>
