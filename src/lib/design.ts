// Origem: lyric-overlay-plus 346c2e17:src/lib/design.ts
/**
 * Geometria de letra portada de `floating-native/Sources/LineaFloating/`.
 *
 * GÊMEO EM SWIFT: `DesignSystem.swift` (`LineaDesign.Layout`) e
 * `FloatingLyricsPanel.swift`. Enquanto as duas UIs coexistem (fases 3-5 do
 * plano `2026-09-06-ui-unica-multiplataforma`), mudar um lado sem o outro
 * quebra a paridade — que é o ponto inteiro da migração.
 *
 * Os testes em `design.test.ts` usam números ABSOLUTOS de propósito: escrever
 * `expect(f(720)).toBe(TWO_COLUMN_MIN)` é auto-consistente e cego, e foi
 * exatamente assim que uma constante portada errada (640 em vez de 700) passou
 * verde na fase 1.
 */

/** `LineaDesign.Layout.chromeRowHeight` = 8 + 24 + 6. */
export const CHROME_ROW_HEIGHT = 38;

/** `PlayingSurfaceGeometry.chromeBottomReserve`: a faixa do cantinho. */
export const PFB_FOOTER_RESERVE = 84;

/**
 * A letra recebe 8pt A MENOS que a janela como largura de viewport
 * (`wrapW = liveW - 8` em `PlayingSurfaceView`), e é essa largura que entra no
 * `lyricsFontSize`. Parece detalhe, mas é o que separa 27.5pt de 27.2pt.
 */
export const LYRICS_VIEWPORT_INSET = 8;

/**
 * Scrims de legibilidade SEMPRE ligados sobre a capa (owner 2026-07-18):
 * `PlayingSurfaceView.coverLegibilityScrims`. É o que distingue a superfície em
 * uso da `PlayingFullBleedView` (que não tem call site e declara não ter
 * scrim): sobre uma capa branca pura eles levam o branco de 1.17:1 para
 * 2.31:1, medido nos PNGs do rig.
 */
export const COVER_SCRIMS = {
  /** Véu uniforme sobre a capa inteira. */
  wash: 0.18,
  /** Vinheta vertical, borda a borda. */
  vignette: [
    { at: 0, alpha: 0.5 },
    { at: 0.35, alpha: 0.12 },
    { at: 0.55, alpha: 0.12 },
    { at: 1, alpha: 0.58 },
  ],
  /** Queda lateral: a direita é mais forte por causa do transporte. */
  leftAlpha: 0.25,
  rightAlpha: 0.35,
} as const;

/** `min(width * 0.12, 48)` e `min(width * 0.18, 72)`. */
export function scrimSideWidths(width: number): { left: number; right: number } {
  return {
    left: Math.min(width * 0.12, 48),
    right: Math.min(width * 0.18, 72),
  };
}

/**
 * Largura reservada do cluster de transporte no 1-coluna:
 * `playSize + skipSize * 2 + dockExpandWidth + 24`. Os três botões somam 138 e
 * o resto vira folga simétrica — é o que afasta o "próxima" da borda em 36pt
 * quando o padding do cantinho é 20.
 */
export const TRANSPORT_CLUSTER_WIDTH = 50 + 36 * 2 + 24 + 24;

/** `FloatingLyricsPanel`: `lineBottom = lyricsLineMarginBottomMin`. NÃO é o
 * `lyricsLineMarginBottom(for:)` responsivo — o 1-coluna usa o piso. */
export const LYRICS_LINE_GAP = 12;

/** `LayoutTunePreference.defaultLyricsInset`. */
export const LYRICS_HORIZONTAL_INSET = 16;

/** `--lyrics-line-line-height` do Apple Music web. */
export const LYRICS_LINE_HEIGHT = 1.214;

/** Opacidades por papel — a ÚNICA camada de esmaecimento (A11YCOPY-03). */
export const LYRICS_OPACITY = {
  current: 1.0,
  previous: 0.55,
  next: 0.55,
  inactive: 0.4,
} as const;

