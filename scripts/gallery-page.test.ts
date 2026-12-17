import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { SHOTS } from "./snapshots/shots";
import { type FrameRect, MOCKUP_FRAMES, OWNER_DECISIONS, SHEETS, galleryPage } from "./gallery-page";

const ASSETS = join(import.meta.dir, "../docs/specs/assets/2026-12-16-redesenho");

/** A PNG's size, from its IHDR chunk (the first one, right after the 8-byte signature). */
function pngSize(file: string): { width: number; height: number } {
  const head = readFileSync(file);
  return { width: head.readUInt32BE(16), height: head.readUInt32BE(20) };
}

const sheetSize = (sheet: string) => pngSize(join(ASSETS, `${sheet}.png`));

/** The crops of a frame: its one rect, or the dark and the light one. */
function rectsOf(frame: (typeof MOCKUP_FRAMES)[string]): FrameRect[] {
  if ("none" in frame) return [];
  return "dark" in frame ? [frame.dark, frame.light] : [frame];
}

/** The shots whose reference is the column's (spec 5.2(1)): the column at its sizes and contents. */
const COLUMN_SHOTS = ["playing-column", "playing-words", "playing-syncing", "playing-aux", "playing-nocover", "playing-long", "playing-rtl", "playing-auto-650", "playing-auto-700"];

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
    for (const [key, frame] of Object.entries(MOCKUP_FRAMES)) {
      for (const rect of rectsOf(frame)) {
        expect(SHEETS, key).toContain(rect.sheet);
        const sheet = sheetSize(rect.sheet);
        expect(rect.width, key).toBeGreaterThan(0);
        expect(rect.height, key).toBeGreaterThan(0);
        expect(rect.x, key).toBeGreaterThanOrEqual(0);
        expect(rect.y, key).toBeGreaterThanOrEqual(0);
        expect(rect.x + rect.width, key).toBeLessThanOrEqual(sheet.width);
        expect(rect.y + rect.height, key).toBeLessThanOrEqual(sheet.height);
      }
    }
  });

  test("the_page_pairs_both_tones_with_the_frame", () => {
    const html = galleryPage(
      [
        { name: "playing-column", tone: "dark", file: "playing-column-dark.png" },
        { name: "playing-column", tone: "light", file: "playing-column-light.png" },
      ],
      { "playing-column": { sheet: "lote1", x: 8, y: 31, width: 323, height: 510 } },
      { look: [], author: [], plan: [] },
    );
    expect(html.match(/<img /g)?.length).toBe(2);
    expect(html).toContain('src="playing-column-dark.png"');
    expect(html).toContain('src="playing-column-light.png"');
    expect(html).toContain("lote1.png");
    expect(html).toContain("-8px -31px");
  });

  test("the_column_is_the_sharp_cover_sheet_each_tone_beside_its_half", () => {
    // Spec 5.2(1), owner 2026-12-17: coluna-capa-nitida.png, the dark cover on the left half and the
    // light one on the right, each 380 × 600 as the column's shots.
    const sheet = sheetSize("coluna-capa-nitida");
    const frame = MOCKUP_FRAMES["playing-column"];
    expect("dark" in frame).toBe(true);
    if (!("dark" in frame)) return;
    for (const rect of [frame.dark, frame.light]) {
      expect(rect.sheet).toBe("coluna-capa-nitida");
      expect({ width: rect.width, height: rect.height }).toEqual({ width: 380, height: 600 });
    }
    expect(frame.dark.x + frame.dark.width).toBeLessThanOrEqual(sheet.width / 2);
    expect(frame.light.x).toBeGreaterThanOrEqual(sheet.width / 2);
    for (const name of COLUMN_SHOTS) expect(MOCKUP_FRAMES[name], name).toEqual(frame);
  });

  test("lote1s_left_drawing_is_never_the_reference", () => {
    // Spec 2's anti-objective: lote 1's left drawing ("sem o mouse", only the lyrics) has no top bar,
    // title or transport. It is the left one of the sheet's top row, which ends where frame 2 starts (y 586).
    const half = sheetSize("lote1").width / 2;
    for (const [key, frame] of Object.entries(MOCKUP_FRAMES)) {
      for (const rect of rectsOf(frame)) {
        if (rect.sheet === "lote1" && rect.y < 586) expect(rect.x + rect.width / 2, key).toBeGreaterThan(half);
      }
    }
  });

  test("a_frame_per_tone_shows_each_half_and_the_owner_item_its_tones", () => {
    const html = galleryPage(
      [
        { name: "playing-column", tone: "dark", file: "playing-column-dark.png" },
        { name: "playing-column", tone: "light", file: "playing-column-light.png" },
      ],
      MOCKUP_FRAMES,
      { look: [], author: [], plan: [] },
    );
    expect(html).toContain("coluna-capa-nitida.png");
    expect(html).toContain("-10px -8px");
    expect(html).toContain("-410px -8px");
    expect(html).toContain("desenho, escuro");
    expect(html).toContain("desenho, claro");
  });

  test("every_search_shot_uses_the_search_frame", () => {
    for (const key of Object.keys(MOCKUP_FRAMES)) {
      if (key.includes("search")) expect(MOCKUP_FRAMES[key], key).toEqual(MOCKUP_FRAMES["playing-search"]);
    }
  });

  test("the_width_of_a_shot_is_its_css_width", () => {
    const html = galleryPage([{ name: "x", tone: "dark", file: "x-dark.png", width: 380 }], {});
    expect(html).toContain('width="380"');
    expect(html).not.toContain("onload");
  });

  test("every_shot_the_owner_list_names_exists", () => {
    // The look items each point to a capture (a shot and a tone that the gallery takes); the spec's
    // author choices (section 8, 13 items) and the plan's decisions (8) follow, one line each.
    for (const item of OWNER_DECISIONS.look) {
      const shot = SHOTS.find((s) => (s.name ?? s.fixture) === item.shot.name);
      expect(shot, item.shot.name).toBeDefined();
      expect(shot?.tones, item.shot.name).toContain(item.shot.tone);
      expect(item.text.trim().length, item.shot.name).toBeGreaterThan(0);
    }
    expect(OWNER_DECISIONS.look.map((item) => `${item.shot.name}-${item.shot.tone}`)).toEqual([
      "playing-column-light",
      "playing-long-light",
      "playing-wide-dark",
      "nolyrics-light",
      "playing-aux-light",
    ]);
    expect(OWNER_DECISIONS.author.length).toBe(13);
    expect(OWNER_DECISIONS.plan.length).toBe(8);
  });

  test("the_owner_list_opens_the_page", () => {
    const shots = [
      { name: "playing-column", tone: "light", file: "playing-column-light.png", width: 380 },
      { name: "playing-aux", tone: "light", file: "playing-aux-light.png", width: 380 },
    ];
    const html = galleryPage(shots, MOCKUP_FRAMES);
    const owner = html.indexOf("Para o dono decidir");
    expect(owner).toBeGreaterThan(0);
    expect(owner).toBeLessThan(html.indexOf("<section>"));
    // The darkness item: the light capture next to the light half of the column's sheet, alone.
    const block = html.slice(owner, html.indexOf("<section>"));
    expect(block).toContain('src="playing-column-light.png"');
    expect(block).toContain("-410px -8px");
    expect(block).not.toContain("-10px -8px");
    // The aux line was never drawn: its capture, and the reason in the frame's place.
    expect(block).toContain('src="playing-aux-light.png"');
    expect(block).toContain("nunca desenhada");
    for (const line of [...OWNER_DECISIONS.author, ...OWNER_DECISIONS.plan]) expect(block).toContain(line.replace(/"/g, "&quot;"));
  });

  test("a_shot_with_no_frame_shows_the_reason", () => {
    const html = galleryPage([{ name: "x", tone: "dark", file: "x-dark.png" }], { x: { none: "nenhum quadro desenha isto" } });
    expect(html).toContain("nenhum quadro desenha isto");
    expect(html).not.toContain("lote1.png");
  });
});
