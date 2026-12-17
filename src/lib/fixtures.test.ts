import { describe, expect, test } from "bun:test";
import { COVERS, INSTRUMENTAL_DURATION_MS, INSTRUMENTAL_LINES, INSTRUMENTAL_POSITION_MS, PFB_FIXTURES, fixtureFor } from "./fixtures";
import { instrumentalDisplayLines, instrumentalEndsAtMs, instrumentalFillProgress } from "./instrumental";
import { SHOTS } from "../../scripts/snapshots/shots";

describe("fixtures", () => {
  test("every_fixture_wears_both_tones", () => {
    for (const name of Object.keys(PFB_FIXTURES)) {
      if (PFB_FIXTURES[name].cover === null) continue;
      const dark = fixtureFor(name, "dark");
      const light = fixtureFor(name, "light");
      expect(dark?.cover).not.toBe(light?.cover);
      expect(light?.cover).toBe(COVERS.light);
    }
  });

  test("every_shot_names_a_fixture", () => {
    for (const shot of SHOTS) expect(PFB_FIXTURES[shot.fixture]).toBeDefined();
  });

  test("every_fixture_is_shot", () => {
    const shot = new Set(SHOTS.map((s) => s.fixture));
    for (const name of Object.keys(PFB_FIXTURES)) expect(shot.has(name), `${name} has no shot`).toBe(true);
  });

  test("the_instrumental_fixture_has_one_gap_as_drawn", () => {
    // Lote 2, the instrumental frame: one row of dots between two lines, two dots filled and the third not.
    const shown = instrumentalDisplayLines(INSTRUMENTAL_LINES, { synced: true, approximateTiming: false, durationMs: INSTRUMENTAL_DURATION_MS });
    const rows = shown.flatMap((line, index) => (line.isInstrumental ? [index] : []));
    expect(rows).toEqual([1]);
    expect(PFB_FIXTURES["playing-instrumental"].currentLineId).toBe(shown[1].id);
    const progress = instrumentalFillProgress(INSTRUMENTAL_POSITION_MS, shown[1].timestampMs ?? 0, instrumentalEndsAtMs(shown, 1));
    expect(progress).toBeCloseTo(0.7, 2);
  });
});
