import { expect, test } from "bun:test";
import { Glob } from "bun";
import { readFileSync } from "node:fs";
import { join } from "node:path";

// `tokens.css` draws where the keyboard is, once for the whole app: three drawings came of a rule in each component.
test("a_component_says_where_the_ring_sits_and_never_draws_one", () => {
  const drawn: string[] = [];
  for (const file of new Glob("**/*.{svelte,css}").scanSync(import.meta.dir)) {
    if (file === "tokens.css") continue;
    for (const [line] of readFileSync(join(import.meta.dir, file), "utf8").matchAll(/^.*\boutline(-color|-style|-width)?\s*:.*$/gm)) drawn.push(`${file}: ${line.trim()}`);
  }
  expect(drawn).toEqual([]);
});
