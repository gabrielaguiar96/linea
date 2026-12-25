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

/** The first size of two columns with the cover (`LineaDesign.WindowPreset.size`), far on purpose from the 640 px where they begin. */
export const WIDE_SIZE = { width: 820, height: 560 } as const;

/** `LineaDesign.Layout.heightDock`. */
export const HEIGHT_DOCK = 80;
/**
 * From this width on the regular window is side by side (owner, 2026-12-23; 750 before, the middle of the
 * old morph from 700 to 800): the one threshold, for the surface (`surfaceFor`) and the form (`formOf`).
 */
export const WIDTH_TWO_COLUMN_MIN = 640;

/**
 * `m:ss`, como `FloatingPlayerScrubber.formatTime`. Minutos SEM zero à
 * esquerda, segundos com dois dígitos — "0:20", não "00:20".
 */
export function formatTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}
