// Origem: lyric-overlay-plus 346c2e17:src/lib/twoColumn.ts
/**
 * Geometria da superfície de reprodução: o morph de 1 para 2 colunas.
 *
 * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/PlayingSurfaceGeometry.swift`
 * (a struct pura; `PlayingSurfaceView.tallBody` só consome estes números).
 * GÊMEO EM RUST: `src-tauri/src/overlay/policy/playing_morph.rs`, que já porta a
 * parte de DECISÃO (o progresso e o preset), mas não os retângulos.
 *
 * As três cópias já divergiram uma vez — um limiar escrito como 640 contra os
 * 700 reais — e os testes passaram verdes porque estavam escritos em termos da
 * própria constante. Por isso `twoColumn.test.ts` usa números ABSOLUTOS.
 *
 * O que NÃO está aqui, de propósito:
 * - `showSeam`: é calculado no Swift e nunca lido por nenhuma view (código
 *   morto). O que costura as colunas hoje é a queda lateral PRETA do scrim da
 *   capa mais o traço especular de 1pt do vidro — o degradê tingido
 *   (`seamGradient`) foi REMOVIDO da tela viva pelo dono em 2026-07-19, porque
 *   em capa escura a borda clara virava glow na junta.
 * - o ramo do dock (`makeDock`) e o gate de altura `h <= 220`
 *   (`LineaDesign.Layout.heightCompactBar`): quem decide dock contra alto é o
 *   App, antes de montar esta superfície.
 */

import { CHROME_ROW_HEIGHT, PFB_FOOTER_RESERVE, WIDTH_TWO_COLUMN_MIN } from "./design";

/** Retângulo em pontos, na origem topo-esquerda da superfície (como `CGRect`). */
export type Rect = { x: number; y: number; width: number; height: number };

/** `PlayingFullBleedLayout` — o preset preso no começo de um arrasto de borda. */
export type TallSurface = "oneColumn" | "twoColumn" | "dock";

/**
 * `PlayingSurfaceGeometry.morphDragSpan`: a largura EXTRA, além do limiar, que
 * completa o morph 1→2. Curta de propósito, para o preset de 2 colunas (820)
 * ser 2 colunas PURAS enquanto o arrasto livre ainda faz o morph.
 */
export const MORPH_DRAG_SPAN = 100;

/** `PlayingSurfaceGeometry.panelMinWidth` — piso absoluto da coluna de vidro. */
export const PANEL_MIN_WIDTH = 240;

/**
 * `PlayingSurfaceGeometry.panelPreferredMinWidth`. O motivo está escrito no
 * Swift: com capa-quadrada-primeiro, o preset de 820 deixava ~260pt para o
 * painel e títulos curtos da fila já davam reticências (owner 2026-07-18).
 */
export const PANEL_PREFERRED_MIN_WIDTH = 320;

/**
 * `PlayingSurfaceGeometry.lyricsBottomPaddingTwoCol`.
 *
 * ARMADILHA: o nome diz "2 colunas", mas o valor SÓ é aplicado no ramo
 * contínuo. Em 2 colunas ASSENTADAS a letra vai de y=0 até h, sem estes 16pt —
 * existe um salto de ~16pt na altura da letra ao cruzar o fim do morph.
 */
export const LYRICS_BOTTOM_PADDING_TWO_COL = 16;

/**
 * As fronteiras dos RAMOS não são 700 e 800: `make()` troca de ramo em
 * `p <= 0.001` e `p >= 0.999`, que pela inversa do smoothstep caem em
 * w ≈ 701.8 e w ≈ 798.2. Ramificar em 700/800 crus deixa a UI na fórmula
 * contínua em w=799 e no ramo puro em w=700.5.
 */
const PURE_ONE_COLUMN_MAX_PROGRESS = 0.001;
const PURE_TWO_COLUMN_MIN_PROGRESS = 0.999;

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

/**
 * `PlayingSurfaceGeometry.liveMorphProgress`: o pino do arrasto muda a
 * REVERSÃO, não a ida. Quem começou a arrastar já em 2 colunas não cai a 0 ao
 * cruzar 700 para baixo — o morph reverte simétrico no vão 600…700.
 *
 * O pino em si (`liveResizePinned`) ainda não é publicado pela ponte; enquanto
 * não for, o App só consegue a curva de ida (`twoColumnProgress`).
 */
export function liveTwoColumnProgress(width: number, pinned: TallSurface): number {
  const span = Math.max(1, MORPH_DRAG_SPAN);
  if (pinned === "twoColumn") {
    if (width >= WIDTH_TWO_COLUMN_MIN) return 1;
    return 1 - smoothstep((WIDTH_TWO_COLUMN_MIN - width) / span);
  }
  return twoColumnProgress(width);
}

/**
 * Para qual preset a largura encaixa ao soltar o mouse:
 * `PlayingSurfaceGeometry.snappedTallSurface`. O meio do vão decide.
 */
export function snappedTallSurface(width: number): "oneColumn" | "twoColumn" {
  return width >= WIDTH_TWO_COLUMN_MIN + MORPH_DRAG_SPAN * 0.5 ? "twoColumn" : "oneColumn";
}

