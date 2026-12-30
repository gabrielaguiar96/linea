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
 * 2. O DOCK não compacta: ele já é o formato menor, e encolher para o mini-player o
 *    faria CRESCER.
 */

type Size = { width: number; height: number };

/**
 * The mini-player's fixed sizes, each its content's (owner, 2026-12-23: 320 × 528 on every screen left the
 * bottom empty): nothing playing, no lyrics, `open`, the one with room for a panel (the search or the
 * queue), and `stalled`, with room for the "Try again" pill and the drawn air under it (`NO_LYRICS.progressGap`).
 */
export const COMPACT_SIZES = {
  idle: { width: 320, height: 252 },
  nolyrics: { width: 320, height: 488 },
  open: { width: 320, height: 528 },
  stalled: { width: 320, height: 539 },
} as const;

/** The mini-player's size for what it shows: `stalled` with lyrics that did not load on the no-lyrics screen, whatever is open there; `open` with a panel. */
export function compactSize(input: { surface: "idle" | "nolyrics"; panelOpen: boolean; stalled: boolean }): Size {
  if (input.surface === "nolyrics" && input.stalled) return { ...COMPACT_SIZES.stalled };
  if (input.panelOpen) return { ...COMPACT_SIZES.open };
  return { ...COMPACT_SIZES[input.surface] };
}

/**
 * De quanto em quanto tempo o Rust olha o estado, e conta à UI o que mudou: espelha o `TICK` de `src-tauri/src/app_state.rs` (250 ms).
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
