// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricLens.ts
/**
 * A lente do 1-coluna: quanto escurecer (e desfocar) a capa para a letra
 * branca cumprir o contrato de contraste.
 *
 * A lente cobre a capa INTEIRA, uniforme (dono, 2026-09-30: só a faixa da
 * letra borrada "fica esquisito"). A FORÇA dela, porém, é medida só onde a
 * letra fica — é ali que o contrato vale.
 *
 * GÊMEO EM SWIFT: `AdaptiveTint` (+ `LyricContrastTests`), com DUAS diferenças
 * de propósito, as duas medidas na tela web em 2026-09-30:
 *
 * 1. A letra é composta com `plus-lighter` (o `.blendMode(.plusLighter)` do
 *    nativo): o texto é SOMADO ao fundo, `min(1, fundo + opacidade)`. Sobre
 *    capa clara não há contraste possível, e o `text-shadow` preto não ajuda
 *    — preto somado é zero. O único remédio é escurecer o que está atrás.
 * 2. O CSS compõe em sRGB: preto a `a` sobre `c` dá `c·(1−a)` por canal. O
 *    modelo linear do Swift (`covL·(1−a)`) superestima a tinta aqui.
 *
 * O contrato é o de `LyricContrastTests`: linha atual ≥4.5:1, as outras
 * (anterior/próxima 0.55, inativa 0.40) ≥3:1 — contra o fundo REAL, não mais
 * contra o #101216 assumido. Capa escura que já cumpre recebe tinta 0: a lente
 * nem é montada e a tela fica idêntica à de antes.
 *
 * As funções puras ficam aqui e são testadas; só `sampleLensRegion` precisa
 * do DOM.
 */

import { COVER_SCRIMS, LYRICS_OPACITY } from "./design";

/** Cor sRGB com componentes 0…1. */
export type RGB = { r: number; g: number; b: number };

export const LENS_CONTRACT = { current: 4.5, others: 3 } as const;
/** Teto da tinta: acima disso a capa vira um retângulo preto. */
export const LENS_MAX_ALPHA = 0.85;
/**
 * Quem decide a tinta é o pedaço CLARO da região (p97), não a média: numa
 * capa vermelha com lua branca a mediana passa e a letra some na lua. Um cisco
 * claro abaixo de 3% da área não escurece a capa inteira.
 *
 * p97 e células de 4px são MEDIDOS, não palpite (2026-09-30, 11 capas, cada
 * pixel do glifo contra o fundo à volta): com p90 ou células de 8px os traços
 * finos claros — o letreiro dourado de "Addressed to the Stars", a textura de
 * "33" — somem na média, a lente sai 0 e a linha inativa cai para 2.4:1.
 */
export const LENS_BRIGHT_PERCENTILE = 0.97;
/**
 * Desfoque por unidade de tinta. O vidro some junto com a tinta (decisão do
 * dono, 2026-09-30): capa escura fica NÍTIDA como hoje, capa clara ganha o
 * vidro inteiro. O desfoque é bônus — a tinta é calculada sem contar com ele.
 */
export const LENS_BLUR_PER_ALPHA = 32;

/**
 * A faixa amostrada: onde a letra é CHEIA, entre 14% e 86% da região da letra
 * (a máscara do `.ptc__scroller`). Nas pontas a letra já está sumindo.
 */
export const LENS_SAMPLE_START = 0.14;
export const LENS_SAMPLE_END = 0.86;

/** Tamanho da célula de amostragem, em px da janela (ver o percentil). */
const SAMPLE_CELL = 4;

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

/** Preto a `alpha` por cima, composto em sRGB como o navegador faz. */
export function darken(c: RGB, alpha: number): RGB {
  const k = 1 - alpha;
  return { r: c.r * k, g: c.g * k, b: c.b * k };
}

/** Branco a `opacity` em `plus-lighter` sobre `bg`. */
export function plusLighter(bg: RGB, opacity: number): RGB {
  return {
    r: Math.min(1, bg.r + opacity),
    g: Math.min(1, bg.g + opacity),
    b: Math.min(1, bg.b + opacity),
  };
}

/** A vinheta vertical dos scrims em `y` (0 = topo da janela, 1 = base). */
function vignetteAt(y: number): number {
  const stops = COVER_SCRIMS.vignette;
  if (y <= stops[0].at) return stops[0].alpha;
  for (let i = 1; i < stops.length; i++) {
    const a = stops[i - 1];
    const b = stops[i];
    if (y <= b.at) return a.alpha + ((y - a.at) / (b.at - a.at)) * (b.alpha - a.alpha);
  }
  return stops[stops.length - 1].alpha;
}

/**
 * A capa como ela chega à lente: o véu e a vinheta JÁ estão por cima. As
 * quedas laterais ficam de fora — só escurecem, então ignorá-las é o lado
 * conservador.
 */
