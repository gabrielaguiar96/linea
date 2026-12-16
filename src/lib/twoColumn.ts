// Origem: lyric-overlay-plus 346c2e17:src/lib/twoColumn.ts
/**
 * Quando a janela passa da coluna para o lado a lado: o progresso do antigo morph de 1 para 2 colunas,
 * que hoje só decide a superfície (`surfaceFor`: `wide` depois da metade do vão, 750). O morph em si
 * saiu no redesenho de 2026-12-16: a troca é um fade curto (`SWITCH_MS`), e as disposições são
 * `columnLayout` e `wideLayout` (`playingLayout.ts`).
 *
 * GÊMEO EM RUST: `src-tauri/src/overlay/policy/playing_morph.rs`, que porta a decisão. Os testes usam
 * números ABSOLUTOS, nunca as constantes do módulo: um limiar escrito 640 contra os 700 reais já passou
 * verde por estar escrito em termos da própria constante.
 */

import { WIDTH_TWO_COLUMN_MIN } from "./design";

/** A largura EXTRA, além do limiar, que completa o morph (curta: o preset de 820 é 2 colunas puras). */
export const MORPH_DRAG_SPAN = 100;

/** `PlayingSurfaceGeometry.smoothstep` — c²(3-2c), com c saturado em [0,1]. */
export function smoothstep(t: number): number {
  const c = Math.max(0, Math.min(1, t));
  return c * c * (3 - 2 * c);
}

/**
 * O progresso do morph, de 0 (1 coluna pura) a 1 (2 colunas puras).
 * `PlayingSurfaceGeometry.widthMorphProgress`.
 *
 * É função SÓ da largura, e é o MESMO ao vivo e assentado (owner 2026-07-19):
 * cortar no meio do arrasto e redimensionar ao soltar dava trava ao vivo
 * seguida de salto na largada. Consequência para a UI web: dá para calcular
 * daqui, sem estado nenhum de arrasto.
 */
export function twoColumnProgress(width: number): number {
  const span = Math.max(1, MORPH_DRAG_SPAN);
  if (width <= WIDTH_TWO_COLUMN_MIN) return 0;
  if (width >= WIDTH_TWO_COLUMN_MIN + span) return 1;
  return smoothstep((width - WIDTH_TWO_COLUMN_MIN) / span);
}
