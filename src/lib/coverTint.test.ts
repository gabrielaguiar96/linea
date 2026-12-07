// Origem: lyric-overlay-plus 346c2e17:src/lib/coverTint.test.ts
import { describe, expect, test } from "bun:test";
import {
  brightnessScaled,
  clampSaturation,
  edgeTint,
  glassColorForWhiteLyrics,
  hsbToRgb,
  medianHSB,
  rgbToHsb,
  saturate,
  surfaceGradient,
} from "./coverTint";

/** Valores absolutos, tirados das regras do Swift — nunca das constantes daqui. */
describe("rgbToHsb", () => {
  test("vermelho puro", () => {
    const hsb = rgbToHsb(255, 0, 0);
    expect(hsb.h).toBe(0);
    expect(hsb.s).toBe(1);
    expect(hsb.b).toBe(1);
  });

  test("cinza não tem matiz nem croma", () => {
    const hsb = rgbToHsb(128, 128, 128);
    expect(hsb.s).toBe(0);
    expect(hsb.b).toBeCloseTo(0.502, 3);
  });

  test("ida e volta preserva a cor", () => {
    const back = hsbToRgb(rgbToHsb(31, 120, 200));
    expect(back).toEqual({ r: 31, g: 120, b: 200 });
  });
});

describe("clampSaturation", () => {
  test("o teto de 0.35 corta o croma de uma capa saturada", () => {
    expect(clampSaturation(0.9, 0.35)).toBe(0.35);
    expect(clampSaturation(0.2, 0.35)).toBe(0.2);
    expect(clampSaturation(-1, 0.35)).toBe(0);
  });
});

describe("brightnessScaled / saturate", () => {
  test("o brilho satura em 1 em vez de estourar", () => {
    expect(brightnessScaled({ h: 0.5, s: 0.3, b: 0.9 }, 1.2).b).toBe(1);
    expect(brightnessScaled({ h: 0.5, s: 0.3, b: 0.4 }, 0.5).b).toBeCloseTo(0.2, 6);
  });

  test("o croma também satura em 1", () => {
    expect(saturate({ h: 0.5, s: 0.95, b: 0.4 }, 1.12).s).toBe(1);
    expect(saturate({ h: 0.5, s: 0.5, b: 0.4 }, 1.12).s).toBeCloseTo(0.56, 6);
  });
});

describe("medianHSB", () => {
  test("é a mediana por BRILHO, não a média", () => {
    const median = medianHSB([
      { h: 0.1, s: 0.1, b: 0.9 },
      { h: 0.2, s: 0.2, b: 0.1 },
      { h: 0.3, s: 0.3, b: 0.5 },
    ]);
    expect(median?.b).toBe(0.5);
  });

  test("sem amostras não inventa cor", () => {
    expect(medianHSB([])).toBeNull();
  });
});

describe("edgeTint", () => {
  test("acima de 0.55 de brilho é capa clara: vidro em 0.72", () => {
    const tint = edgeTint({ h: 0.6, s: 0.8, b: 0.7 });
    expect(tint.isLight).toBe(true);
    expect(tint.color.b).toBe(0.72);
    // O croma já sai contido pelo teto.
    expect(tint.color.s).toBe(0.35);
  });

  test("capa escura e colorida fica em 0.26", () => {
    const tint = edgeTint({ h: 0.6, s: 0.5, b: 0.2 });
    expect(tint.isLight).toBe(false);
    expect(tint.color.b).toBe(0.26);
  });

  // A regra de exceção: quase sem cor, o vidro escuro é um pouco MAIS claro.
  test("capa escura e quase cinza (croma < 0.18) fica em 0.32", () => {
    expect(edgeTint({ h: 0.6, s: 0.1, b: 0.2 }).color.b).toBe(0.32);
  });

  test("0.55 exato ainda é escuro — a porta é estritamente maior", () => {
    expect(edgeTint({ h: 0.6, s: 0.5, b: 0.55 }).isLight).toBe(false);
  });
});

describe("glassColorForWhiteLyrics", () => {
  test("a capa clara escurece 15%, a escura clareia 15%", () => {
    expect(glassColorForWhiteLyrics({ h: 0.6, s: 0.35, b: 0.72 }, true).b).toBeCloseTo(0.612, 6);
    expect(glassColorForWhiteLyrics({ h: 0.6, s: 0.35, b: 0.26 }, false).b).toBeCloseTo(0.299, 6);
  });
});

describe("surfaceGradient", () => {
  test("as duas pontas são 1.2 e 0.5 de brilho sobre a cor realçada", () => {
    // b = 0.5 → topo 0.6, base 0.25; cinza puro para o valor ser conferível.
    const { top, bottom } = surfaceGradient({ h: 0, s: 0, b: 0.5 });
    expect(top).toBe("rgb(153, 153, 153)");
    expect(bottom).toBe("rgb(64, 64, 64)");
  });
});
