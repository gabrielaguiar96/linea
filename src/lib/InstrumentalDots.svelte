<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/InstrumentalDots.svelte -->
<script lang="ts">
  import { t } from "./i18n";
  import {
    INSTRUMENTAL_DOT_GAP,
    INSTRUMENTAL_DOT_SIZE,
    instrumentalFillProgress,
    instrumentalRowWidth,
  } from "./instrumental";
  import { wholePixels } from "./transport";

  /**
   * As bolinhas do instrumental, estilo Apple Music.
   *
   * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/InstrumentalDotsView.swift`.
   *
   * Três bolinhas que ENCHEM DA ESQUERDA PARA A DIREITA conforme a reprodução
   * cruza o vão instrumental (`startMs` → o próximo vocal, `endsAtMs`), as três
   * cheias exatamente quando a voz volta: um aviso calmo de progresso rumo à
   * linha.
   *
   * O preenchimento é UMA varredura contínua — uma fileira sólida revelada da
   * esquerda para a direita por uma máscara que cresce sobre uma fileira de
   * anéis vazios — para ler como um fluxo único, e não como três enchimentos
   * separados (dono ao vivo 2026-07-18: pediu esquerda-para-direita, e o
   * enchimento por bolinha de baixo para cima ficou chapado).
   *
   * NÃO vire isto em piscar, em fade nem em vertical: este desenho foi
   * aprovado ao vivo assim, e mudá-lo é regressão.
   *
   * `endsAtMs == null` (o outro, ou uma fileira que ainda não é a atual) mostra
   * bolinhas estáticas. `prefers-reduced-motion` idem.
   *
   * `size` e `gap`: os da barra por omissão (os do Swift); a letra passa os
   * seus (`INSTRUMENTAL_LYRIC_DOTS`, como no desenho). A máscara anda sobre a
   * fileira inteira em qualquer tamanho.
   *
   * `track`: o que fica sob a máscara. `null` (a barra) são os anéis vazios;
   * um número é um disco de branco com essa opacidade (a letra, como no
   * desenho do lote 2). A varredura é a mesma nos dois.
   */

  let {
    /** Começo do vão (ms) — onde a varredura começa. */
    startMs,
    /** Ms absolutos do próximo vocal (fim do vão); `null` = sem alvo. */
    endsAtMs = null,
    /** Posição interpolada da faixa (`playhead.interpolatedPositionMs`). */
    positionMs = 0,
    /**
     * Força o ramo de movimento reduzido. Existe porque o rig precisa
     * capturar `instrumental-panel-reducemotion.png`, e uma `@media` pura não
     * pode ser forçada de fora — é o mesmo papel do `_accessibilityReduceMotion`
     * no rig do Swift. `null` = obedecer ao sistema.
     */
    reduceMotion = null,
    /** O diâmetro de uma bolinha (px). */
    size = INSTRUMENTAL_DOT_SIZE,
    /** O vão entre duas bolinhas (px). */
    gap = INSTRUMENTAL_DOT_GAP,
    /** A bolinha ainda não cheia: `null` = anel vazio; um número = disco de branco com essa opacidade. */
    track = null,
    /** A fileira arrasta a janela; numa linha que busca, o toque é dela. */
    drag = true,
    /** Onde a fileira está a caminho de outra forma da janela (`rowShift`): um `transform`; ausente, parada. */
    shift = undefined,
    /** Quanto a fileira desce na linha e quanto sobra embaixo (px): a linha tem a mesma altura com bolinhas de qualquer tamanho a caminho da barra. */
    above = 0,
    below = 0,
  }: {
    startMs: number;
    endsAtMs?: number | null;
    positionMs?: number;
    reduceMotion?: boolean | null;
    size?: number;
    gap?: number;
    track?: number | null;
    drag?: boolean;
    shift?: string;
    above?: number;
    below?: number;
  } = $props();

  /** A fileira inteira: derivada, para a máscara nunca desencontrar das bolinhas. */
  const rowWidth = $derived(instrumentalRowWidth(size, gap));

  const REDUCE_MOTION_QUERY = "(prefers-reduced-motion: reduce)";

  /**
   * Lido JÁ na criação, e não só dentro do `$effect`: o efeito roda DEPOIS da
   * primeira pintura, então começar em `false` daria a quem pediu movimento
   * reduzido justamente o quadro de varredura que ele pediu para não ver.
   * O `$effect` abaixo continua existindo para RESSINCRONIZAR e para ouvir a
   * troca da preferência com o painel aberto.
   */
  let systemReduceMotion = $state(
    typeof window !== "undefined" && window.matchMedia(REDUCE_MOTION_QUERY).matches,
  );

  $effect(() => {
    const query = window.matchMedia(REDUCE_MOTION_QUERY);
    systemReduceMotion = query.matches;
    const onChange = (event: MediaQueryListEvent) => {
      systemReduceMotion = event.matches;
    };
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  });

  /**
   * Sem alvo não há para onde progredir, e com movimento reduzido não se
   * anima: nos dois casos o desenho é OUTRO (bolinhas cheias e opacas), não o
   * mesmo desenho com a animação desligada.
   */
  const still = $derived((reduceMotion ?? systemReduceMotion) || endsAtMs === null);

  /** Em pixels inteiros da tela: a máscara é cortada num deles de qualquer jeito, e assim a página só muda quando a varredura anda. */
  const progress = $derived(wholePixels(instrumentalFillProgress(positionMs, startMs, endsAtMs), rowWidth * devicePixelRatio));
