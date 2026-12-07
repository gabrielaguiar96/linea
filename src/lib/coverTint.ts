// Origem: lyric-overlay-plus 346c2e17:src/lib/coverTint.ts
/**
 * A cor do vidro, extraída da capa.
 *
 * GÊMEO EM SWIFT: `AlbumGlassSurface.edgeHSB` / `edgeTint` / `brightnessScaled`
 * / `saturate`, mais `PlayingSurfaceView.glassColorForWhiteLyrics`.
 *
 * O painel de vidro (o chão da fila, o painel de 2 colunas) NÃO é cinza: ele é
 * tingido pela BORDA DIREITA do quadrado central da capa. Sem isso a placa da
 * fila fica um retângulo neutro ao lado de um painel colorido — a diferença
 * que o dono nota de longe.
 *
 * As funções puras ficam aqui e são testadas; a amostragem por canvas é a
 * única parte que precisa do DOM.
 */

export type HSB = { h: number; s: number; b: number };

/** Teto de croma (`maxEdgeSaturation`): um pixel quente não pinta o painel. */
export const MAX_EDGE_SATURATION = 0.35;
/** `surfaceSaturateBoost` — realce brando do vidro. */
export const SURFACE_SATURATE_BOOST = 1.12;

export function clampSaturation(s: number, max: number): number {
  return Math.min(Math.max(0, s), max);
}

export function rgbToHsb(r: number, g: number, b: number): HSB {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const delta = max - min;
  let h = 0;
  if (delta > 0) {
    if (max === rn) h = ((gn - bn) / delta) % 6;
    else if (max === gn) h = (bn - rn) / delta + 2;
    else h = (rn - gn) / delta + 4;
    h /= 6;
    if (h < 0) h += 1;
  }
  return { h, s: max === 0 ? 0 : delta / max, b: max };
}

export function hsbToRgb({ h, s, b }: HSB): { r: number; g: number; b: number } {
  const i = Math.floor(h * 6);
  const f = h * 6 - i;
  const p = b * (1 - s);
  const q = b * (1 - f * s);
  const t = b * (1 - (1 - f) * s);
  const [r, g, bl] = [
    [b, t, p],
    [q, b, p],
    [p, b, t],
    [p, q, b],
    [t, p, b],
    [b, p, q],
  ][i % 6];
  return { r: Math.round(r * 255), g: Math.round(g * 255), b: Math.round(bl * 255) };
}

export function hsbToCss(hsb: HSB): string {
  const { r, g, b } = hsbToRgb(hsb);
  return `rgb(${r}, ${g}, ${b})`;
}

/** `AlbumGlassSurface.brightnessScaled` — o brilho satura em 1, não estoura. */
export function brightnessScaled(color: HSB, factor: number): HSB {
  return { ...color, b: Math.min(1, color.b * factor) };
}

/** `AlbumGlassSurface.saturate`. */
export function saturate(color: HSB, factor: number): HSB {
  return { ...color, s: Math.min(1, color.s * factor) };
}

/** Mediana por BRILHO — estável contra a lâmpada acesa na borda da capa. */
export function medianHSB(samples: HSB[]): HSB | null {
  if (samples.length === 0) return null;
  const sorted = [...samples].sort((a, b) => a.b - b.b);
  return sorted[Math.floor(sorted.length / 2)];
}

/**
 * `edgeTint`: capa CLARA (brilho > 0.55) vira vidro claro; capa escura mantém
 * o matiz num vidro escuro, onde a letra branca ainda se lê.
 */
export function edgeTint(edge: HSB): { color: HSB; isLight: boolean } {
  const s = clampSaturation(edge.s, MAX_EDGE_SATURATION);
  if (edge.b > 0.55) {
    return { color: { h: edge.h, s, b: 0.72 }, isLight: true };
  }
  return { color: { h: edge.h, s, b: edge.s < 0.18 ? 0.32 : 0.26 }, isLight: false };
}

/** `PlayingSurfaceView.glassColorForWhiteLyrics`. */
export function glassColorForWhiteLyrics(color: HSB, isLight: boolean): HSB {
  return brightnessScaled(color, isLight ? 0.85 : 1.15);
}

/**
 * O degradê da superfície: `saturate(color, 1.12)` e depois as duas pontas em
 * `1.2` e `0.5` de brilho. Devolve as duas cores CSS, de cima para baixo.
 */
export function surfaceGradient(color: HSB): { top: string; bottom: string } {
  const vivid = saturate(color, SURFACE_SATURATE_BOOST);
  return {
    top: hsbToCss(brightnessScaled(vivid, 1.2)),
    bottom: hsbToCss(brightnessScaled(vivid, 0.5)),
  };
}

/**
 * Espera a capa poder ser LIDA por canvas, não só carregada.
 *
 * No WKWebView o `load` de uma capa JPEG chega antes de ela ser desenhável: o
 * canvas lê TRANSPARENTE no `load`, via `createImageBitmap` também, e numa
 * execução fria até logo depois do `decode()` — medido em 2026-09-30 com a
 * capa de "Dirty Wings". O Chromium do rig não tem isso, então o rig nunca
 * viu. Amostrar ali dava lente 0 e cor de vidro tirada de pixels vazios.
 *
 * `setTimeout`, e NÃO `requestAnimationFrame`: o rAF não dispara com a janela
 * oculta. Esgotadas as tentativas, segue assim mesmo — o pior caso é o de
 * antes.
 */
export async function waitUntilReadable(image: HTMLImageElement, attempts = 10): Promise<void> {
  await image.decode().catch(() => undefined);
  const canvas = document.createElement("canvas");
  canvas.width = 2;
  canvas.height = 2;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) return;
  for (let i = 0; i < attempts; i++) {
    try {
      context.clearRect(0, 0, 2, 2);
      context.drawImage(image, 0, 0, 2, 2);
      const { data } = context.getImageData(0, 0, 2, 2);
      if (data[3] > 0 || data[7] > 0 || data[11] > 0 || data[15] > 0) return;
    } catch {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/**
 * Amostra a borda direita do quadrado central de uma capa já carregada.
 *
 * Mesma grade do Swift: a faixa é 1/12 da largura do quadrado, reamostrada em
 * 4×32 — a média de um pixel só era o que deixava uma lâmpada amarela decidir
 * a cor do painel inteiro.
 */
export function sampleEdgeHSB(image: HTMLImageElement): HSB | null {
  const width = image.naturalWidth;
  const height = image.naturalHeight;
  if (width < 1 || height < 1) return null;
  const side = Math.min(width, height);
  const cropX = (width - side) / 2;
  const cropY = (height - side) / 2;
  const stripW = Math.max(1, Math.floor(side / 12));
  const sampleW = 4;
  const sampleH = 32;

  const canvas = document.createElement("canvas");
  canvas.width = sampleW;
  canvas.height = sampleH;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) return null;
  context.imageSmoothingQuality = "high";
  context.drawImage(image, cropX + side - stripW, cropY, stripW, side, 0, 0, sampleW, sampleH);
  const { data } = context.getImageData(0, 0, sampleW, sampleH);
  const samples: HSB[] = [];
  for (let i = 0; i < data.length; i += 4) {
    samples.push(rgbToHsb(data[i], data[i + 1], data[i + 2]));
  }
  const median = medianHSB(samples);
  if (median === null) return null;
  return { ...median, s: clampSaturation(median.s, MAX_EDGE_SATURATION) };
}
