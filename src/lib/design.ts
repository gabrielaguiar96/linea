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

/**
 * Os três presets de janela dos botões de modo
 * (`LineaDesign.WindowPreset.size`). Um preset NÃO é um palpite de tamanho
 * bonito: 640 é a fronteira do 2 colunas e 80 a do dock, então estes valores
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
/**
 * From this width on the regular window is side by side (owner, 2026-12-23; 750 before, the middle of the
 * old morph from 700 to 800): the one threshold, for the surface (`surfaceFor`), the lit preset
 * (`currentPreset`) and the bar's "Expand" label.
 */
export const WIDTH_TWO_COLUMN_MIN = 640;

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
