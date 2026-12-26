import { expect, test } from "vitest";
import contract from "../contract/lyrics.json";
import { keyOf, versesOf } from "../src/verses";

// The app's test (`crates/linea-translate/src/tests.rs`) reads the same file.
test.each(contract)("the lines and their keys: $name", async ({ lyrics, verses }) => {
  const found = await versesOf(lyrics);
  expect(Object.fromEntries(found)).toEqual(verses);
  // In the order they are sung too: the model reads them as one song.
  expect([...found.keys()]).toEqual(Object.keys(verses));
});

test("a line with no letter and no number has no key", async () => {
  expect(await Promise.all(["", "♪", "— … !", "🎵 🎶"].map(keyOf))).toEqual([null, null, null, null]);
});
