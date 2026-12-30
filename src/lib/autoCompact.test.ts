// Origem: lyric-overlay-plus 346c2e17:src/lib/autoCompact.test.ts
import { describe, expect, test } from "bun:test";

import {
  COMPACT_DEBOUNCE_MS,
  compactSize,
  restoreStillValid,
  STATE_TICK_MS,
  wantsCompact,
} from "./autoCompact";
import { BOTTOM_BLOCK, NO_LYRICS, PROGRESS } from "./look";

describe("auto-compactar sem letra", () => {
  test("sem letra e sem fila, compacta", () => {
    expect(wantsCompact("none", false, false)).toBe(true);
  });

  test("a FILA aberta cancela — ela precisa da altura mesmo sem letra", () => {
    expect(wantsCompact("none", true, false)).toBe(false);
  });

  test("o DOCK não compacta: encolher para o mini-player o faria CRESCER", () => {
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

describe("compactSize", () => {
  test("each_screen_has_its_contents_size", () => {
    expect(compactSize({ surface: "idle", panelOpen: false, stalled: false })).toEqual({ width: 320, height: 252 });
    expect(compactSize({ surface: "nolyrics", panelOpen: false, stalled: false })).toEqual({ width: 320, height: 488 });
  });

  test("a_panel_or_the_retry_pill_takes_a_tall_one", () => {
    for (const surface of ["idle", "nolyrics"] as const) {
      expect(compactSize({ surface, panelOpen: true, stalled: false })).toEqual({ width: 320, height: 528 });
    }
    // The pill's: its block, with the drawn air over the progress, fills it, and a panel that opens moves no border.
    const n = NO_LYRICS;
    const over = n.titleRow + n.artistGap + n.artistRow + n.statusGap + n.statusRow + n.retryGap + n.retry + n.progressGap;
    const tall = n.cover + n.coverGap + over + PROGRESS.height + BOTTOM_BLOCK.timeGap + BOTTOM_BLOCK.timeRow + BOTTOM_BLOCK.transportGap + BOTTOM_BLOCK.transportRow + BOTTOM_BLOCK.marginBottom;
    for (const panelOpen of [false, true]) expect(compactSize({ surface: "nolyrics", panelOpen, stalled: true })).toEqual({ width: 320, height: Math.ceil(tall) });
    // Nothing playing has no lyrics to retry.
    expect(compactSize({ surface: "idle", panelOpen: false, stalled: true })).toEqual({ width: 320, height: 252 });
  });
});

describe("restauração", () => {
  test("vale enquanto a janela ainda tem o tamanho que aplicamos", () => {
    expect(restoreStillValid({ width: 320, height: 528 }, { width: 320, height: 528 })).toBe(true);
    // Whichever of the mini-player's sizes was applied, never one constant.
    expect(restoreStillValid({ width: 320, height: 252 }, { width: 320, height: 252 })).toBe(true);
    expect(restoreStillValid({ width: 320, height: 252 }, { width: 320, height: 528 })).toBe(false);
  });

  test("o dono redimensionou: o tamanho DELE vence e a restauração cai", () => {
    expect(restoreStillValid({ width: 500, height: 700 }, { width: 320, height: 528 })).toBe(false);
  });

  test("sem compacto aplicado não há o que restaurar", () => {
    expect(restoreStillValid({ width: 320, height: 528 }, null)).toBe(false);
  });
});
