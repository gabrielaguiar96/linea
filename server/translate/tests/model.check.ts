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

  test("lines that are each of a line's size, and in all say more than the song could, are none", () => {
    const [verses, forty] = [Array.from({ length: 250 }, (_, at) => `la ${at}`), "e assim vai o texto que ninguém cantou, "];
    expect(accept(verses, "pt", answer(numbered(verses.map(() => forty)), "en"))).toEqual({ rejected: true });
    // The longest lyrics that are taken, whole or in one line: what comes of them is never longer than a long song.
    for (const verses of [Array<string>(200).fill("海".repeat(40)), Array<string>(200).fill("a".repeat(40))]) {
      const said = (length: number) => accept(verses, "pt", answer(numbered(verses.map(() => "a".repeat(length)))));
      expect(said(50)).toHaveProperty("lines");
      expect(said(51)).toEqual({ rejected: true });
    }
    expect(taken(["a".repeat(301)], ["海".repeat(MOST_CHARACTERS)])).toEqual({ rejected: true });
  });

  // Of the 540 lines measured, by language, the ones nearest to the limit; and of the 30 songs, all of them, 18 lines each. Only how long
  // they are: characters of Chinese, Japanese or Korean, the others, and those of the translation.
  test.each([[8, 0, 62], [11, 0, 65], [4, 0, 31], [0, 44, 73]])("a line of %i and %i characters may be said in %i", (dense, other, said) => {
    const line = "a".repeat(said);
    expect(accept(["海".repeat(dense) + "b".repeat(other)], "pt", answer([{ n: 1, t: line }]))).toEqual({ lines: [line] });
  });

  test("no song that was measured is refused", () => {
    // prettier-ignore
    const songs = [
      [0, 689, 742], [0, 623, 708], [0, 732, 734], [0, 597, 622], [0, 564, 563], [0, 567, 539], [0, 590, 564], [0, 656, 645], [0, 605, 560], [204, 6, 609],
      [203, 19, 607], [227, 15, 726], [206, 11, 575], [194, 2, 645], [217, 12, 668], [208, 82, 768], [166, 104, 614], [178, 57, 712], [198, 66, 645], [189, 55, 605],
      [195, 59, 638], [0, 532, 738], [0, 538, 759], [0, 581, 819], [146, 3, 825], [166, 6, 799], [173, 2, 771], [152, 2, 608], [162, 6, 761], [170, 6, 669],
    ] as const;
    // As they were measured, and as long as a whole song.
    for (const times of [1, 4]) {
      const count = 18 * times;
      const cut = (text: string) => Array.from({ length: count }, (_, at) => text.slice(Math.floor((at * text.length) / count), Math.floor(((at + 1) * text.length) / count)));
      for (const [dense, other, said] of songs) {
        const [verses, lines] = [cut("海".repeat(dense * times) + "b".repeat(other * times)), cut("a".repeat(said * times))];
        expect(taken(lines, verses), `${dense} ${other} ${said}, ${times} times`).toEqual({ lines });
        // With a fifth more it still is one.
        expect((said * times * 1.2) <= 200 + 7 * dense * times + 2 * other * times, `${dense} ${other} ${said}, ${times} times`).toBe(true);
      }
    }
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
