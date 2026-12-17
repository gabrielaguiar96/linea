// Origem: lyric-overlay-plus 346c2e17:src/lib/twoColumn.test.ts
import { describe, expect, test } from "bun:test";
import { smoothstep, twoColumnProgress } from "./twoColumn";

/**
 * Os números aqui são ABSOLUTOS, nunca escritos em termos das constantes do
 * módulo. Um caso escrito como `expect(twoColumnProgress(MIN)).toBe(0)` é
 * auto-consistente com qualquer valor errado — foi assim que um 700 virou 640
 * sem nenhum vermelho. A referência é `PlayingSurfaceGeometry.swift` e
 * `DesignSystem.swift:486`.
 */

describe("smoothstep", () => {
  test("satura fora de [0,1] e é simétrico no meio", () => {
    expect(smoothstep(-1)).toBe(0);
    expect(smoothstep(0)).toBe(0);
    expect(smoothstep(0.5)).toBe(0.5);
    expect(smoothstep(1)).toBe(1);
    expect(smoothstep(2)).toBe(1);
  });

  test("é suave nas pontas: perto de 0 anda menos que linear", () => {
    expect(smoothstep(0.1)).toBeCloseTo(0.028, 6);
    expect(smoothstep(0.9)).toBeCloseTo(0.972, 6);
  });
});

describe("twoColumnProgress", () => {
  test("as fronteiras do morph são 700 e 800", () => {
    expect(twoColumnProgress(699)).toBe(0);
    expect(twoColumnProgress(700)).toBe(0);
    expect(twoColumnProgress(750)).toBe(0.5);
    expect(twoColumnProgress(800)).toBe(1);
    expect(twoColumnProgress(801)).toBe(1);
  });

  test("larguras pequenas e o preset de 1 coluna ficam em 0", () => {
    expect(twoColumnProgress(320)).toBe(0);
    expect(twoColumnProgress(380)).toBe(0);
  });

  test("o preset de 2 colunas (820) é 2 colunas PURAS", () => {
    expect(twoColumnProgress(820)).toBe(1);
  });

  test("dentro do vão cresce com a largura", () => {
    expect(twoColumnProgress(725)).toBeCloseTo(0.15625, 6);
    expect(twoColumnProgress(775)).toBeCloseTo(0.84375, 6);
  });
});
