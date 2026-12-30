<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/ChromeBar.svelte (✕ esconde, — minimiza; à direita, o "sair do modo YouTube" ou o "dock" da janela comum, e as abas que trocam o painel entre letra, fila e busca (o ⚙ da chave saiu com a opção da chave), e a janela comum tem a fila e a 🔍; sem recado, marca de serviço, "Tocar no Linea", spinner nem auto-hide do dock; no redesenho, ícones de traço sem bolhas, numa barra de 48 px) -->
<script lang="ts" module>
  import type { PlayerPanel } from "./panels.svelte";
  /** The panels that take the lyrics' place, each a button that opens it and puts the lyrics back: ≡ and 🔍. */
  const GROUPS: Exclude<PlayerPanel, "lyrics">[][] = [["queue"], ["search"]];
</script>

<script lang="ts">
  import type { AccountButton } from "../home/home";
  import AccountMenu from "../home/AccountMenu.svelte";
  import type { Form, FormButtons } from "../lib/forms";
  import { t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";
  import { withKey } from "../lib/shortcuts";
  import StrokeIcon from "../lib/StrokeIcon.svelte";

  /**
   * The top bar of the redesign (spec 5.1), on every screen but the bar: ✕ and – on the left; on the right, "Music |
   * Video" where the song has a clip, the window's forms (one column, two columns, the bar; the one it is in is lit),
   * then the panel's tabs. With the clip it sits in its own rectangle above the video (`playerLayout().header`), never
   * over it; elsewhere it is the whole window's width, above the lyrics' rectangle (`RegularWindow.svelte`).
   *
   * Bare stroke icons (16 px, 1.6 wide, white 75%), no circle, no border, no glass bubble; what is lit has a white 16%
   * fill and 7 px corners. Every button keeps its `aria-label` and its `title`. It takes the height its parent gives
   * (`height: 100%`). The two groups sit in one wrapper 10 px in from each side, the bar's optical group (`top-bar`).
   * "Music | Video" is there at every width: its words closer to their edges in a narrow bar, and two icons under 380 px.
   * There the bar keeps every button too, each group (the window's, "Music | Video", the forms, the panels) apart from the
   * next by `--between`: the buttons are as wide as that leaves them, 30 px at 360 and 26 at 320, the narrowest window.
   * The buttons are 30 px apart centre to centre (`TOP_BAR.gap`). Each group of tabs is its own tablist.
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
    forms = null,
    viewAlpha = 1,
    searches = true,
    account,
    onSkip = undefined,
    panels = true,
    queue = true,
  }: {
    panel: PlayerPanel;
    onPanel: (panel: PlayerPanel) => void;
    onHide: () => void;
    onMinimize: () => void;
    /** To Linea's Home, with the music going on; none where it is already. */
    onHome?: () => void;
    /** The window's forms and what the song shows (`FormButtons`); none with nothing playing. */
    forms?: FormButtons | null;
    /** How much of "Music | Video" is seen, on the way to Home and back. */
    viewAlpha?: number;
    /** The 🔍: none at Home, which has the search's field in the bar. */
    searches?: boolean;
    /** Whose Home shows, and the way in or out; none elsewhere. */
    account?: AccountButton;
    /** Past the first opening's song. */
    onSkip?: () => void;
    /** The panels' tabs: none in the first opening. */
    panels?: boolean;
    /** ≡: none where the transport's row has it (`QueueButton.svelte`). */
    queue?: boolean;
  } = $props();

  const TABS: Record<Exclude<PlayerPanel, "lyrics">, { icon: "queue" | "search"; label: () => string }> = {
    queue: { icon: "queue", label: () => t("tabQueue") },
    search: { icon: "search", label: () => t("tabSearch") },
  };
  const FORMS: Record<Form, { icon: "oneColumn" | "twoColumns" | "dock"; action: string; label: () => string }> = {
    one: { icon: "oneColumn", action: "oneColumn", label: () => t("oneColumn") },
    two: { icon: "twoColumns", action: "twoColumns", label: () => t("twoColumns") },
    bar: { icon: "dock", action: "dock", label: () => t("dock") },
  };
  const HOME_GAP = 8;
  const VIEWS = [
    { id: "music", icon: "note", label: () => t("viewMusic") },
    { id: "video", icon: "clip", label: () => t("viewVideo") },
  ] as const;
</script>

