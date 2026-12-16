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

/**
 * Preferência de tamanho da letra (`LineaDesign.LyricTextScale`, A11YCOPY-09).
 *
 * O default é `medium` (1): o redesenho mede a letra por `lyricFontPx` (`look.ts`), que já
 * entrega o tamanho final, e a escala do usuário só multiplica esse número.
 */
export type LyricTextScaleName = "small" | "medium" | "large";

export const LYRIC_TEXT_SCALE = {
  small: 0.85,
  medium: 1.0,
  large: 1.2,
} as const;

export const DEFAULT_LYRIC_TEXT_SCALE = LYRIC_TEXT_SCALE.medium;

/** O multiplicador de um nome de escala, com `medium` como último recurso. */
export function lyricTextScale(name: string | undefined): number {
  return LYRIC_TEXT_SCALE[(name ?? "medium") as LyricTextScaleName] ?? DEFAULT_LYRIC_TEXT_SCALE;
}

/** O papel de uma linha da letra (`lineRole`); o visual de cada papel é do `lineLook` (`look.ts`). */
export type LyricRole = "current" | "previous" | "next" | "inactive";

/**
 * Papel de uma linha. Portado de `FloatingLyricsPanel.lineRole`.
 *
 * Sutileza que se perde fácil: TUDO antes da atual é `previous` e TUDO depois é
 * `next`. `inactive` só aparece quando NÃO há linha atual.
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
