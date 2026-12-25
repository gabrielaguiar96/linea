#!/usr/bin/env bun
// Makes the phrases of the pinyin romanization, crates/linea-core/src/lang/romanize/phrases.txt: of phrase-pinyin-data
// (MIT), the phrases that do not read as their characters do one by one, and before them the characters that a lyric reads
// otherwise than the table's first reading (pinyin-data, the one inside the `pinyin` crate). They are kept in simplified
// characters alone, by the table `zh.rs` folds a line with, so that one search finds them however the lyrics are written.
//
//   bun scripts/dictionaries/make-pinyin.ts
import { createHash } from "node:crypto";
import { join } from "node:path";

const PHRASES = {
  url: "https://raw.githubusercontent.com/mozillazg/phrase-pinyin-data/v0.20.1/pinyin.txt",
  sha256: "8dc18f4d07772759d8a96ca3a0882d5aa8b5db012fe654c71ed5e48a6a457aa8",
};
const CHARACTERS = {
  url: "https://raw.githubusercontent.com/mozillazg/pinyin-data/v0.15.0/pinyin.txt",
  sha256: "6170ab4ff7c9740fe765b1d35e6d3ad43554dd02874199388db513c44dcddf9d",
};
const SIMPLIFIED = join(import.meta.dir, "../../crates/linea-core/src/text/TSCharacters.txt");
const OUT = join(import.meta.dir, "../../crates/linea-core/src/lang/romanize/phrases.txt");

/** 得 and 著 are far more often the particles, 祢 is "you" in hymns, and the rest have the table's rarer reading first. */
const ALONE: Record<string, string> = {
  得: "de", 著: "zhe", 长: "cháng", 尽: "jìn", 弹: "tán", 教: "jiāo", 谁: "shéi", 曲: "qǔ", 晃: "huàng", 铺: "pū", 祢: "nǐ",
  耶: "ye", 嗯: "en", 哦: "ò", 咯: "lo", 哒: "da", 啰: "luo",
};
/** Words of songs that the phrases do not have, or have wrong. */
const ADDED: Record<string, string> = {
  值得: "zhí dé", 得到: "dé dào", 著名: "zhù míng", 重来: "chóng lái", 长高: "zhǎng gāo", 数星星: "shǔ xīng xīng", 缘分: "yuán fèn",
  背着: "bēi zhe", 相片: "xiàng piàn", 露出: "lòu chū", 落下: "luò xià", 漂亮: "piào liang", 睡不着觉: "shuì bù zháo jiào", 睡不着: "shuì bù zháo",
  // Only in traditional characters there, as another word or with the reading of another sense: 拚命, 特徵, 搶水.
  拼命: "pīn mìng", 特征: "tè zhēng", 抢水: "qiǎng shuǐ",
  // 乾坤 once simplified, which some of the phrases have as the 干 of "to do".
  干坤: "qián kūn", 扭转干坤: "niǔ zhuǎn qián kūn", 整顿干坤: "zhěng dùn qián kūn", 旋转干坤: "xuán zhuǎn qián kūn", 颠倒干坤: "diān dǎo qián kūn",
};
/** Written as they are in a dictionary, never as the tone after them bends them: the phrases have it both ways. */
const UNBENT: Record<string, string> = { 一: "yī", 不: "bù" };

export type Readings = Map<string, string[]>;

/** The table of `text/zh.rs`, read as it reads it: the first simplified form of each traditional character. */
export function foldBy(table: string): (text: string) => string {
  const forms = new Map<string, string>();
  for (const line of table.split("\n")) {
    const [from, to] = line.split("\t");
    if (to && !line.startsWith("#")) forms.set(from, [...to][0]);
  }
  return (text) => [...text].map((character) => forms.get(character) ?? character).join("");
}

/** `phrases` as a folded line has them. One written in simplified characters has the say over one that only becomes it:
 *  应征 is "yìng zhēng" whatever 应徵, where 徵 may be the note "zhǐ", reads as. What that table leaves alone is 著, which
 *  traditional lyrics write for 着 too (睡不著): each phrase with 着 is there with it as well. */
export function folded(phrases: Readings, fold: (text: string) => string): Readings {
  const out: Readings = new Map([...phrases].filter(([phrase]) => fold(phrase) === phrase));
  for (const written of [fold, (phrase: string) => fold(phrase).replaceAll("着", "著")]) {
    for (const [phrase, reading] of phrases) if (!out.has(written(phrase))) out.set(written(phrase), reading);
  }
  return out;
}

/** How `phrase` reads by the phrases in `kept`, the longest one first, and by `alone`. */
export function readBy(phrase: string, kept: Readings, alone: (character: string) => string): string[] {
  const characters = [...phrase];
  const out: string[] = [];
  for (let at = 0; at < characters.length; ) {
    let took = 1;
    let reading = [alone(characters[at])];
    for (let length = characters.length - at; length > 1; length--) {
      const found = kept.get(characters.slice(at, at + length).join(""));
      if (found) {
        [took, reading] = [length, found];
        break;
      }
    }
    out.push(...reading);
    at += took;
  }
  return out;
}

/** The phrases that the shorter ones and the characters do not already read right. */
export function needed(phrases: Readings, alone: (character: string) => string): Readings {
  const kept: Readings = new Map();
  for (const [phrase, reading] of [...phrases].sort(([a], [b]) => [...a].length - [...b].length || (a < b ? -1 : 1))) {
    if (readBy(phrase, kept, alone).join(" ") !== reading.join(" ")) kept.set(phrase, reading);
  }
  return kept;
}

async function download({ url, sha256 }: { url: string; sha256: string }): Promise<string> {
  const text = await (await fetch(url)).text();
  const got = createHash("sha256").update(text).digest("hex");
  if (got !== sha256) throw new Error(`${url} is not the file expected: ${got}`);
  return text;
}

if (import.meta.main) {
  const table = new Map<string, string>();
  for (const [, code, reading] of (await download(CHARACTERS)).matchAll(/^U\+(\w+): ([^,\s]+)/gm)) table.set(String.fromCodePoint(Number.parseInt(code, 16)), reading);
  const phrases: Readings = new Map(Object.entries(ADDED).map(([phrase, reading]) => [phrase, reading.split(" ")]));
  for (const line of (await download(PHRASES)).split("\n")) {
    const [phrase, said] = line.replace(/#.*/, "").split(":").map((part) => part.trim());
    const reading = said?.split(/\s+/).map((syllable, at) => UNBENT[[...phrase][at]] ?? syllable);
    if (phrase && reading && reading.length === [...phrase].length && reading.length > 1 && !phrases.has(phrase)) phrases.set(phrase, reading);
  }
  const kept = needed(folded(phrases, foldBy(await Bun.file(SIMPLIFIED).text())), (character) => ALONE[character] ?? table.get(character) ?? "");
  const lines = [...Object.entries(ALONE), ...[...kept].map(([phrase, reading]) => [phrase, reading.join(" ")])].map(([phrase, reading]) => `${phrase}: ${reading}`);
  await Bun.write(OUT, `# Made by scripts/dictionaries/make-pinyin.ts from phrase-pinyin-data (MIT, THIRD_PARTY.md). Not to be edited.\n${lines.join("\n")}\n`);
  console.log(`${lines.length} of ${phrases.size} phrases`);
}
