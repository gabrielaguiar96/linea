// Origem: lyric-overlay-plus 346c2e17:src/lib/motion.ts
/**
 * Os tokens de MOVIMENTO, portados de `Motion/MotionTokens.swift`.
 *
 * Por que existe: o Swift tem um módulo inteiro de movimento — oito arquivos,
 * oito molas nomeadas e ~quinze durações nomeadas, cada uma com o motivo
 * escrito. A UI web tinha animação (há `transition:` e `@keyframes` nos
 * componentes), mas os NÚMEROS eram literais escolhidos caso a caso. Movimento
 * existia; não era o MESMO movimento, e não havia como mantê-lo assim.
 *
 * As durações são copiadas VERBATIM. As molas viram `cubic-bezier`, e essa
 * conversão merece explicação — ver `springToCubicBezier`.
 */

/** Uma mola do SwiftUI: `response`, `dampingFraction`, `blendDuration`. */
export interface SpringToken {
  response: number;
  dampingFraction: number;
  blendDuration: number;
}

/**
 * As oito molas do gêmeo, com os comentários que explicam por que cada uma tem
 * o valor que tem. Não são gosto: várias foram ajustadas por relato do dono.
 */
export const SPRING = {
  press: { response: 0.3, dampingFraction: 0.7, blendDuration: 0.0 },
  snappy: { response: 0.35, dampingFraction: 0.82, blendDuration: 0.1 },
  smooth: { response: 0.5, dampingFraction: 0.86, blendDuration: 0.15 },
  gentle: { response: 0.6, dampingFraction: 0.9, blendDuration: 0.2 },
  bouncy: { response: 0.4, dampingFraction: 0.55, blendDuration: 0.0 },
  /** Troca de preset pelo seletor. O dono pediu mais LENTO em 2026-07-19. */
  morph: { response: 0.95, dampingFraction: 0.9, blendDuration: 0.0 },
  /** Revelação do herói: mais densa que o morph — o gesto é o protagonista. */
  heroReveal: { response: 0.65, dampingFraction: 0.88, blendDuration: 0.0 },
  /** Reordenar a fila: rápida e MUITO amortecida; uma mola macia deixava as
   *  linhas "assentando" ~0,5 s depois do solte, e isso lia como travamento. */
  crisp: { response: 0.15, dampingFraction: 0.96, blendDuration: 0.0 },
} as const satisfies Record<string, SpringToken>;

/** As durações, em SEGUNDOS, verbatim do gêmeo. */
export const DURATION = {
  hover: 0.12,
  lyricWordHighlight: 0.1,
  lyricScroll: 0.25,
  /** Mergulho curto na troca de faixa: paleta velha → escuro enquanto a capa
   *  nova baixa. Escuro, não cinza — o cinza lia como flash. */
  paletteHoldFade: 0.18,
  paletteCrossfade: 0.55,
  /** Moldura da janela na troca de preset (o dono achou 0,68 rápido demais). */
  windowFrame: 0.95,
  windowFrameReduced: 0.28,
  resizeCurtainLinger: 0.12,
  backdropStagger: 0.12,
  loadingPulse: 0.6,
  loadingPulseStagger: 0.18,
  loadingShimmer: 1.2,
  /** Quadros de SEGUIR da faixa acoplada: curtos de propósito — eles chegam na
   *  cadência de 500 ms enquanto o dono pode estar arrastando a janela, e uma
   *  animação longa leria como elástico. */
  attachedFollow: 0.18,
  spaceSwitchFade: 0.12,
} as const;

/**
 * A mola em forma de `cubic-bezier`.
 *
 * O CSS não tem molas de verdade, então a conversão é uma APROXIMAÇÃO — e o
 * jeito honesto de aproximar é pela física da mola, não por um par de números
 * escolhido a olho.
 *
 * `response` é o período natural: ω = 2π / response. `dampingFraction` é ζ.
 * Uma mola criticamente amortecida (ζ ≥ 1) não passa do alvo e se parece com
 * um ease-out forte; quanto menor o ζ, mais ela ultrapassa e volta — e isso o
 * `cubic-bezier` não consegue fazer (a curva é monotônica em y). Então:
 *
 * - o primeiro ponto de controle sai do amortecimento: mais amortecida
 *   arranca mais rápido;
 * - o segundo fica perto de 1 para a chegada ser suave;
 * - o OVERSHOOT de uma mola pouco amortecida (`bouncy`) é o que se perde. Onde
 *   ele importa, use uma animação por quadros-chave, não esta função.
 *
 * A DURAÇÃO equivalente também sai da física: uma mola leva ~4/(ζω) para
 * assentar, limitada para não virar animação eterna.
 */
export function springToCubicBezier(token: SpringToken): { css: string; durationS: number } {
  const zeta = Math.max(0.05, token.dampingFraction);
  const omega = (2 * Math.PI) / Math.max(0.01, token.response);
  // Tempo de assentamento: 4 constantes de tempo, com teto para o caso
  // subamortecido não produzir uma animação de vários segundos.
  const assentamento = Math.min(4 / (zeta * omega), 1.2);
  const durationS = Number((assentamento + token.blendDuration).toFixed(3));

  // Mais amortecida = arranque mais decidido; menos = arranque mais suave.
  const x1 = Number(Math.min(0.6, Math.max(0.1, 0.55 - zeta * 0.45)).toFixed(3));
  const y1 = Number(Math.min(1, Math.max(0, zeta * 0.9)).toFixed(3));
  return { css: `cubic-bezier(${x1}, ${y1}, 0.2, 1)`, durationS };
}

/**
 * `LineaMotion.Reduce`: com movimento reduzido, tudo vira 0,01 s.
 *
 * O gêmeo NÃO desliga a animação — ele a encurta para quase zero, de modo que
 * o estado final continua sendo aplicado pelo mesmo caminho. Desligar mudaria
 * o código que roda; encurtar muda só o tempo.
 */
export const REDUCED_S = 0.01;

export function reduceDuration(durationS: number, reduceMotion: boolean): number {
  return reduceMotion ? REDUCED_S : durationS;
}

/** `windowFrameDuration`: a moldura da janela tem duração própria no reduzido. */
export function windowFrameDuration(reduceMotion: boolean): number {
  return reduceMotion ? DURATION.windowFrameReduced : DURATION.windowFrame;
}

/** Em milissegundos, para quem agenda com `setTimeout`. */
export function ms(seconds: number): number {
  return Math.round(seconds * 1000);
}