export type LyricRole = keyof typeof LYRICS_OPACITY;

/**
 * Preferência de tamanho da letra (`LineaDesign.LyricTextScale`, A11YCOPY-09).
 *
 * O default é `large`, NÃO `medium` — `LyricTextScale.resolve` cai em `.large`
 * quando não há nada gravado. Passar 1 aqui encolhe a letra em 20% em relação
 * ao app nativo; a medição óptica pegou isso (linha de 28pt virando 23pt),
 * o olho não.
 */
export type LyricTextScaleName = "small" | "medium" | "large";

export const LYRIC_TEXT_SCALE = {
  small: 0.85,
  medium: 1.0,
  large: 1.2,
} as const;

export const DEFAULT_LYRIC_TEXT_SCALE = LYRIC_TEXT_SCALE.large;

/** O multiplicador de um nome de escala, com `large` como último recurso. */
export function lyricTextScale(name: string | undefined): number {
  return LYRIC_TEXT_SCALE[(name ?? "large") as LyricTextScaleName] ?? DEFAULT_LYRIC_TEXT_SCALE;
}

/**
 * Tamanho da fonte da letra. Portado de `LineaDesign.Layout.lyricsFontSize`.
 *
 * LINEAR com a largura (owner 2026-07-19): a escada discreta fazia o tipo
 * pular / crescer-e-encolher no meio do resize. Mapeia 200…720pt → 18…34pt.
 */
export function lyricsFontSize(
  viewportWidth: number,
  viewportHeight?: number,
  scale: number = DEFAULT_LYRIC_TEXT_SCALE,
): number {
  const w = Math.max(0, viewportWidth);
  const t = Math.max(0, Math.min(1, (w - 200) / (720 - 200)));
  let base = 18 + t * (34 - 18);
  if (w > 720) {
    const t2 = Math.min(1, (w - 720) / 800);
    base = 34 + t2 * (48 - 34);
  }
  if (viewportHeight !== undefined && viewportHeight > 0) {
    // Painéis baixos: limita para o glifo não transbordar a faixa.
    base = Math.min(base, Math.max(14, viewportHeight * 0.14));
  }
  return base * scale;
}

/**
 * Respiro no topo e na base da lista de letra, que permite a PRIMEIRA e a
 * ÚLTIMA linha chegarem ao centro óptico. `FloatingLyricsPanel.lyricsScroller`:
 * `max(20, geo.size.height * 0.42)`.
 */
export function lyricsScrollInset(panelHeight: number): number {
  return Math.max(20, panelHeight * 0.42);
}

/**
 * Papel de uma linha. Portado de `FloatingLyricsPanel.lineRole`.
 *
 * Sutileza que se perde fácil: TUDO antes da atual é `previous` e TUDO depois é
 * `next` (ambos 0.55). `inactive` (0.40) só aparece quando NÃO há linha atual.
 */
export function lineRole(index: number, currentIndex: number | null, synced: boolean): LyricRole {
  if (currentIndex === null) return synced ? "inactive" : "next";
  if (index === currentIndex) return "current";
  return index < currentIndex ? "previous" : "next";
}

// --- Barra de cromo (`FloatingBarView`) ---------------------------------

/** `LineaDesign.Layout.chromeRowLeadingInset` — margem que livra a borda. */
export const CHROME_LEADING_INSET = 8;

/** `chromeRow`: `.padding(.trailing, 10)`. Não é igual ao da esquerda. */
export const CHROME_TRAILING_INSET = 10;

/**
 * `chromeRow`: `.padding(.top, 8)`. A linha NÃO é centrada na faixa — os 38pt
 * de `chromeRowHeight` são literalmente `8 + 24 + 6`, com o botão colado no
 * topo. Centrar desloca todos os botões 1pt para baixo.
 */
export const CHROME_TOP_INSET = 8;

