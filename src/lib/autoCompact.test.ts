// Origem: lyric-overlay-plus 346c2e17:src/lib/autoCompact.test.ts
import { describe, expect, test } from "bun:test";

import {
  COMPACT_DEBOUNCE_MS,
  COMPACT_SIZE,
  compactPresetSize,
  restoreStillValid,
  STATE_TICK_MS,
  wantsCompact,
} from "./autoCompact";

describe("auto-compactar sem letra", () => {
  test("sem letra e sem fila, compacta", () => {
    expect(wantsCompact("none", false, false)).toBe(true);
  });

  test("a FILA aberta cancela — ela precisa da altura mesmo sem letra", () => {
    expect(wantsCompact("none", true, false)).toBe(false);
  });

  test("o DOCK não compacta: encolher para 320×590 o faria CRESCER", () => {
    expect(wantsCompact("none", false, true)).toBe(false);
  });

  test("com letra na tela, nunca compacta", () => {
    for (const fase of ["found", "resolving", "idle"]) {
      expect(wantsCompact(fase, false, false)).toBe(false);
    }
  });

  test("o debounce existe para o `.none` transitório da troca de faixa", () => {
    // Dois tiques do estado mais folga: um "nada" mais curto que um tique pode durar dois tiques na UI.
    expect(STATE_TICK_MS).toBe(250);
    expect(COMPACT_DEBOUNCE_MS).toBe(600);
    expect(COMPACT_DEBOUNCE_MS).toBeGreaterThan(2 * STATE_TICK_MS);
  });
});

describe("preset enquanto sem letra", () => {
  const umaColuna = { width: 380, height: 600 };
  const dock = { width: 420, height: 56 };

  test("uma e duas colunas viram o canônico", () => {
    expect(compactPresetSize("oneColumn", umaColuna, true)).toEqual({ ...COMPACT_SIZE });
    expect(compactPresetSize("twoColumn", { width: 820, height: 560 }, true)).toEqual({
      ...COMPACT_SIZE,
    });
  });

  test("o dock continua dock", () => {
    expect(compactPresetSize("dock", dock, true)).toEqual(dock);
  });

  test("com letra, o preset é o preset", () => {
    expect(compactPresetSize("oneColumn", umaColuna, false)).toEqual(umaColuna);
  });
});

describe("restauração", () => {
  test("vale enquanto a janela ainda tem o tamanho que aplicamos", () => {
    expect(restoreStillValid({ width: 320, height: 590 }, { width: 320, height: 590 })).toBe(true);
  });

  test("o dono redimensionou: o tamanho DELE vence e a restauração cai", () => {
    expect(restoreStillValid({ width: 500, height: 700 }, { width: 320, height: 590 })).toBe(false);
  });

  test("sem compacto aplicado não há o que restaurar", () => {
    expect(restoreStillValid({ width: 320, height: 590 }, null)).toBe(false);
  });
});
