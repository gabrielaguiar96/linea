// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricLens.ts
/** WCAG contrast, in sRGB. Pure: the gallery's measurement (`scripts/snapshots/check.ts`) imports only this. */

/** Cor sRGB com componentes 0…1. */
export type RGB = { r: number; g: number; b: number };

function linearize(c: number): number {
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** Luminância relativa WCAG. */
export function relativeLuminance({ r, g, b }: RGB): number {
  return 0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b);
}

/** Razão de contraste WCAG entre duas luminâncias. */
export function contrastRatio(l1: number, l2: number): number {
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

/** `color` a `alpha` por cima de `bg`, composto em sRGB (alfa normal) como o navegador faz. */
export function over(color: RGB, alpha: number, bg: RGB): RGB {
  return {
    r: color.r * alpha + bg.r * (1 - alpha),
    g: color.g * alpha + bg.g * (1 - alpha),
    b: color.b * alpha + bg.b * (1 - alpha),
  };
}
