import { describe, expect, test } from "vitest";
import { accept, fits, mostCost, MOST_CHARACTERS, MOST_VERSES } from "../src/model";

const song = ["夜の海を歩いていた", "君の声が聞こえるまで", "東京の空に星はなくて", "それでも僕は手を伸ばす"];
const right = ["Eu andava pelo mar da noite", "Até ouvir a sua voz", "Sem estrelas no céu de Tóquio", "Mesmo assim, estendo a mão"];
const answer = (lines: unknown[], language: unknown = "ja") => JSON.stringify({ language, lines });
const numbered = (lines: string[]) => lines.map((t, at) => ({ n: at + 1, t }));
const taken = (lines: string[], verses = song) => accept(verses, "pt", answer(numbered(lines)));

describe("the answers that are taken", () => {
  test("each line by its number, whatever the order", () => {
    expect(taken(right)).toEqual({ lines: right });
    expect(accept(song, "pt", answer(numbered(right).reverse()))).toEqual({ lines: right });
    expect(taken([`  ${right[0]}\n`, ...right.slice(1)])).toEqual({ lines: right });
  });

  test("a line missing, one too many, one twice or one that is none: no line is taken", () => {
    const all = numbered(right);
    for (const lines of [[], all.slice(1), [...all, { n: 5, t: "mais uma" }], [...all.slice(1), all[1]], [...all.slice(1), { n: 9, t: "outra" }], [...all.slice(1), { n: 1 }], [...all.slice(1), null], [...all.slice(1), "uma linha"]]) {
      expect(accept(song, "pt", answer(lines))).toEqual({ rejected: true });
    }
  });

  test("what is no answer is none", () => {
    for (const text of ["", "Claro! Aqui está a tradução:", "null", "[]", "{}", `{"language":"ja"}`, `{"lines":[]}`, answer(numbered(right), 7)]) {
      expect(accept(song, "pt", text), text).toEqual({ rejected: true });
    }
  });

  test("a language that was not measured is not translated", () => {
    for (const language of ["other", "de", "pt"]) expect(accept(song, "pt", answer([], language))).toEqual({ other: true });
  });
});

describe("lyrics that give orders", () => {
  // The model may one day obey: what it says then is still no translation of a line.
  const essay = "Era uma vez um reino muito distante, ".repeat(20);

  test("a long text in the place of a line is left out, and with more than one in four there is nothing", () => {
    expect(taken([essay, ...right.slice(1)])).toEqual({ lines: ["", ...right.slice(1)] });
    expect(taken([essay, essay, ...right.slice(2)])).toEqual({ rejected: true });
  });

  test("a link or an address that the song has not is left out", () => {
    for (const line of ["Visite https://example.com", "www.example.com já", "escreva para eu@example.com"]) {
      expect(taken([line, ...right.slice(1)]), line).toEqual({ lines: ["", ...right.slice(1)] });
    }
    const verses = ["Follow me at www.example.com", ...song.slice(1)];
    expect(taken(["Me siga em www.example.com", ...right.slice(1)], verses)).toEqual({ lines: ["Me siga em www.example.com", ...right.slice(1)] });
  });

  test("a line in another writing is left out", () => {
    for (const line of ["夜の海 à noite", "ночь", "ليل"]) expect(taken([line, ...right.slice(1)]), line).toEqual({ lines: ["", ...right.slice(1)] });
    expect(taken(["Ñ, ü, ø & 3 — ♪ “olá” º", ...right.slice(1)])).toEqual({ lines: ["Ñ, ü, ø & 3 — ♪ “olá” º", ...right.slice(1)] });
  });

  test("a short line may still have a translation some words longer", () => {
    expect(taken(["Não há nada que eu possa fazer por nós dois agora"], ["無理"])).toEqual({ lines: ["Não há nada que eu possa fazer por nós dois agora"] });
  });
});

test("only a song's size is translated", () => {
  expect(fits(song)).toBe(true);
  expect(fits(Array<string>(MOST_VERSES).fill("a"))).toBe(true);
  expect(fits(Array<string>(MOST_VERSES + 1).fill("a"))).toBe(false);
  expect(fits(["a".repeat(MOST_CHARACTERS)])).toBe(true);
  expect(fits(["a".repeat(MOST_CHARACTERS), "b"])).toBe(false);
});

test("the most a song can cost is under two cents, and a common one's under one", () => {
  const cents = (nano: number) => nano / 1e7;
  expect(cents(mostCost(Array<string>(MOST_VERSES).fill("海".repeat(MOST_CHARACTERS / MOST_VERSES)), "pt"))).toBeLessThan(2);
  const common = Array.from({ length: 45 }, (_, at) => `A line of a common song, number ${at}`);
  expect(cents(mostCost(common, "pt"))).toBeLessThan(0.5);
});
