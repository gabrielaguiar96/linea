<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/InstrumentalDots.svelte -->
<script lang="ts">
  import { t } from "./i18n";
  import {
    INSTRUMENTAL_DOT_GAP,
    INSTRUMENTAL_DOT_SIZE,
    INSTRUMENTAL_SMOOTHING_MS,
    instrumentalFillProgress,
    instrumentalRowWidth,
  } from "./instrumental";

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

  const progress = $derived(instrumentalFillProgress(positionMs, startMs, endsAtMs));
</script>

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
  style:--dot="{size}px"
  style:--gap="{gap}px"
  style:--row="{rowWidth}px"
>
  {#if still}
    <div class="instr__row instr__row--still" aria-hidden="true">
      <span class="instr__dot"></span><span class="instr__dot"></span><span
        class="instr__dot"
      ></span>
    </div>
  {:else}
    <div
      class="instr__row"
      class:instr__row--ring={track === null}
      class:instr__row--disc={track !== null}
      style:--track={track ?? undefined}
      aria-hidden="true"
    >
      <span class="instr__dot"></span><span class="instr__dot"></span><span
        class="instr__dot"
      ></span>
    </div>
    <!-- A máscara cobre a FILEIRA INTEIRA (40pt na barra), não uma bolinha por vez: em
         50% ela para no meio da segunda bolinha, e é isso que faz a varredura
         ler como um fluxo só.
         A transição linear de 0.5s é a ponte entre os tiques do relógio (o
         nativo publica a ≤10 Hz; aqui o piso é o intervalo de 500ms da janela
         oculta, onde rAF não roda). Sem ela a varredura anda aos degraus. -->
    <div
      class="instr__sweep"
      aria-hidden="true"
      style:width="{rowWidth * progress}px"
      style:transition="width {INSTRUMENTAL_SMOOTHING_MS}ms linear"
    >
      <div class="instr__row instr__row--solid">
        <span class="instr__dot"></span><span class="instr__dot"></span><span
          class="instr__dot"
        ></span>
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
    gap: var(--gap);
    /* Largura FIXA: sem isto o flex encolheria as bolinhas dentro da máscara
       em vez de deixá-las serem cortadas por ela. */
    width: var(--row);
    flex: none;
  }

  .instr__dot {
    width: var(--dot);
    height: var(--dot);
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
