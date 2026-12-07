<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/LyricsStates.svelte -->
<script lang="ts">
  import { t } from "./i18n";
  import {
    LOADING_BAR_GAP,
    LOADING_BAR_MAX_WIDTH,
    LOADING_BARS,
    LOADING_COLUMN_MAX_WIDTH,
    LOADING_PADDING_X,
    LOADING_SHIMMER_MS,
    LOADING_SHIMMER_TRAVEL,
    type LyricsPhase,
    lyricsState,
    NO_LYRICS_COPY,
    type NoLyricsCause,
  } from "./lyricsPhase";

  /**
   * Os estados da letra que NÃO são letra: procurando, sem letra (com a causa)
   * e o ocioso.
   *
   * GÊMEOS EM SWIFT:
   * - `floating-native/Sources/LineaFloating/FloatingNowPlayingLoadingView.swift`
   *   (as três barras redigidas com o brilho deslizante)
   * - `floating-native/Sources/LineaFloating/FloatingNoLyricsView.swift`
   *   (o glifo + a cópia por causa + "Tentar de novo")
   * - `floating-native/Sources/LineaFloating/FloatingLyricsPanel.swift`
   *   (`lyricsBody`, a escolha — portada em `lyricsPhase.ts`)
   *
   * Ocupa a MESMA região que a letra ocuparia (o painel entre a barra de cromo
   * e o rodapé), e desenha NADA quando há letra ou quando não há faixa: no
   * nativo esses ramos são `Color.clear` — o cromo do player fica, só o painel
   * troca ("Reading B").
   *
   * O `LineaSpinner` (o arco puro de 22pt) NÃO entra aqui: o `.resolving` do
   * painel de letra são as barras redigidas, não um spinner. O arco é dos
   * estados da BUSCA (`SearchBodyView`, `SearchResultsList`).
   */

  let {
    phase,
    cause = "track",
    hasTrack,
    lineCount = 0,
    onRetry,
  }: {
    phase: LyricsPhase;
    cause?: NoLyricsCause;
    hasTrack: boolean;
    /**
     * Quantas linhas estão na tela. HAVENDO LINHAS este componente some, e é
     * assim que um veredito "none" atrasado da faixa anterior não apaga a
     * letra boa da atual. Default 0 para o caso de o pai já ter feito o gate.
     */
    lineCount?: number;
    /** `model.onLyricsRefetch`. Ausente = sem botão, como no Swift. */
    onRetry?: () => void;
  } = $props();

  const state = $derived(lyricsState({ phase, cause, lineCount, hasTrack }));
  const copy = $derived(state.kind === "noLyrics" ? NO_LYRICS_COPY[state.cause] : null);
</script>

