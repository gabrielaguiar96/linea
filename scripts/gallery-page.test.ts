import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { SHOTS } from "./snapshots/shots";
import { MOCKUP_FRAMES, OWNER_DECISIONS, galleryPage } from "./gallery-page";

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
      { look: [], author: [], plan: [] },
    );
    expect(html.match(/<img /g)?.length).toBe(2);
    expect(html).toContain('src="playing-column-dark.png"');
    expect(html).toContain('src="playing-column-light.png"');
    expect(html).toContain("lote1.png");
    expect(html).toContain("-8px -31px");
  });

  test("the_column_is_the_right_hand_drawing_of_lote1", () => {
    // Spec 5.2(1): "lote 1, quadro da direita". The left one (x 8) has no top bar, title or transport.
    const sheet = pngSize(join(ASSETS, "lote1.png"));
    const frame = MOCKUP_FRAMES["playing-column"];
    expect("none" in frame).toBe(false);
    if ("none" in frame) return;
    expect(frame.sheet).toBe("lote1");
    expect(frame.x + frame.width / 2).toBeGreaterThan(sheet.width / 2);
    for (const name of ["playing-words", "playing-syncing", "playing-aux", "playing-nocover", "playing-long", "playing-rtl", "playing-auto-650", "playing-auto-700"]) {
      expect(MOCKUP_FRAMES[name], name).toEqual(frame);
    }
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
    // The darkness item: the capture next to lote 1's right-hand frame.
    const block = html.slice(owner, html.indexOf("<section>"));
    expect(block).toContain('src="playing-column-light.png"');
    expect(block).toContain("-346px -31px");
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