/**
 * Botão da barra: `.frame(width: 28, height: 24)`.
 *
 * `iconSize` é a CAIXA do glifo, não o `font(size:)` do Swift. Um SF Symbol a
 * 12pt semibold desenha um glifo de ~16pt de caixa — desenhar SVG num viewBox
 * de 12 deixou todos os ícones ~30% menores que o nativo, o que o dono viu na
 * hora e a medição de POSIÇÃO não pegava (as posições estavam certas).
 */
export const CHROME_BUTTON = { width: 28, height: 24, iconSize: 16 } as const;

/**
 * Espessura do traço dos ícones, medida no `bar-player-min` do rig (a linha do
 * "minimizar", que é um traço horizontal puro).
 */
export const CHROME_ICON_STROKE = 1.5;

/**
 * Caixas dos glifos, medidas uma a uma no rig. São o que dá a densidade certa
 * à barra: um retângulo de dock de 9pt de largura e um de 13.5 são barras
 * visualmente diferentes, ainda que centrados no mesmo pixel.
 */
export const CHROME_GLYPH_BOX = {
  close: { w: 9, h: 9 },
  minimize: { w: 9.5, h: 1 },
  zoom: { w: 11, h: 11 },
  dock: { w: 13.5, h: 10.5 },
  oneColumn: { w: 10, h: 12.5 },
  twoColumn: { w: 13.5, h: 10.5 },
  settings: { w: 12, h: 12 },
} as const;

/**
 * Cores do botão. Branco neutro só: aceso = branco cheio, parado = branco
 * esmaecido, hover = branco primário, para a aproximação se ler antes do
 * clique. (`LineaDesign.Text.*` e `Surface.litFill` / `hoverFill`.)
 */
export const CHROME_BUTTON_COLORS = {
  idle: "rgba(255,255,255,0.64)",
  hover: "rgba(255,255,255,0.92)",
  lit: "rgba(255,255,255,1)",
  litFill: "rgba(255,255,255,0.16)",
  hoverFill: "rgba(255,255,255,0.08)",
} as const;

/** `AlbumGlassSurface.chromeBubble` + `liquidGlassBubble`. */
export const CHROME_BUBBLE = {
  paddingX: 4,
  paddingY: 3,
  /**
   * O MATERIAL, sempre presente e independente do slider.
   *
   * No Swift a bolha é `glassEffect(.clear)` + (opcionalmente) um fill branco:
   * o material vem primeiro e o fill é um EXTRA. Aqui o fill era o vidro
   * inteiro, então com o slider do dono em 0 a bolha simplesmente sumia.
   * 0.055 é o que aproxima o clareamento medido no painel dele (+12/+27/+19
   * sobre a capa) com o fill zerado.
   */
  materialOpacity: 0.012,
  /** `GlassOpacityPreference.defaultChrome` — o extra por cima do material. */
  fillOpacity: 0.06,
  borderTop: "rgba(255,255,255,0.28)",
  borderBottom: "rgba(255,255,255,0.06)",
  borderWidth: 0.6,
} as const;

/**
 * Os três presets de janela dos botões de modo
 * (`LineaDesign.WindowPreset.size`). Um preset NÃO é um palpite de tamanho
 * bonito: 700 é a fronteira do 2 colunas e 80 a do dock, então estes valores
 * caem de propósito longe das bordas.
 */
export const WINDOW_PRESETS = {
  dock: { width: 420, height: 56 },
  oneColumn: { width: 380, height: 600 },
  twoColumn: { width: 820, height: 560 },
} as const;

export type WindowPreset = keyof typeof WINDOW_PRESETS;

/**
 * O modo que a janela ATUAL representa, para acender o botão certo.
 * Espelha o resolvedor do `LineaDesign.ResolvedLayout`: altura decide o dock,
 * largura decide entre uma e duas colunas.
 */
