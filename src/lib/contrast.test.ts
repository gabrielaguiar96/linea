// Origem: lyric-overlay-plus 346c2e17:src/lib/lyricLens.test.ts
import { describe, expect, test } from "bun:test";
import { contrastRatio, over, relativeLuminance } from "./contrast";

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

  test("over_is_alpha_in_srgb", () => {
    const out = over({ r: 1, g: 1, b: 1 }, 0.3, { r: 0.2, g: 0.2, b: 0.2 });
    expect(out.r).toBeCloseTo(0.44, 5);
    expect(out.g).toBeCloseTo(0.44, 5);
    expect(out.b).toBeCloseTo(0.44, 5);
  });
});