</script>

<!-- As medidas vão em cada elemento, e nunca numa variável CSS: a caminho da barra são outras a cada quadro (AGENTS.md). -->
{#snippet dots()}
  {#each { length: 3 }}<span class="instr__dot" style:width="{size}px" style:height="{size}px"></span>{/each}
{/snippet}

<!-- O arrasto da janela: a fileira não rola, não arrasta e não clica — e as
     linhas de letra em volta levam o mesmo atributo. -->
<div
  class="instr"
  role="img"
  aria-label={t("instrumental")}
  data-tauri-drag-region={drag ? "" : undefined}
  style:width="{rowWidth}px"
  style:height="{size}px"
  style:transform={shift}
  style:margin-block="{above}px {below}px"
>
  {#if still}
    <div class="instr__row instr__row--still" style:gap="{gap}px" style:width="{rowWidth}px" aria-hidden="true">
      {@render dots()}
    </div>
  {:else}
    <div
      class="instr__row"
      class:instr__row--ring={track === null}
      class:instr__row--disc={track !== null}
      style:--track={track ?? undefined}
      style:gap="{gap}px"
      style:width="{rowWidth}px"
      aria-hidden="true"
    >
      {@render dots()}
    </div>
    <!-- A máscara cobre a FILEIRA INTEIRA (40pt na barra), não uma bolinha por vez: em
         50% ela para no meio da segunda bolinha, e é isso que faz a varredura
         ler como um fluxo só.
         Sem transição: o relógio acorda a página a cada pixel que ela anda (`nextChange`). -->
    <div
      class="instr__sweep"
      aria-hidden="true"
      style:width="{rowWidth * progress}px"
    >
      <div class="instr__row instr__row--solid" style:gap="{gap}px" style:width="{rowWidth}px">
        {@render dots()}
      </div>
    </div>
  {/if}
</div>

<style>
  .instr {
    position: relative;
    flex: none;
    /* O `LazyVStack(alignment: .center)` do nativo centraliza de graça; o CSS
       não. A coluna da letra (`.pfb__scroller`) é `flex-direction: column` sem
       `align-items`, e uma fileira de 40px encostaria na ESQUERDA da coluna.
       `margin-inline: auto` centraliza nos três enquadramentos possíveis
       (filha do flex, do grid, ou bloco dentro do `<p>` da linha). */
    margin-inline: auto;
  }

  .instr__row {
    position: absolute;
    inset: 0 auto 0 0;
    display: flex;
    align-items: center;
    /* Largura FIXA (no próprio elemento, como o vão): sem isto o flex encolheria as bolinhas dentro da máscara
       em vez de deixá-las serem cortadas por ela. */
    flex: none;
  }

  .instr__dot {
    flex: none;
    border-radius: 50%;
    /* `strokeBorder` do SwiftUI desenha PARA DENTRO do quadro: com
       `content-box` a bolinha de anel sairia com 13px em vez de 10. */
    box-sizing: border-box;
  }

  /* Sem alvo / movimento reduzido: bolinhas cheias a 50%. */
  .instr__row--still .instr__dot {
    background: rgba(255, 255, 255, 0.5);
  }

  /* Camada de baixo: o anel vazio (a barra)… */
  .instr__row--ring .instr__dot {
    border: 1.5px solid rgba(255, 255, 255, 0.3);
  }

  /* …ou o disco esmaecido (a letra, `track`). */
  .instr__row--disc .instr__dot {
    background: rgba(255, 255, 255, var(--track));
  }

  /* Camada de cima: a fileira sólida, revelada pela máscara. */
  .instr__row--solid .instr__dot {
    background: rgb(255, 255, 255);
  }

  .instr__sweep {
    position: absolute;
    inset: 0 auto 0 0;
    overflow: hidden;
  }
</style>
