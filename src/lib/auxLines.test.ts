import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { auxLines } from "./auxLines";

describe("auxLines", () => {
  test("the reading goes under its line, and the translation under both", () => {
    expect(auxLines(null, { l0: "yoru no umi", l2: "ashita" }, null)).toEqual({ l0: ["yoru no umi"], l2: ["ashita"] });
    expect(auxLines(null, { l0: "yoru no umi" }, { l0: "o mar da noite", l1: "amanhã" })).toEqual({ l0: ["yoru no umi", "o mar da noite"], l1: ["amanhã"] });
    expect(auxLines(null, null, { l1: "amanhã" })).toEqual({ l1: ["amanhã"] });
  });

  test("nothing to show is null, whatever says so", () => {
    for (const none of [null, undefined, {}]) expect(auxLines({ l0: ["yoru"] }, none, none)).toBeNull();
  });

  test("the same lines keep the same object", () => {
    const first = auxLines(null, { l0: "yoru", l1: "umi" }, { l0: "noite" });
    expect(auxLines(first, { l0: "yoru", l1: "umi" }, { l0: "noite" })).toBe(first);
    expect(auxLines(first, { l0: "yoru", l1: "kaze" }, { l0: "noite" })).toEqual({ l0: ["yoru", "noite"], l1: ["kaze"] });
    expect(auxLines(first, { l0: "yoru", l1: "umi" }, { l0: "noite", l1: "mar" })).toEqual({ l0: ["yoru", "noite"], l1: ["umi", "mar"] });
    expect(auxLines(first, { l0: "yoru", l1: "umi" }, null)).toEqual({ l0: ["yoru"], l1: ["umi"] });
    expect(auxLines(first, null, { l0: "noite" })).toEqual({ l0: ["noite"] });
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
