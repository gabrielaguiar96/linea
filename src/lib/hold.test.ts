// Origem: lyric-overlay-plus 346c2e17:src/lib/hold.test.ts
import { describe, expect, test } from "bun:test";

import { armHold, consumeHold, HOLD_SCANS, type Hold, seekArrived } from "./hold";

describe("retenção contra o poll", () => {
  test("sem retenção, o poll manda", () => {
    expect(consumeHold(null, true)).toEqual({ hold: null, apply: true });
  });

  test("segura enquanto o poll discorda", () => {
    let hold = armHold(true);
    // O dono apertou play; o player ainda reporta pausado.
    for (let i = 1; i < HOLD_SCANS; i++) {
      const r = consumeHold(hold, false);
      expect(r.apply).toBe(false);
      hold = r.hold!;
      expect(hold.remaining).toBe(HOLD_SCANS - i);
    }
  });

  test("solta CEDO no instante em que o poll concorda", () => {
    const hold = armHold(true);
    const r = consumeHold(hold, true);
    expect(r.apply).toBe(true);
    expect(r.hold).toBeNull();
  });

  test("esgotada, volta a obedecer o poll — travar no otimismo mentiria", () => {
    let ultimo: { hold: Hold<boolean> | null; apply: boolean } = {
      hold: armHold(true),
      apply: false,
    };
    for (let i = 0; i < HOLD_SCANS; i++) {
      ultimo = consumeHold(ultimo.hold, false);
    }
    expect(ultimo.apply).toBe(true);
    expect(ultimo.hold).toBeNull();
  });

  test("o seek concorda por PROXIMIDADE, não por igualdade", () => {
    const hold = armHold(30_000);
    // 1,2 s de diferença: chegou.
    expect(consumeHold(hold, 31_200, seekArrived).apply).toBe(true);
    // 4 s: ainda é a posição velha.
    expect(consumeHold(hold, 26_000, seekArrived).apply).toBe(false);
  });

  test("seekArrived é simétrico e respeita a tolerância", () => {
    expect(seekArrived(30_000, 31_500)).toBe(true);
    expect(seekArrived(31_500, 30_000)).toBe(true);
    expect(seekArrived(30_000, 31_501)).toBe(false);
  });
});
