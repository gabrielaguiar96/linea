import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { SHOTS } from "./snapshots/shots";
import { MOCKUP_FRAMES, galleryPage } from "./gallery-page";

const ASSETS = join(import.meta.dir, "../docs/specs/assets/2026-12-16-redesenho");

/** A PNG's size, from its IHDR chunk (the first one, right after the 8-byte signature). */
function pngSize(file: string): { width: number; height: number } {
  const head = readFileSync(file);
  return { width: head.readUInt32BE(16), height: head.readUInt32BE(20) };
}

describe("gallery page", () => {
  test("every_shot_has_a_mockup_or_says_why_not", () => {
    for (const shot of SHOTS) {
      const key = shot.name ?? shot.fixture;
      const frame = MOCKUP_FRAMES[key];
      expect(frame, key).toBeDefined();
      if (frame && "none" in frame) expect(frame.none.trim().length, key).toBeGreaterThan(0);
    }
    const keys = new Set(SHOTS.map((shot) => shot.name ?? shot.fixture));
    for (const key of Object.keys(MOCKUP_FRAMES)) expect(keys.has(key), `${key} is not a shot`).toBe(true);
  });

  test("each_frame_is_inside_its_sheet", () => {
    const sheets = { lote1: pngSize(join(ASSETS, "lote1.png")), lote2: pngSize(join(ASSETS, "lote2.png")) };
    for (const [key, frame] of Object.entries(MOCKUP_FRAMES)) {
      if ("none" in frame) continue;
      const sheet = sheets[frame.sheet];
      expect(frame.width, key).toBeGreaterThan(0);
      expect(frame.height, key).toBeGreaterThan(0);
      expect(frame.x, key).toBeGreaterThanOrEqual(0);
      expect(frame.y, key).toBeGreaterThanOrEqual(0);
      expect(frame.x + frame.width, key).toBeLessThanOrEqual(sheet.width);
      expect(frame.y + frame.height, key).toBeLessThanOrEqual(sheet.height);
    }
  });

  test("the_page_pairs_both_tones_with_the_frame", () => {
    const html = galleryPage(
      [
        { name: "playing-column", tone: "dark", file: "playing-column-dark.png" },
        { name: "playing-column", tone: "light", file: "playing-column-light.png" },
      ],
      { "playing-column": { sheet: "lote1", x: 8, y: 31, width: 323, height: 510 } },
    );
    expect(html.match(/<img /g)?.length).toBe(2);
    expect(html).toContain('src="playing-column-dark.png"');
    expect(html).toContain('src="playing-column-light.png"');
    expect(html).toContain("lote1.png");
    expect(html).toContain("-8px -31px");
  });

  test("a_shot_with_no_frame_shows_the_reason", () => {
    const html = galleryPage([{ name: "x", tone: "dark", file: "x-dark.png" }], { x: { none: "nenhum quadro desenha isto" } });
    expect(html).toContain("nenhum quadro desenha isto");
    expect(html).not.toContain("lote1.png");
  });
});
