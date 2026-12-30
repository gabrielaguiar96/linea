import { describe, expect, test } from "bun:test";
import { FLIGHT_S, type Flight, SIZE_STEP, WEIGHT_STEP, away, during, inSteps, landed, speeds } from "./morph";

const at = (s: number) => s * 1000;
const rest = (from: Record<string, number>): Flight => ({ from, speed: {}, startedAtMs: 0 });

describe("the forms' spring", () => {
  test("leaves from rest where it was and lands where it goes, in about a second", () => {
    const flight = rest({ x: 0, y: 500 });
    const to = { x: 360, y: 100 };
    expect(during(flight, to, 0)).toEqual({ x: 0, y: 500 });
    expect(speeds(flight, to, 0) as object).toEqual({ x: 0, y: 0 });
    expect(FLIGHT_S).toBeGreaterThan(0.8);
    expect(FLIGHT_S).toBeLessThan(1.1);
    expect(landed(flight, at(FLIGHT_S) - 1)).toBe(false);
    expect(landed(flight, at(FLIGHT_S) + 1)).toBe(true);
    expect(Math.abs(during(flight, to, at(FLIGHT_S)).x - 360)).toBeLessThan(1);
  });

  test("takes every measure the same share of the way", () => {
    const flight = rest({ x: 0, y: 500 });
    for (const s of [0.05, 0.2, 0.5, 0.9]) {
      const now = during(flight, { x: 360, y: 100 }, at(s));
      expect(now.x / 360).toBeCloseTo((500 - now.y) / 400, 9);
      expect(now.x / 360).toBeCloseTo(1 - away(flight, at(s)), 9);
    }
  });

  test("interrupted, goes on from where it is at the speed it has, with no jump", () => {
    const first = rest({ x: 0 });
    const turn = at(0.25);
    const second: Flight = { from: during(first, { x: 360 }, turn), speed: speeds(first, { x: 360 }, turn), startedAtMs: turn };
    expect(during(second, { x: 0 }, turn).x).toBeCloseTo(during(first, { x: 360 }, turn).x, 9);
    // The first step after the turn is the one it would have made.
    const step = 1;
    expect(during(second, { x: 0 }, turn + step).x).toBeCloseTo(during(first, { x: 360 }, turn + step).x, 1);
    expect(Math.abs(during(second, { x: 0 }, turn + at(FLIGHT_S)).x)).toBeLessThan(2);
  });

  test("never passes the place by a pixel anyone sees", () => {
    const flight = rest({ x: 0 });
    for (let ms = 0; ms < 1_200; ms += 8) expect(during(flight, { x: 960 }, ms).x).toBeLessThan(961);
  });
});

describe("the fonts on the way", () => {
  test("are_a_few_in_a_whole_flight_and_not_one_for_every_frame", () => {
    const flight = rest({ weight: 650, size: 10.5 });
    const seen = { weights: new Set<number>(), sizes: new Set<number>() };
    for (let frame = 0; frame <= FLIGHT_S * 120; frame += 1) {
      const now = during(flight, { weight: 700, size: 11 }, at(frame / 120));
      seen.weights.add(inSteps(now.weight, WEIGHT_STEP));
      seen.sizes.add(inSteps(now.size, SIZE_STEP));
    }
    expect([...seen.weights].sort()).toEqual([650, 660, 670, 680, 690, 700]);
    expect([...seen.sizes].sort((a, b) => a - b)).toEqual([10.5, 10.75, 11]);
  });
});
