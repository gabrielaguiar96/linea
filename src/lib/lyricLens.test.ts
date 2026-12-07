// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricLens.test.ts
import { describe, expect, test } from "bun:test";
import {
  contrastRatio,
  darken,
  LENS_MAX_ALPHA,
  lensBlurPx,
  lensTintAlpha,
  meetsContract,
  plusLighter,
  relativeLuminance,
  roleContrasts,
  underScrims,
} from "./lyricLens";

const hex = (h: string) => ({
  r: Number.parseInt(h.slice(1, 3), 16) / 255,
  g: Number.parseInt(h.slice(3, 5), 16) / 255,
  b: Number.parseInt(h.slice(5, 7), 16) / 255,
});
const WHITE = { r: 1, g: 1, b: 1 };
const BLACK = { r: 0, g: 0, b: 0 };

describe("WCAG", () => {
  test("branco sobre preto é 21:1", () => {
    expect(contrastRatio(relativeLuminance(WHITE), relativeLuminance(BLACK))).toBeCloseTo(21, 5);
  });

  test("a ordem dos argumentos não importa", () => {
    expect(contrastRatio(0.2, 0.9)).toBe(contrastRatio(0.9, 0.2));
  });

  test("luminância do #101216, o fundo que o contrato assumia", () => {
    expect(relativeLuminance(hex("#101216"))).toBeCloseTo(0.0063, 3);
  });
});

describe("composição", () => {
  test("escurecer é multiplicar em sRGB, não em luz linear", () => {
    const out = darken({ r: 0.8, g: 0.5, b: 0.2 }, 0.25);
    expect(out.r).toBeCloseTo(0.6, 6);
    expect(out.g).toBeCloseTo(0.375, 6);
    expect(out.b).toBeCloseTo(0.15, 6);
  });

  test("plus-lighter SOMA a opacidade ao fundo e satura em 1", () => {
    const out = plusLighter({ r: 0.1, g: 0.6, b: 0.9 }, 0.55);
    expect(out.r).toBeCloseTo(0.65, 6);
    expect(out.g).toBe(1);
    expect(out.b).toBe(1);
  });

  test("os scrims: véu 0.18 em tudo, vinheta 0.12 no meio e 0.5 no topo", () => {
    expect(underScrims(WHITE, 0.45).r).toBeCloseTo(0.82 * 0.88, 6);
    expect(underScrims(WHITE, 0).r).toBeCloseTo(0.82 * 0.5, 6);
    // Entre 0 (0.5) e 0.35 (0.12), a vinheta é linear.
    expect(underScrims(WHITE, 0.175).r).toBeCloseTo(0.82 * (1 - 0.31), 6);
  });
});

describe("o modelo bate com a tela medida", () => {
  // Medido em 2026-09-30 no fixture `playing1col-bright` (380×600): a linha
  // atual, perto de y = 0.46 da janela, dava 2.25:1 contra o fundo real.
  test("fixture claro, sem lente: linha atual ≈ 2.25:1", () => {
    const bg = underScrims(hex("#ebf1e3"), 0.46);
    expect(roleContrasts(bg).current).toBeGreaterThan(2.1);
    expect(roleContrasts(bg).current).toBeLessThan(2.4);
  });

  // E no fixture escuro a atual dava 17.5:1.
  test("fixture escuro, sem lente: linha atual bem acima de 4.5:1", () => {
    const bg = underScrims(hex("#251d34"), 0.46);
    expect(roleContrasts(bg).current).toBeGreaterThan(14);
  });
});

describe("lensTintAlpha", () => {
  const darkCover = [hex("#131725"), hex("#251d34"), hex("#362242")].map((c) =>
    underScrims(c, 0.5),
  );

  test("capa escura não recebe lente nenhuma — fica igual a hoje", () => {
    expect(lensTintAlpha(darkCover)).toBe(0);
  });

  test("sem amostra, sem lente", () => {
    expect(lensTintAlpha([])).toBe(0);
  });

  test("capa clara recebe a MENOR tinta que cumpre o contrato", () => {
    const bright = [underScrims(hex("#ebf1e3"), 0.5)];
    const alpha = lensTintAlpha(bright);
    expect(alpha).toBeGreaterThan(0);
    expect(meetsContract(darken(bright[0], alpha))).toBe(true);
    // Um passo a menos já não cumpriria: é o mínimo, não um chute folgado.
    expect(meetsContract(darken(bright[0], alpha - 0.02))).toBe(false);
  });

  test("com a tinta calculada, os três papéis cumprem cada um o seu piso", () => {
    const bg = darken(underScrims(WHITE, 0.5), lensTintAlpha([underScrims(WHITE, 0.5)]));
    const c = roleContrasts(bg);
    expect(c.current).toBeGreaterThanOrEqual(4.5);
    expect(c.previous).toBeGreaterThanOrEqual(3);
    expect(c.next).toBeGreaterThanOrEqual(3);
    expect(c.inactive).toBeGreaterThanOrEqual(3);
  });

  // Dirty Wings: vermelho escuro com uma lua branca ocupando ~30% da região.
  // A mediana é vermelha e passaria; quem decide é o pedaço CLARO.
  test("lua branca num vermelho: a parte clara manda, não a média", () => {
    const red = underScrims(hex("#8c1418"), 0.5);
    const moon = underScrims(hex("#e6e6e6"), 0.5);
    const samples = [...Array(70).fill(red), ...Array(30).fill(moon)];
    const alpha = lensTintAlpha(samples);
    // O vermelho sozinho não pediria lente; a mistura pede a tinta da LUA.
    expect(lensTintAlpha([red])).toBe(0);
    expect(alpha).toBeGreaterThan(0);
    expect(alpha).toBe(lensTintAlpha([moon]));
    expect(meetsContract(darken(moon, alpha))).toBe(true);
    expect(meetsContract(darken(red, alpha))).toBe(true);
  });

  test("um cisco claro isolado (<3%) não escurece a capa inteira", () => {
    const dark = underScrims(hex("#202020"), 0.5);
    const speck = underScrims(WHITE, 0.5);
    expect(lensTintAlpha([...Array(98).fill(dark), ...Array(2).fill(speck)])).toBe(0);
    // Já um detalhe claro que ocupa 5% da região é texto passando por cima.
    expect(lensTintAlpha([...Array(95).fill(dark), ...Array(5).fill(speck)])).toBeGreaterThan(0);
  });

  test("mais clara nunca pede menos tinta", () => {
    let previous = 0;
    for (let v = 0; v <= 255; v += 15) {
      const c = underScrims({ r: v / 255, g: v / 255, b: v / 255 }, 0.5);
      const alpha = lensTintAlpha([c]);
      expect(alpha).toBeGreaterThanOrEqual(previous);
      previous = alpha;
    }
  });

  test("respeita o teto", () => {
    expect(lensTintAlpha([WHITE])).toBeLessThanOrEqual(LENS_MAX_ALPHA);
  });
});

describe("lensBlurPx", () => {
  test("sem tinta não há vidro: a capa escura continua nítida", () => {
    expect(lensBlurPx(0)).toBe(0);
  });

  test("o desfoque cresce com a tinta", () => {
    expect(lensBlurPx(0.6)).toBeGreaterThan(lensBlurPx(0.3));
    expect(lensBlurPx(0.3)).toBeGreaterThan(0);
  });
});
