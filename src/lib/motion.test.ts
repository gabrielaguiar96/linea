// Origem: lyric-overlay-plus 346c2e17:src/lib/motion.test.ts
import { describe, expect, test } from "bun:test";

import {
  DURATION,
  ms,
  REDUCED_S,
  reduceDuration,
  SPRING,
  springToCubicBezier,
  windowFrameDuration,
} from "./motion";

describe("tokens de movimento", () => {
  test("as durações são as do gêmeo, verbatim", () => {
    // Estes números vieram de ajuste por relato do dono; se algum mudar aqui
    // sem mudar no Swift, as duas UIs passam a se mover diferente.
    expect(DURATION.windowFrame).toBe(0.95);
    expect(DURATION.windowFrameReduced).toBe(0.28);
    expect(DURATION.hover).toBe(0.12);
    expect(DURATION.lyricWordHighlight).toBe(0.1);
    expect(DURATION.lyricScroll).toBe(0.25);
    expect(DURATION.paletteCrossfade).toBe(0.55);
    expect(DURATION.loadingShimmer).toBe(1.2);
  });

  test("as oito molas existem com os valores do gêmeo", () => {
    expect(Object.keys(SPRING)).toHaveLength(8);
    expect(SPRING.morph).toEqual({ response: 0.95, dampingFraction: 0.9, blendDuration: 0 });
    expect(SPRING.crisp).toEqual({ response: 0.15, dampingFraction: 0.96, blendDuration: 0 });
  });
});

describe("mola → cubic-bezier", () => {
  test("mola RÁPIDA e amortecida dá animação curta", () => {
    // `crisp` existe justamente para as linhas da fila assentarem sem rabo.
    const r = springToCubicBezier(SPRING.crisp);
    expect(r.durationS).toBeLessThan(0.2);
    expect(r.css).toStartWith("cubic-bezier(");
  });

  test("mola LENTA dá animação longa — o morph é o caso do dono", () => {
    const r = springToCubicBezier(SPRING.morph);
    expect(r.durationS).toBeGreaterThan(springToCubicBezier(SPRING.crisp).durationS);
  });

  test("nenhuma mola vira animação eterna", () => {
    for (const nome of Object.keys(SPRING) as (keyof typeof SPRING)[]) {
      const r = springToCubicBezier(SPRING[nome]);
      expect(r.durationS).toBeGreaterThan(0);
      expect(r.durationS).toBeLessThanOrEqual(1.5);
      expect(r.css).toMatch(/^cubic-bezier\(-?[\d.]+, -?[\d.]+, [\d.]+, [\d.]+\)$/);
    }
  });

  test("mais amortecida arranca mais decidida", () => {
    // `crisp` (ζ=0.96) contra `bouncy` (ζ=0.55): o primeiro ponto de controle
    // em x é MENOR na mais amortecida — sai do lugar antes.
    const x = (s: string) => Number(/^cubic-bezier\(([-\d.]+)/.exec(s)?.[1] ?? NaN);
    expect(x(springToCubicBezier(SPRING.crisp).css)).toBeLessThan(
      x(springToCubicBezier(SPRING.bouncy).css),
    );
  });
});

describe("movimento reduzido", () => {
  test("encurta, NÃO desliga — o estado final segue pelo mesmo caminho", () => {
    expect(reduceDuration(DURATION.paletteCrossfade, true)).toBe(REDUCED_S);
    expect(REDUCED_S).toBeGreaterThan(0);
    expect(reduceDuration(DURATION.paletteCrossfade, false)).toBe(0.55);
  });

  test("a moldura da janela tem duração PRÓPRIA no reduzido", () => {
    // Não é 0,01: o gêmeo usa 0,28 aqui, porque a janela redimensionando de
    // uma vez é pior que um movimento curto.
    expect(windowFrameDuration(true)).toBe(0.28);
    expect(windowFrameDuration(false)).toBe(0.95);
  });

  test("ms converte para o que setTimeout entende", () => {
    expect(ms(DURATION.windowFrame)).toBe(950);
    expect(ms(REDUCED_S)).toBe(10);
  });
});

describe("o CSS e o TS não podem divergir", () => {
  test("cada duração do módulo tem a variável CSS com o MESMO valor", async () => {
    const css = await Bun.file(new URL("../tokens.css", import.meta.url)).text();
    const paraCss = (nome: string) =>
      "--motion-" + nome.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    const apelido: Record<string, string> = {
      lyricWordHighlight: "--motion-lyric-word",
      lyricScroll: "--motion-lyric-scroll",
    };
    for (const [nome, valor] of Object.entries(DURATION)) {
      const varname = apelido[nome] ?? paraCss(nome);
      const m = new RegExp(`${varname}:\\s*([\\d.]+)s`).exec(css);
      expect(m, `faltou ${varname} em tokens.css`).not.toBeNull();
      expect(Number(m![1]), `${varname} diverge de motion.ts`).toBe(valor);
    }
  });
});