{#if state.kind === "loading"}
  <!-- Barras redigidas. Tudo aqui é inerte, então a janela arrasta por cima. -->
  <div
    class="ls ls--loading"
    style:gap="{LOADING_BAR_GAP}px"
    style:padding="0 {LOADING_PADDING_X}px"
    style:max-width="{LOADING_COLUMN_MAX_WIDTH}px"
    style:--shimmer-ms="{LOADING_SHIMMER_MS}ms"
    style:--shimmer-travel="{LOADING_SHIMMER_TRAVEL}px"
    data-tauri-drag-region
  >
    {#each LOADING_BARS as bar, index (index)}
      <div
        class="ls__bar"
        style:height="{bar.height}px"
        style:max-width="{LOADING_BAR_MAX_WIDTH * bar.widthFactor}px"
        data-tauri-drag-region
      >
        <!-- O degradê tem a LARGURA DA BARRA e desliza ±80px em torno do
             centro (`offset(x: phase * 160 - 80)`). Alargá-lo para "cobrir"
             as pontas mudaria o desenho: no nativo sobra mesmo uma tira sem
             brilho nos extremos do ciclo. -->
        <span class="ls__shimmer"></span>
      </div>
    {/each}
  </div>
{:else if state.kind === "noLyrics" && copy}
  <div class="ls ls--none" data-tauri-drag-region>
    <!-- FALTA O GLIFO (`copy.icon`, 30pt, `Text.tertiary`). `icons.ts` é
         GERADO por `scripts/generate-icons.mjs` e não tem nem
         `text.badge.xmark` nem `wifi.slash` — os dois equivalentes do Phosphor
         (`text-align-left` + badge, `wifi-slash`) precisam entrar no gerador.
         Desenhar aqui à mão é o caminho que já custou três rodadas e saiu com
         o traço grosso; e reusar o `lyrics` que existe é a nota musical
         cortada que o dono vetou em 2026-07-04. Até lá, o estado sai só com a
         cópia — falta declarada, não disfarçada. -->
    <div class="ls__text" data-tauri-drag-region>
      <p class="ls__title" data-tauri-drag-region>{t(state.kind === "noLyrics" && state.cause === "stalled" ? "stalledTitle" : "noLyricsTitle")}</p>
      {#if copy.detail}
        <p class="ls__detail" data-tauri-drag-region>{t("stalledDetail")}</p>
      {/if}
    </div>
    <!-- Sem `data-tauri-drag-region` no botão: o arrasto engoliria o clique. -->
    {#if copy.retry && onRetry}
      <button class="ls__retry" type="button" onclick={onRetry}>{t("retry")}</button>
    {/if}
  </div>
{/if}

<style>
  /* Os dois estados centralizam no painel inteiro (`Spacer(minLength: 0)` em
     cima e embaixo, `.frame(maxWidth:.infinity, maxHeight:.infinity)`). */
  .ls {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    box-sizing: border-box;
  }

  .ls--loading {
    /* `.frame(maxWidth: lyricsColumnMaxWidth, alignment: .center)`. */
    margin: 0 auto;
  }

  .ls__bar {
    position: relative;
    width: 100%;
    /* As barras são centradas; num painel estreito as três encostam nas
       margens e ficam do mesmo tamanho — é o que o nativo faz. */
    margin: 0 auto;
    border-radius: 8px;
    /* base redigida */
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }

  .ls__shimmer {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to right,
      rgba(255, 255, 255, 0) 0%,
      rgba(255, 255, 255, 0.2) 50%,
      rgba(255, 255, 255, 0) 100%
    );
    animation: ls-shimmer var(--shimmer-ms) ease-in-out infinite;
  }

  /* Um ciclo COMPLETO por período, começando no centro — é a fase do
     `sin(t / 1.2 × 2π)` do nativo. A versão antiga do Swift reavaliava a fase
     uma vez por ciclo e o brilho TELEPORTAVA (revisão do dono, 2026-07-04);
     em CSS o equivalente do defeito seria animar em passos (`steps()`) ou
     escolher um período que não seja o do token. */
  @keyframes ls-shimmer {
    0% {
      transform: translateX(0);
    }
    25% {
      transform: translateX(var(--shimmer-travel));
    }
    75% {
      transform: translateX(calc(-1 * var(--shimmer-travel)));
    }
    100% {
      transform: translateX(0);
    }
  }

  /* `reduceMotion`: sem varredura, preenchimento estático um pouco mais claro
     por cima da base (0.10 + 0.06), nunca a barra parada com o degradê. */
  @media (prefers-reduced-motion: reduce) {
    .ls__shimmer {
      animation: none;
      transform: none;
      background: rgba(255, 255, 255, 0.06);
    }
  }

  /* `VStack(spacing: 14)`. */
  .ls--none {
    gap: 14px;
    text-align: center;
    /* `LineaDesign.Text.tertiary` — a tinta do glifo, herdada aqui para quando
       ele existir; hoje só a sublinha usa esse mesmo 0.40. */
    color: rgba(255, 255, 255, 0.4);
  }

  /* `VStack(spacing: 4)` do bloco de texto. */
  .ls__text {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ls__title {
    margin: 0;
    font-size: 14px;
    font-weight: 400;
    /* `LineaDesign.Text.secondary` */
    color: rgba(255, 255, 255, 0.64);
  }

  .ls__detail {
    margin: 0;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.4);
  }

  /* A cápsula compartilhada de toda falha recuperável (`RetryButton`,
     `SearchResultsList.swift:264-277`): `Text.controlLabel` sobre
     `Surface.controlFill`, padding h 14 / v 6.
     12px = `.callout`: é a única conversão MEDIDA do repositório
     (`HOME_FONT.callout`, aferida no rig a 2× e testada), e bate com a tabela
     do macOS. `SearchBody.svelte` desenha esta MESMA cápsula em 13px, de um
     "≈13pt" que não vem de medição nenhuma — os dois têm de convergir.
     `font-family: inherit` porque `<button>` não herda a fonte: sem isto a
     cápsula sai na fonte de UI do navegador, não na Inter. */
  .ls__retry {
    padding: 6px 14px;
    border: 0;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: rgba(255, 255, 255, 0.85);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
</style>
