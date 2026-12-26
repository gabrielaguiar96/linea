import { expect, test } from "vitest";
import contract from "../contract/lyrics.json";
import { keyOf, versesOf } from "../src/verses";

// The app's test (`crates/linea-translate/src/tests.rs`) reads the same file.
test.each(contract)("the lines and their keys: $name", async ({ lyrics, verses }) => {
  expect(Object.fromEntries(await versesOf(lyrics))).toEqual(verses);
});

test("a line with no letter and no number has no key", async () => {
  expect(await Promise.all(["", "♪", "— … !", "🎵 🎶"].map(keyOf))).toEqual([null, null, null, null]);
});
