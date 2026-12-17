// Origem: lyric-overlay-plus 346c2e17:src/lib/dock.ts
/**
 * Regras puras da BARRA (a superfície dock da tela de reprodução): a janela inteira é uma faixa com a capa,
 * a linha atual grande, a próxima embaixo, o transporte sempre à vista e o progresso por dentro.
 *
 * Os testes em `dock.test.ts` usam números ABSOLUTOS, nunca as constantes daqui: um teste escrito contra a
 * própria constante passa mesmo com a constante errada.
 */

import { HEIGHT_DOCK } from "./design";
import type { LyricLine } from "./instrumental";

/**
 * `LineaDesign.Layout.heightCompactBar` (DesignSystem.swift:494).
 *
 * ATENÇÃO — são DOIS limiares diferentes, e confundi-los é o defeito clássico
 * desta superfície:
 *
 * - **220** (aqui) responde "esta janela É o dock?". `PlayingSurfaceGeometry.make`
 *   e `PlayingFullBleedLayout.resolve` mandam qualquer janela com altura ≤ 220
 *   para o dock, INDEPENDENTE da largura — não existe "1-coluna esmagado".
 * - **80** (`HEIGHT_DOCK`, importado abaixo) é o TETO da faixa de vidro dentro
 *   da janela e o limiar do chip aceso na barra de cromo.
 *
 * O comentário em `PlayingFullBleedLayout.swift:10` diz "heightCompactBar (140)"
 * e está desatualizado; a constante é 220.
 */
export const HEIGHT_COMPACT_BAR = 220;

/** `LineaDesign.Layout.dockDefaultHeight` — fallback quando a Dock do macOS
 * não é mensurável (autohide, ou Dock na lateral, onde não há inset embaixo). */
export const DOCK_DEFAULT_HEIGHT = 70;

/**
 * `ResizeFrameView.borderThickness`. A faixa de baixo tem de continuar sendo
 * redimensionamento: registrar um slot de scrubber ali sequestrou o resize da
 * borda inferior e transformou o arrasto em seek (log 19:59–20:00, owner
 * 2026-07-29). É por isso que o progresso é só visual.
 */
export const DOCK_RESIZE_EDGE = 8;

/** The bar's numbers: the cover, the current line, the next one, the progress and the spacing, in px. */
export const DOCK = {
  /** 46, 11 px in from the left edge, as drawn (lote 1, frame 3: the cover spans ~11 to ~57). */
  cover: 46,
  coverRadius: 8,
  linePx: 17,
  lineWeight: 750,
  nextPx: 13,
  /**
   * The next lyric line's white, as drawn (lote 1, frame 3: its strokes peak at ~140 over a ~48 backdrop,
   * about 0.5 once thin strokes are allowed for). It is a lyric line off the current one, so it recedes
   * (`inactive`, as the lyrics' next line), and the veil needs no more black for it.
   */
  nextAlpha: 0.5,
  progress: 2,
  /** The progress's bottom edge above the bar's (lote 1, frame 3: 6 drawing px, ~7 px). */
  progressInset: 7,
  /** So the text starts at 69 (its ink at ~69.5), as drawn (69.3 to 69.9). */
  padX: 11,
  gap: 12,
} as const;

/**
 * The progress, drawn inside the bar: from after the cover (`padX + cover + gap`) to `gap` before the
 * transport (`transportLeft`), `progressInset` above the bar's bottom edge, so it never touches the
 * rounded corners.
 */
export function dockProgressRect(
  width: number,
  height: number,
  transportLeft: number,
): { x: number; width: number; y: number; height: number } {
  const x = DOCK.padX + DOCK.cover + DOCK.gap;
  const end = Math.min(transportLeft - DOCK.gap, width - DOCK.padX);
  return { x, width: Math.max(0, end - x), y: height - DOCK.progressInset - DOCK.progress, height: DOCK.progress };
}

/**
 * What the bar's line slot shows: `idle` with no track ("Nothing playing"), the current `line`, or the
 * track's `title` when there is no current line. An empty title does not make "no track".
 */
export function dockCenter(input: { hasTrack: boolean; title: string; currentLine: string | null }): "idle" | "line" | "title" {
  if (!input.hasTrack) return "idle";
  return input.currentLine !== null && input.currentLine !== "" ? "line" : "title";
}

/**
 * The line under the current one in the bar: the next line after `currentIndex` that is not an
 * instrumental row (its dots have no text), or `null` with no current line or none after it.
 */
