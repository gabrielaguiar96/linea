// The backdrop reads its cover once per cover: a resize across the column's width (which changes the look,
// and with it the grid each look would read) must never read the cover again. The read is an `$effect`,
// which Svelte re-runs on any state it touches, so the test holds its source to the cover and its aspect.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SOURCE = readFileSync(join(import.meta.dir, "Backdrop.svelte"), "utf8");

/** The bodies of the component's `$effect(() => { ... })` blocks, by brace matching. */
function effects(source: string): string[] {
  const out: string[] = [];
  let from = 0;
  for (;;) {
    const start = source.indexOf("$effect(() => {", from);
    if (start < 0) return out;
    const open = source.indexOf("{", start);
    let depth = 0;
    let at = open;
    for (; at < source.length; at++) {
      if (source[at] === "{") depth++;
      if (source[at] === "}" && --depth === 0) break;
    }
    out.push(source.slice(open + 1, at));
    from = at;
  }
}

/** The names a body reads, comments left out. */
function names(body: string): Set<string> {
  const code = body.replace(/\/\/.*$/gm, "").replace(/\/\*[\s\S]*?\*\//g, "");
  return new Set(code.match(/[A-Za-z_$][\w$]*/g) ?? []);
}

describe("Backdrop", () => {
  test("the_cover_is_read_by_one_effect_that_depends_on_the_cover_and_its_aspect_only", () => {
    const reads = effects(SOURCE).filter((body) => body.includes("lookCells("));
    expect(reads).toHaveLength(1);
    const used = names(reads[0]);
    expect(used.has("src")).toBe(true);
    expect(used.has("aspect")).toBe(true);
    // The look, the size and what is drawn from them never reach the read.
    for (const name of ["look", "looks", "switchMs", "drawn", "veil", "veilOf", "width", "height", "layers", "covered", "blurred"]) {
      expect({ name, used: used.has(name) }).toEqual({ name, used: false });
    }
  });

  test("the_read_takes_the_cover_and_its_aspect_and_no_look", () => {
    // `lookCells` is given no look: a change of look reads nothing. Which looks' grids the one read fills
    // (those that read the cover) is `lookCells`'s, tested in `veil.test.ts`.
    expect(SOURCE).toMatch(/lookCells\(cover, aspect\)/);
    expect(SOURCE).toMatch(/coverPicture\(cover\)/);
  });

  test("the_blurred_look_is_a_picture_and_the_pages_own_filter_only_where_there_is_none", () => {
    // A live blur is worked out again at every change of anything over it.
    expect(SOURCE.match(/backdropFilter\(/g)).toHaveLength(1);
    expect(SOURCE).toMatch(/\{#if image\}\s*<img[\s\S]*\{:else if blurred\}\s*<canvas[\s\S]*\{:else\}\s*<img[^>]*backdropFilter\(drawn\)/);
  });
});
