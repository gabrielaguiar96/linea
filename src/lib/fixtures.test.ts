import { describe, expect, test } from "bun:test";
import { COVERS, PFB_FIXTURES, fixtureFor } from "./fixtures";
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
});