<div
  class="bar"
  class:bar--player={searches}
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
      <button class="btn" type="button" onclick={onHide} aria-label={t("close")} title={t("close")} data-action="hideWindow">
        <StrokeIcon name="close" contrast="control" />
      </button>
      <button class="btn" type="button" onclick={onMinimize} aria-label={t("minimize")} title={t("minimize")} data-action="minimize">
        <StrokeIcon name="minimize" contrast="control" />
      </button>
      {#if onHome}
        <!-- Apart from the window's own two, as drawn (38 px centre to centre). -->
        <button class="btn" type="button" onclick={onHome} aria-label={t("home")} title={t("home")} data-action="home" style:margin-inline-start="{HOME_GAP}px">
          <StrokeIcon name="home" contrast="control" />
        </button>
      {/if}
    </div>

    <div class="spacer" data-tauri-drag-region></div>

    <div class="group">
      {#if onSkip}<button class="skip" type="button" data-action="onboardingSkip" data-contrast="control" onclick={onSkip}>{t("onboardingSkip")}</button>{/if}
      {#if forms?.view}
        <div class="views" role="group" aria-label={t("playerView")} style:opacity={viewAlpha < 1 ? viewAlpha : undefined} inert={viewAlpha < 1}>
          {#each VIEWS as view (view.id)}
            <button class="view" class:lit={forms.view === view.id} type="button" aria-pressed={forms.view === view.id} aria-label={view.label()} title={view.label()} data-view={view.id} onclick={() => forms.onPress(view.id)}>
              <span class="view__word" data-contrast="control">{view.label()}</span>
              <span class="view__icon"><StrokeIcon name={view.icon} size={14} contrast="control" /></span>
            </button>
          {/each}
        </div>
      {/if}
      {#if forms && forms.shown.length > 0}
        <div class="group forms">
          {#each forms.shown as form (form)}
            <button
              class="btn"
              class:lit={forms.at === form}
              type="button"
              aria-pressed={form === "bar" ? undefined : forms.at === form}
              aria-label={FORMS[form].label()}
              title={FORMS[form].label()}
              data-action={FORMS[form].action}
              onclick={() => forms.onPress(form)}
            >
              <StrokeIcon name={FORMS[form].icon} contrast="control" />
            </button>
          {/each}
        </div>
      {/if}
      {#each GROUPS.filter(([tab]) => panels && (tab === "queue" ? queue : searches)) as group (group[0])}
        <div class="group" role="tablist">
          {#each group.map((id) => ({ id, icon: TABS[id].icon, label: TABS[id].label() })) as tab (tab.id)}
            <button
              class="btn"
              class:lit={panel === tab.id}
              type="button"
              role="tab"
              aria-selected={panel === tab.id}
              aria-label={tab.label}
              title={panel === tab.id ? withKey(tab.label, "close") : tab.id === "search" ? withKey(tab.label, "search") : tab.label}
              data-player-tab={tab.id}
              onclick={() => onPanel(tab.id)}
            >
              <StrokeIcon name={tab.icon} contrast="control" />
            </button>
          {/each}
        </div>
      {/each}
      {#if account}<AccountMenu {...account} />{/if}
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
    width: var(--btn-width, var(--btn));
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
    outline-offset: 1px;
  }

  .skip {
    height: var(--btn);
    margin-inline-end: 6px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--btn-radius);
    color: var(--btn-color);
    background: transparent;
    font: inherit;
    font-size: 13px;
    font-weight: 550;
    cursor: pointer;
  }
  .skip:hover {
    color: var(--btn-lit-color);
  }
  .skip:focus-visible {
    outline-offset: 1px;
  }

  .bar {
    container-type: inline-size;
  }
  .views {
    display: flex;
    flex: none;
    margin-inline-end: 6px;
    padding: 2px;
    border-radius: 9px;
    background: rgba(0, 0, 0, 0.24);
  }
  .view {
    display: grid;
    place-items: center;
    height: 24px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--btn-radius);
    color: var(--btn-color);
    background: transparent;
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
    cursor: pointer;
  }
  .view.lit {
    color: var(--btn-lit-color);
    background: var(--btn-lit-fill);
  }
  .view:focus-visible {
    outline-offset: 1px;
  }
  .view__icon {
    display: none;
  }
  @container (max-width: 400px) {
    .views {
      margin-inline-end: 2px;
    }
    .view {
      padding: 0 5px;
    }
  }
  /* As wide as ten buttons leave each other, all of them there with nobody's transport for the queue to be by: 60 px of what is not one: the bar's two sides (20), the pill's (4), the house's gap (8), the
     two between the groups on the right (16) and what is left between the bar's two halves (12). Home's bar has the
     search's field between the two, and keeps its own. */
  @container (max-width: 379px) {
    .bar--player .bar__inner {
      --between: 8px;
      --btn-width: clamp(26px, calc((100cqw - 60px) / 10), 30px);
    }
    .bar--player .views,
    .bar--player .forms {
      margin-inline-end: var(--between);
    }
    .bar--player .view {
      width: var(--btn-width);
      padding: 0;
    }
    .bar--player .view__word {
      display: none;
    }
    .bar--player .view__icon {
      display: grid;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .btn {
      transition: none;
    }
  }
</style>