export function nextLyricLine(lines: readonly LyricLine[], currentIndex: number): string | null {
  if (currentIndex < 0) return null;
  for (let i = currentIndex + 1; i < lines.length; i++) {
    if (!lines[i].isInstrumental && lines[i].text !== "") return lines[i].text;
  }
  return null;
}

/**
 * Esta janela é a superfície DOCK?
 *
 * `PlayingSurfaceGeometry.make`: `if h <= heightCompactBar { return makeDock(...) }`.
 * Só a ALTURA decide — 900×150 é dock no app nativo, ainda que `currentPreset`
 * de `design.ts` (que copiou o resolvedor do chip, com 80 e mais um teste de
 * largura) classifique a mesma janela como duas colunas.
 */
export function isDockSurface(height: number, dockLocked = false): boolean {
  // Regra 1.5 do `ResolvedLayout.resolve`: com o dock TRAVADO o dono escolheu o
  // dock, e a altura deixa de decidir. Sem isso um dock alto (uma Dock do macOS
  // grande, ou o meio do morph) era reclassificado como uma coluna — o "dock da
  // web não gruda" que a auditoria descreve.
  if (dockLocked) return true;
  return height <= HEIGHT_COMPACT_BAR;
}

/**
 * Altura da faixa de vidro dentro da janela: `barH = min(size.height, heightDock)`.
 *
 * O teto existe porque o dock pode estar TRAVADO (`dockLocked`) com o frame
 * ainda alto no meio do morph — sem ele a miniatura e a linha esticariam para
 * uma barra de 200pt de altura no meio da animação.
 */
export function dockBarHeight(windowHeight: number): number {
  return Math.min(Math.max(0, windowHeight), HEIGHT_DOCK);
}

/**
 * Altura da Dock do macOS = a faixa entre o `frame` total e o `visibleFrame` na
 * borda INFERIOR da tela ONDE O PAINEL ESTÁ. `DockMetrics.bottomDockHeight`.
 *
 * Inset ≤ 1 significa que não há Dock embaixo (autohide, ou Dock na lateral) —
 * aí vale o fallback, não zero.
 *
 * NOTA DE FIAÇÃO: nada em Rust nem em JS expõe estes dois retângulos hoje. Sem
 * um comando novo a UI web só consegue usar o fallback de 70.
 */
export function bottomDockHeight(
  frameMinY: number,
  visibleFrameMinY: number,
  fallback: number = DOCK_DEFAULT_HEIGHT,
): number {
  const inset = visibleFrameMinY - frameMinY;
  return inset > 1 ? inset : fallback;
}

/**
 * A altura com que a janela entra no dock: a medida, LIMITADA a 80.
 *
 * Uma Dock grande medindo mais de 80 deixava a janela em ~90pt, que é alto
 * demais para a faixa de vidro e virava 1-coluna na largura do dock — "estado
 * quebrado" (owner 2026-07-19).
 */
export function dockEntryHeight(measuredHeight: number): number {
  return Math.min(measuredHeight, HEIGHT_DOCK);
}

/**
 * O destino do botão de EXPANDIR do dock.
 *
 * GÊMEO: `DockExitPolicy.expandTarget` (Swift) e `dock_exit::expand_target`
 * (Rust) — a versão Rust também está sem chamador. As três precisam concordar.
 *
 * `null` = primeira sessão, sem memória de um modo alto. O botão de expandir da barra aparece
 * sempre; quem chama usa o tamanho padrão nesse caso. Chave presente mas vazia ou inválida cai em
 * `oneColumn`: 380×600 é o menor salto visual saindo do dock.
 */
export type TallDestination = "oneColumn" | "twoColumn";

export function expandTarget(lastTallPresetRaw: string | null | undefined): TallDestination | null {
  if (lastTallPresetRaw === null || lastTallPresetRaw === undefined) return null;
  if (lastTallPresetRaw === "") return "oneColumn";
  return lastTallPresetRaw === "twoColumn" ? "twoColumn" : "oneColumn";
}

/**
 * Memorizar este modo como "último modo alto"? O dock NUNCA sobrescreve —
 * entrar nele preserva o destino de volta.
 */
export function shouldRecordTallPreset(modeRaw: string): boolean {
  return modeRaw === "oneColumn" || modeRaw === "twoColumn";
}

/**
 * The bar stays locked only while the window is bar-sized: dragging its edge taller than a bar
 * (`HEIGHT_COMPACT_BAR`) is the owner leaving the bar (linea, PR #4 review).
 */
export function dockLockAfterResize(locked: boolean, height: number): boolean {
  return locked && height <= HEIGHT_COMPACT_BAR;
}
