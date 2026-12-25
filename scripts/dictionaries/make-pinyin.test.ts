import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { foldBy, folded, needed, type Readings } from "./make-pinyin";

const CORE = join(import.meta.dir, "../../crates/linea-core/src");
const fold = foldBy(readFileSync(join(CORE, "text/TSCharacters.txt"), "utf8"));
const readings = (phrases: Record<string, string>): Readings => new Map(Object.entries(phrases).map(([phrase, reading]) => [phrase, reading.split(" ")]));

test("a phrase is kept as a folded line has it, and the one written so has the say", () => {
  const out = folded(readings({ 哪吒: "né zhā", 应徵: "yìng zhǐ", 应征: "yìng zhēng", 睡不着: "shuì bù zháo", 著名: "zhù míng" }), fold);
  expect(Object.fromEntries([...out].map(([phrase, reading]) => [phrase, reading.join(" ")]))).toEqual({
    哪咤: "né zhā", 应征: "yìng zhēng", 睡不着: "shuì bù zháo", 睡不著: "shuì bù zháo", 著名: "zhù míng",
  });
});

test("what the characters and the shorter phrases read right is left out", () => {
  const alone = (character: string) => ({ 银: "yín", 行: "xíng" })[character] ?? "?";
  expect([...needed(readings({ 行行: "xíng xíng", 银行: "yín háng", 银行银: "yín háng yín" }), alone).keys()]).toEqual(["银行"]);
});

test("every phrase of the file can be found in a folded line", () => {
  const kept = readFileSync(join(CORE, "lang/romanize/phrases.txt"), "utf8").split("\n").filter((line) => line && !line.startsWith("#")).map((line) => line.split(": ")[0]);
  expect(kept.length).toBeGreaterThan(7000);
  expect(kept.filter((phrase) => fold(phrase) !== phrase)).toEqual([]);
});
