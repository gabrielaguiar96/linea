// Origem: lyric-overlay-plus 346c2e17:src/lib/playhead.test.ts
import { describe, expect, test } from "bun:test";
import {
  APPROXIMATE_CUE_MS,
  AUTO_FOLLOW_SUPPRESS_MS,
  interpolatedPositionMs,
  shouldAutoFollow,
} from "./playhead";

const playing = {
  positionMs: 10_000,
  lastUpdatedAt: 1_000_000,
  playbackState: "playing",
};

describe("interpolatedPositionMs", () => {
  test("tocando, avança com o relógio", () => {
    expect(interpolatedPositionMs(playing, 1_000_000)).toBe(10_000);
    expect(interpolatedPositionMs(playing, 1_002_500)).toBe(12_500);
  });

  test("pausado, fica onde o snapshot mediu", () => {
    const paused = { ...playing, playbackState: "paused" };
    expect(interpolatedPositionMs(paused, 1_060_000)).toBe(10_000);
  });

  test("respeita a velocidade de reprodução", () => {
    expect(interpolatedPositionMs({ ...playing, playbackRate: 2 }, 1_001_000)).toBe(12_000);
    expect(interpolatedPositionMs({ ...playing, playbackRate: 0.5 }, 1_001_000)).toBe(10_500);
  });

  test("não passa da duração", () => {
    const near = { ...playing, durationMs: 11_000 };
    expect(interpolatedPositionMs(near, 1_009_000)).toBe(11_000);
  });

  test("duração 0 (HLS) não trava a posição em zero", () => {
    const hls = { ...playing, durationMs: 0 };
    expect(interpolatedPositionMs(hls, 1_001_000)).toBe(11_000);
  });

  test("um lastUpdatedAt no futuro não puxa a posição para trás", () => {
    // Acontece quando os relógios saem de sincronia; sem o piso, a letra
    // andaria PARA TRÁS sozinha.
    expect(interpolatedPositionMs(playing, 999_000)).toBe(10_000);
  });

  test("sem posição reportada, começa do zero em vez de quebrar", () => {
    expect(interpolatedPositionMs({ ...playing, positionMs: null }, 1_001_000)).toBe(1_000);
  });
});

describe("auto-follow depois da rolagem manual", () => {
  test("sem rolagem manual, segue sempre", () => {
    expect(shouldAutoFollow(null, 10_000)).toBe(true);
  });

  test("cala durante a janela", () => {
    expect(shouldAutoFollow(10_000, 10_001)).toBe(false);
    expect(shouldAutoFollow(10_000, 13_999)).toBe(false);
  });

  test("volta a seguir quando a janela expira — a vista não fica presa fora da linha", () => {
    expect(shouldAutoFollow(10_000, 14_000)).toBe(true);
    expect(shouldAutoFollow(10_000, 20_000)).toBe(true);
  });

  test("a janela é a mesma do gêmeo", () => {
    expect(AUTO_FOLLOW_SUPPRESS_MS).toBe(4_000);
    expect(APPROXIMATE_CUE_MS).toBe(4_000);
  });
});