/**
 * A largura PREFERIDA do painel de vidro: `min(320, max(240, w * 0.38))`.
 *
 * Ler isso como "o painel tem 38%" erra em duas frentes: o valor é só o
 * preferido (o painel de verdade fica com o RESTO), e o piso de 240 nunca é
 * atingido na superfície alta — 2 colunas só existem a partir de ~701.8pt,
 * onde 0.38·w já vale 266.7.
 */
export function preferredPanelWidth(width: number): number {
  return Math.min(PANEL_PREFERRED_MIN_WIDTH, Math.max(PANEL_MIN_WIDTH, width * 0.38));
}

/**
 * A largura da capa em 2 colunas ASSENTADAS
 * (`PlayingSurfaceGeometry.makeTwoColumn`).
 *
 * O `min` com a ALTURA é o que trava a capa em QUADRADA: ela nunca fica mais
 * larga que alta. Quando esse min morde, o painel recebe MAIS que o preferido
 * (em 900×500 o painel fica com 400, não com 320).
 */
export function coverWidth(width: number, height: number): number {
  return Math.max(0, Math.min(height, width - preferredPanelWidth(width)));
}

/** A coluna de vidro fica com TODO o resto — `coverWidth + panelWidth === width`. */
export function panelWidth(width: number, height: number): number {
  return Math.max(0, width - coverWidth(width, height));
}

/**
 * A divisão das duas colunas nos TRÊS ramos de `PlayingSurfaceGeometry.make`.
 *
 * Em p=0 a capa é a janela inteira e o painel tem largura 0 (a coluna de vidro
 * existe ancorada em x=w, com opacidade 0). No meio, as duas larguras são a
 * interpolação linear entre a capa cheia e a capa quadrada.
 */
export function columnSplit(
  width: number,
  height: number,
  progress: number,
): { cover: number; panel: number } {
  if (progress <= PURE_ONE_COLUMN_MAX_PROGRESS) return { cover: width, panel: 0 };
  if (progress >= PURE_TWO_COLUMN_MIN_PROGRESS) {
    const cover = coverWidth(width, height);
    return { cover, panel: Math.max(0, width - cover) };
  }
  const p = Math.max(0, Math.min(1, progress));
  const settled = coverWidth(width, height);
  const cover = width + (settled - width) * p;
  return { cover, panel: Math.max(0, width - cover) };
}

/**
 * O retângulo da letra (ou da fila — as duas ocupam a MESMA região).
 *
 * - 1 coluna: flutua SOBRE a capa, espremida entre a barra de cromo (38) e o
 *   rodapé do cantinho (84).
 * - 2 colunas: é a coluna de vidro de altura CHEIA, y=0. O comentário do Swift
 *   é explícito — "chrome floats over the top (no empty band)": a barra de
 *   cromo passa POR CIMA da letra, sem reservar faixa vazia.
 * - No meio: `x` e `width` são interpolações INDEPENDENTES, então a letra
 *   atravessa a fronteira das colunas (em 750×560 ela começa em x=303.75 e a
 *   capa vai até 607.5). Não é bug, é o desenho — e é por isso que a cortina
 *   de vidro entra durante o resize.
 */
export function lyricsRect(width: number, height: number, progress: number): Rect {
  if (progress <= PURE_ONE_COLUMN_MAX_PROGRESS) {
    return {
      x: 0,
      y: CHROME_ROW_HEIGHT,
      width,
      height: Math.max(0, height - CHROME_ROW_HEIGHT - PFB_FOOTER_RESERVE),
    };
  }
  if (progress >= PURE_TWO_COLUMN_MIN_PROGRESS) {
    const { cover, panel } = columnSplit(width, height, progress);
    return { x: cover, y: 0, width: panel, height: Math.max(0, height) };
  }
  const p = Math.max(0, Math.min(1, progress));
  const { cover, panel } = columnSplit(width, height, p);
  const top = CHROME_ROW_HEIGHT * (1 - p);
  const bottom = PFB_FOOTER_RESERVE * (1 - p) + LYRICS_BOTTOM_PADDING_TWO_COL * p;
  return {
    x: cover * p,
    y: top,
    width: Math.max(1, width + (panel - width) * p),
    height: Math.max(0, height - top - bottom),
  };
}

/**
 * A busca é dona da COLUNA de vidro, ou cobre a superfície inteira?
 *
 * GÊMEO: `PlayingSurfaceView.swift:184-185` —
 * `searchInColumn = searchVisible && panelW > 80` e
 * `searchFullBleed = searchVisible && panelW <= 80`. Os dois são exaustivos e
 * mutuamente exclusivos; o limiar 80 é o do gêmeo, não um palpite.
 *
 * Importa porque a UI web cobria SEMPRE: abrir a busca em duas colunas apagava
 * capa, título, transporte e fio de uma vez, quando no app nativo a metade
 * esquerda continua tocando à vista, só 28% mais escura.
 */
export const SEARCH_COLUMN_MIN_PANEL = 80;

export function searchOwnsColumn(panelWidth: number): boolean {
  return panelWidth > SEARCH_COLUMN_MIN_PANEL;
}