export function underScrims(c: RGB, y: number): RGB {
  return darken(darken(c, COVER_SCRIMS.wash), vignetteAt(y));
}

/** O contraste de cada papel da letra sobre um fundo. */
export function roleContrasts(bg: RGB): Record<keyof typeof LYRICS_OPACITY, number> {
  const bgL = relativeLuminance(bg);
  const at = (opacity: number) => contrastRatio(relativeLuminance(plusLighter(bg, opacity)), bgL);
  return {
    current: at(LYRICS_OPACITY.current),
    previous: at(LYRICS_OPACITY.previous),
    next: at(LYRICS_OPACITY.next),
    inactive: at(LYRICS_OPACITY.inactive),
  };
}

export function meetsContract(bg: RGB): boolean {
  const c = roleContrasts(bg);
  return (
    c.current >= LENS_CONTRACT.current &&
    Math.min(c.previous, c.next, c.inactive) >= LENS_CONTRACT.others
  );
}

/**
 * A MENOR tinta (em passos de 0.01, arredondada para cima) que faz a amostra
 * clara da região cumprir o contrato. 0 quando ela já cumpre.
 */
export function lensTintAlpha(samples: RGB[]): number {
  if (samples.length === 0) return 0;
  const sorted = samples.map((c) => ({ c, l: relativeLuminance(c) })).sort((a, b) => a.l - b.l);
  const bright =
    sorted[Math.min(sorted.length - 1, Math.floor(LENS_BRIGHT_PERCENTILE * sorted.length))].c;
  if (meetsContract(bright)) return 0;
  // Escurecer só aumenta o contraste de todo papel (o texto somado satura em
  // branco antes do fundo), então a busca binária é válida.
  let lo = 0;
  let hi = LENS_MAX_ALPHA;
  if (!meetsContract(darken(bright, hi))) return LENS_MAX_ALPHA;
  while (hi - lo > 0.005) {
    const mid = (lo + hi) / 2;
    if (meetsContract(darken(bright, mid))) hi = mid;
    else lo = mid;
  }
  return Math.min(LENS_MAX_ALPHA, Math.ceil(hi * 100) / 100);
}

export function lensBlurPx(alpha: number): number {
  return Math.round(alpha * LENS_BLUR_PER_ALPHA);
}

/**
 * Amostra a capa (já carregada) na região da letra, como ela aparece na
 * janela: `object-fit: cover` sobre `frameWidth × frameHeight`, e só a faixa
 * onde a letra é cheia. Cada amostra já passa pelos scrims.
 *
 * A capa viva chega como `data:` (`artwork_data_url`), então o canvas não fica
 * contaminado; se ficar, a lente cai para 0 — o comportamento de antes.
 */
export function sampleLensRegion(
  image: HTMLImageElement,
  frameWidth: number,
  frameHeight: number,
  rect: { x: number; y: number; width: number; height: number },
): RGB[] {
  const iw = image.naturalWidth;
  const ih = image.naturalHeight;
  if (iw < 1 || ih < 1 || frameWidth < 1 || frameHeight < 1 || rect.height < 1) return [];
  const cols = Math.max(1, Math.round(frameWidth / SAMPLE_CELL));
  const rows = Math.max(1, Math.round(frameHeight / SAMPLE_CELL));
  // `object-fit: cover`: a escala que cobre a janela, com o excesso cortado
  // igualmente dos dois lados.
  const scale = Math.max(frameWidth / iw, frameHeight / ih);
  const srcW = frameWidth / scale;
  const srcH = frameHeight / scale;

  const canvas = document.createElement("canvas");
  canvas.width = cols;
  canvas.height = rows;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (context === null) return [];
  context.imageSmoothingQuality = "high";
  let data: Uint8ClampedArray;
  try {
    context.drawImage(image, (iw - srcW) / 2, (ih - srcH) / 2, srcW, srcH, 0, 0, cols, rows);
    data = context.getImageData(0, 0, cols, rows).data;
  } catch {
    return [];
  }

  const top = rect.y + rect.height * LENS_SAMPLE_START;
  const bottom = rect.y + rect.height * LENS_SAMPLE_END;
  const samples: RGB[] = [];
  for (let row = 0; row < rows; row++) {
    const y = ((row + 0.5) / rows) * frameHeight;
    if (y < top || y > bottom) continue;
    for (let col = 0; col < cols; col++) {
      const x = ((col + 0.5) / cols) * frameWidth;
      if (x < rect.x || x > rect.x + rect.width) continue;
      const i = (row * cols + col) * 4;
      samples.push(
        underScrims(
          { r: data[i] / 255, g: data[i + 1] / 255, b: data[i + 2] / 255 },
          y / frameHeight,
        ),
      );
    }
  }
  return samples;
}
