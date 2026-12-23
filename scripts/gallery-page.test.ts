import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { SHOTS } from "./snapshots/shots";
import { DRIFT_NOTES, type FrameRect, MOCKUP_FRAMES, SHEETS, galleryPage } from "./gallery-page";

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
const COLUMN_SHOTS = ["playing-column", "playing-words", "playing-syncing", "playing-aux", "playing-nocover", "playing-long", "playing-rtl", "playing-auto-600"];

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
      { kept: [], decided: [], undrawn: [] },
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
      { kept: [], decided: [], undrawn: [] },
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

  test("every_shot_the_drift_notes_name_exists", () => {
    // Each note points to a capture (a shot and a tone the gallery takes) and says why in one sentence,
    // asking nothing.
    const all = [...DRIFT_NOTES.kept, ...DRIFT_NOTES.decided, ...DRIFT_NOTES.undrawn];
    for (const note of all) {
      const shot = SHOTS.find((s) => (s.name ?? s.fixture) === note.shot.name);
      expect(shot, note.shot.name).toBeDefined();
      expect(shot?.tones, note.shot.name).toContain(note.shot.tone);
      expect(note.text.trim().length, note.shot.name).toBeGreaterThan(0);
      expect(note.text, note.shot.name).not.toContain("?");
    }
    expect(DRIFT_NOTES.kept.map((note) => `${note.shot.name}-${note.shot.tone}`)).toEqual([
      "youtube-below-search-dark",
      "youtube-beside-search-dark",
      "idle-search-dark",
      "youtube-beside-search-760-dark",
      "youtube-below-queue-dark",
      "youtube-loading-dark",
      "youtube-blocked-dark",
      "youtube-blocked-light",
      "playing-auto-700-dark",
    ]);
    // The owner's decisions of 2026-12-17: the column's sharp cover, the pill's one word, the ≡ of the regular
    // window (the column and idle), the bar's controls always shown, the pill's reserved lane, the line above
    // that never vanishes and the first line in its slot; and of 2026-12-23: the YouTube window that hugs its
    // content, and the one that cannot.
    expect(DRIFT_NOTES.decided.map((note) => `${note.shot.name}-${note.shot.tone}`)).toEqual([
      "playing-column-dark",
      "youtube-lyrics-syncing-dark",
      "playing-column-light",
      "idle-dark",
      "dock-dark",
      "playing-sync-done-dark",
      "youtube-above-two-dark",
      "youtube-beside-first-dark",
      "youtube-beside-lyrics-dark",
      "youtube-beside-lyrics-960x600-dark",
    ]);
    // What no frame draws says so in the frame's place.
    for (const note of DRIFT_NOTES.undrawn) expect(note.frame !== undefined && "none" in note.frame, note.shot.name).toBe(true);
    // Notes that are no longer true stay out: the regular window has the "+" and the queue, the current row
    // has no actions, and the aux line has no floor of its own.
    const text = all.map((note) => note.text).join("\n");
    expect(text).not.toContain("não tem o \"+\"");
    expect(text).not.toContain("mantém as ações");
    expect(text).not.toContain("nunca abaixo de 0,28");
    // The YouTube mode beside no longer leaves its extra height under the strip.
    expect(text).not.toContain("sobra fundo sob a linha de informação");
  });

  test("the_drift_notes_open_the_page_and_ask_nothing", () => {
    const shots = [
      { name: "youtube-below-search", tone: "dark", file: "youtube-below-search-dark.png", width: 520 },
      { name: "dock", tone: "dark", file: "dock-dark.png", width: 420 },
      { name: "idle", tone: "dark", file: "idle-dark.png", width: 320 },
      { name: "playing-column", tone: "dark", file: "playing-column-dark.png", width: 380 },
      { name: "playing-aux", tone: "light", file: "playing-aux-light.png", width: 380 },
    ];
    const html = galleryPage(shots, MOCKUP_FRAMES);
    const top = html.indexOf("O que ainda difere do desenho, e por quê");
    expect(top).toBeGreaterThan(0);
    expect(top).toBeLessThan(html.indexOf("<section>"));
    const block = html.slice(top, html.indexOf("<section>"));
    expect(html).not.toContain("Para o dono decidir");
    expect(block).not.toContain("?");
    const decided = block.indexOf("Mudou por decisão sua em 2026-12-17");
    const undrawn = block.indexOf("O que nenhum quadro desenha");
    expect(decided).toBeGreaterThan(0);
    expect(undrawn).toBeGreaterThan(decided);
    // A kept note: the search's capture next to the search frame of lote 2, before the decisions.
    expect(block.slice(0, decided)).toContain('src="youtube-below-search-dark.png"');
    expect(block.slice(0, decided)).toContain("-405px -444px");
    // A note whose capture is out of this round says so.
    expect(block.slice(0, decided)).toContain("youtube-loading-dark: fora desta rodada");
    // The owner's decisions: the column's capture next to the dark half of its sheet, the bar's next to lote
    // 1's bar, and the idle ≡ next to the idle frame.
    const decisions = block.slice(decided, undrawn);
    expect(decisions).toContain('src="playing-column-dark.png"');
    expect(decisions).toContain("-10px -8px");
    expect(decisions).toContain('src="dock-dark.png"');
    expect(decisions).toContain("-8px -1107px");
    expect(decisions).toContain('src="idle-dark.png"');
    expect(decisions).toContain("-8px -860px");
    // What no frame draws, last: the aux line's capture, and the reason in the frame's place.
    expect(block.slice(undrawn)).toContain('src="playing-aux-light.png"');
    expect(block.slice(undrawn)).toContain("nenhum quadro desenha a linha auxiliar");
    for (const note of [...DRIFT_NOTES.kept, ...DRIFT_NOTES.decided, ...DRIFT_NOTES.undrawn]) expect(block).toContain(note.text.replace(/"/g, "&quot;"));
  });

  test("a_shot_with_no_frame_shows_the_reason", () => {
    const html = galleryPage([{ name: "x", tone: "dark", file: "x-dark.png" }], { x: { none: "nenhum quadro desenha isto" } });
    expect(html).toContain("nenhum quadro desenha isto");
    expect(html).not.toContain("lote1.png");
  });
});
