// Origem: lyric-overlay-plus 346c2e17:src/lib/autoCompact.ts
/**
 * Auto-compactar a JANELA quando a faixa não tem letra.
 *
 * GÊMEO: `PanelAutoCompact` (Swift).
 *
 * Sem letra o painel é um mini-player, e a janela encolhe para o conteúdo —
 * "centralizar o conteúdo num lençol de vidro de 600pt continuava horrível"
 * (dono, 2026-07-07). A UI web ficava no mesmo tamanho, com o mar de vidro.
 *
 * Duas regras que não são óbvias e por isso são testadas:
 * 1. A FILA aberta cancela o compacto — ela precisa da altura, mesmo sem letra.
 * 2. O DOCK não compacta: ele já é o formato menor, e encolher para 320×590 o
 *    faria CRESCER.
 */

/** O mini-player canônico: a janela É o player (capa full-bleed 320 + controles). */
export const COMPACT_SIZE = { width: 320, height: 590 } as const;

/**
 * O intervalo em que o estado chega à UI: espelha o `TICK` de `src-tauri/src/app_state.rs` (250 ms).
 */
export const STATE_TICK_MS = 250;

/**
 * O `.none` (ou o "nada tocando") transitório de uma troca de faixa não pode bombear a janela. O estado
 * chega em tiques de `STATE_TICK_MS`: um intervalo sem faixa mais curto que um tique pode ficar visível
 * para a UI por até dois tiques (o tique que o vê começar e o seguinte, que ainda não viu a faixa nova).
 * Por isso a espera é dois tiques mais 100 ms de folga (600 ms); com 350 ms, menos que dois tiques, uma
 * troca de faixa por um instante de nada redimensionava a janela.
 */
export const COMPACT_DEBOUNCE_MS = 2 * STATE_TICK_MS + 100;

/** Quer compactar agora? */
export function wantsCompact(lyricsPhase: string, queueOpen: boolean, isDock: boolean): boolean {
  if (isDock) return false;
  return lyricsPhase === "none" && !queueOpen;
}

/**
 * O tamanho a aplicar para um preset enquanto está sem letra.
 *
 * `compactPresetSize`: uma e duas colunas viram o canônico, o dock continua
 * dock. Clicar num preset sem letra na tela abria o mar de vidro justamente
 * porque a UI web aplicava o preset cheio.
 */
export function compactPresetSize(
  preset: string,
  presetSize: { width: number; height: number },
  semLetra: boolean,
): { width: number; height: number } {
  if (!semLetra || preset === "dock") return presetSize;
  return { ...COMPACT_SIZE };
}

/**
 * O frame de restauração ainda vale?
 *
 * Só se a janela AINDA está do tamanho que nós aplicamos. Se o dono
 * redimensionou enquanto compacto, o tamanho dele vence e a restauração é
 * descartada — "respeita o usuário", diz o gêmeo.
 */
export function restoreStillValid(
  atual: { width: number; height: number },
  compactoQueAplicamos: { width: number; height: number } | null,
): boolean {
  if (compactoQueAplicamos === null) return false;
  // ±2 px: at a fractional display scale (125 %, 150 %) the window reports the size rounded.
  return (
    Math.abs(atual.width - compactoQueAplicamos.width) <= 2 &&
    Math.abs(atual.height - compactoQueAplicamos.height) <= 2
  );
}