export function currentPreset(width: number, height: number): WindowPreset {
  if (height <= HEIGHT_DOCK) return "dock";
  return width >= WIDTH_TWO_COLUMN_MIN ? "twoColumn" : "oneColumn";
}

/** `LineaDesign.Layout.heightDock`. */
export const HEIGHT_DOCK = 80;
/** `LineaDesign.Layout.widthTwoColumnMin` — o mesmo 700 do `playing_morph.rs`. */
export const WIDTH_TWO_COLUMN_MIN = 700;

/**
 * O alternador letra/fila aparece? Portado de
 * `FloatingBarView.showsBodyToggle`: só em modo player, fora do dock, e quando
 * o corpo é um dos dois. Fora disso não há o que alternar.
 */
export function showsBodyToggle(
  preset: WindowPreset,
  bodyMode: "lyrics" | "queue" | "other",
  playerMode: boolean,
): boolean {
  return playerMode && preset !== "dock" && bodyMode !== "other";
}

// --- Retomada (`SearchBodyView.fullBleedResume`) -------------------------

export const RESUME = {
  /** `ResumePanelGeometry.size` — pôster quadrado, tamanho travado. */
  size: { width: 600, height: 600 },
  /** `bottomReserve` da faixa de "Continuar" + play. */
  bottomReserve: 90,
  /** `LayoutTunePreference.defaultResumeSearchY` — fração da altura útil. */
  searchY: 0.38,
  /** `defaultResumeSearchWidth`. */
  searchWidth: 360,
} as const;

/**
 * `m:ss`, como `FloatingPlayerScrubber.formatTime`. Minutos SEM zero à
 * esquerda, segundos com dois dígitos — "0:20", não "00:20".
 */
export function formatTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

// --- Fila (`QueueBodyView` no modo full-bleed) ---------------------------

/**
 * A placa de vidro que a fila ocupa dentro da superfície de reprodução.
 *
 * A fila NÃO é uma tela à parte: ela troca de lugar com a letra dentro do
 * mesmo painel (`PlayingSurfaceView`, ramo `showQueue`), com a capa, o rodapé
 * e o fio do scrubber intactos. Em 1 coluna o `twoColumnProgress` é 0, e é daí
 * que saem estes dois números — `14 * (1 - p)` e `16 * (1 - p)`.
 */
export const QUEUE_PLATE = {
  inset: 14,
  radius: 16,
  /**
   * `Color(red: 0.07, green: 0.08, blue: 0.11)` — o `@State panelColor` ANTES
   * de a extração de cor da capa resolver. É o que o painel nativo pinta
   * enquanto o `edgeTint` não volta, então é o piso honesto, não um chute.
   */
  fallbackColor: "#12141c",
  /** `GlassOpacityPreference.defaultQueueFloor` — densidade do vidro do chão. */
  floorOpacity: 0.55,
} as const;

/** `GlassOpacityPreference.defaultQueue` — o cartão de cada linha. */
export const QUEUE_ROW_OPACITY = 0.04;

/** `QueueRow` com `fullBleed: true`. Números medidos linha a linha do Swift. */
export const QUEUE_ROW = {
  thumb: 48,
  thumbRadius: 8,
  cardRadius: 12,
  gap: 12,
  paddingX: 10,
  paddingY: 9,
  titleSize: 15,
  artistSize: 12.5,
  artistOpacity: 0.62,
  /** `chromeColor` — as setas e o ×. */
  controlOpacity: 0.75,
  controlSize: 24,
  /** Espaço ENTRE os cartões (`LazyVStack(spacing:)`). */
  spacing: 8,
} as const;

/** Cabeçalho "A SEGUIR · n" e as margens da lista. */
export const QUEUE_HEADER = {
  fontSize: 12,
  opacity: 0.55,
  tracking: 0.6,
  paddingX: 14,
  paddingTop: 14,
  paddingBottom: 6,
} as const;

export const QUEUE_LIST = {
  paddingX: 10,
  paddingBottom: 12,
} as const;
