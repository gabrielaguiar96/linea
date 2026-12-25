import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { auxLines } from "./auxLines";

describe("auxLines", () => {
  test("the reading goes under its line", () => {
    expect(auxLines(null, { l0: "yoru no umi", l2: "ashita" })).toEqual({ l0: ["yoru no umi"], l2: ["ashita"] });
  });

  test("nothing to show is null, whatever says so", () => {
    for (const none of [null, undefined, {}]) expect(auxLines({ l0: ["yoru"] }, none)).toBeNull();
  });

  test("the same reading keeps the same object", () => {
    const first = auxLines(null, { l0: "yoru", l1: "umi" });
    expect(auxLines(first, { l0: "yoru", l1: "umi" })).toBe(first);
    expect(auxLines(first, { l0: "yoru", l1: "kaze" })).toEqual({ l0: ["yoru"], l1: ["kaze"] });
    expect(auxLines(first, { l0: "yoru" })).toEqual({ l0: ["yoru"] });
  });
});

describe("the letters of the readings", () => {
  const css = readFileSync(join(import.meta.dir, "../tokens.css"), "utf8");
  test("every vowel with a tone or a long mark is in the app's own font", () => {
    const range = /inter-variable-pinyin[^}]*unicode-range:([^;]+);/s.exec(css)?.[1] ?? "";
    const has = new Set(range.split(",").map((one) => parseInt(one.trim().slice(2), 16)));
    // The rest of pinyin (á à é è í ì ó ò ú ù ü) is Latin-1, in the font of every other text.
    for (const letter of "āēīōūǖǎěǐǒǔǚǘǜńňǹḿ") expect([letter, has.has(letter.codePointAt(0) ?? 0)]).toEqual([letter, true]);
  });
});
