import { describe, expect, test } from "bun:test";
import { linesOf, namesIn, titleIn, wordsIn } from "./words";

/** Every letter is 1 wide. */
const measure = (text: string) => [...text].length;

test("how_many_lines_a_text_takes", () => {
  expect(linesOf("Topnejo", 10, measure)).toBe(1);
  expect(linesOf("All Time Samba Classics", 14, measure)).toBe(2);
  expect(linesOf("All Time Samba Classics", 8, measure)).toBe(3);
  expect(linesOf("Supercalifragilistic", 8, measure)).toBe(3); // a word too long for a line
  expect(linesOf("A Supercali", 8, measure)).toBe(3);
  expect(linesOf("群青日和と長い長い曲", 5, measure)).toBe(2); // breaks anywhere
  expect(linesOf("أنت عمري", 5, measure)).toBe(2);
});

describe("the names that fit", () => {
  const cases: [string, string, number, number, string[]][] = [
    ["all of them", "Joelma, Nattan", 20, 1, ["Joelma, Nattan"]],
    ["the ones that fit, whole, with nothing after the last", "Panda, MJ Records, Zé Neto & Cristiano", 20, 1, ["Panda, MJ Records"]],
    ["a second line of whole names", "Panda, MJ Records, Zé Neto & Cristiano", 19, 2, ["Panda, MJ Records,", "Zé Neto & Cristiano"]],
    ["a comma with no room at the end of a line goes", "Panda, MJ Records, Nattan", 17, 2, ["Panda, MJ Records", "Nattan"]],
    ["a name that fits no line ends them", "Panda, Orquestra Sinfônica do Estado, Ana", 12, 2, ["Panda"]],
    ["the first one is there even when it fits no line", "Orquestra Sinfônica do Estado, Ana", 12, 2, ["Orquestra Sinfônica do Estado"]],
    ["a duo is one name", "Zé Neto & Cristiano, Ana", 21, 1, ["Zé Neto & Cristiano"]],
    ["what it is goes before whose it is", "Álbum • Josh Woodward", 14, 1, ["Josh Woodward"]],
    ["and stays where there is room", "Álbum • Josh Woodward", 21, 1, ["Álbum • Josh Woodward"]],
    ["whose it is stays before how much there is", "Lia Quintal • 12 músicas", 14, 1, ["Lia Quintal"]],
    ["and the dot is not left at the end of a line", "Lia Quintal • 12 músicas", 14, 2, ["Lia Quintal", "12 músicas"]],
    ["Chinese and Japanese", "鄧麗君、周杰倫、王菲", 8, 1, ["鄧麗君、周杰倫"]],
    ["Arabic", "فيروز، وديع الصافي، صباح", 18, 1, ["فيروز، وديع الصافي"]],
    ["none", "", 10, 2, []],
  ];
  test.each(cases)("%s", (_, text, width, most, lines) => expect(namesIn(text, width, most, measure)).toEqual(lines));

  test("never_half_a_name_in_any_width", () => {
    const text = "Ferrugem, Sorriso Maroto, Grupo Menos É Mais, Alcione";
    const names = text.split(", ");
    for (let width = 1; width < 60; width += 1) {
      for (const most of [1, 2]) {
        const lines = namesIn(text, width, most, measure);
        const shown = lines.flatMap((line) => line.replace(/,$/, "").split(", "));
        expect(shown).toEqual(names.slice(0, shown.length));
        if (lines.length > 1) for (const line of lines) expect(measure(line)).toBeLessThanOrEqual(width);
      }
    }
  });
});

test("a_title_is_whole_or_goes_without_what_is_after_its_name", () => {
  const at = (title: string, most: number) => titleIn(title, 12, most, measure);
  expect(at("Evidências (Ao Vivo)", 2)).toBe("Evidências (Ao Vivo)");
  expect(at("Evidências (Ao Vivo)", 1)).toBe("Evidências");
  expect(at("Medida Certa - Ao Vivo", 1)).toBe("Medida Certa");
  expect(at("Bohemian Rhapsody [Live] (Remastered 2011)", 2)).toBe("Bohemian Rhapsody");
  expect(at("Oceano - Ao Vivo (Remix)", 1)).toBe("Oceano");
  expect(at("Saudade / 60 Dias Apaixonado", 1)).toBe("Saudade"); // two songs
  expect(at("(I Can't Get No) Satisfaction", 1)).toBe("(I Can't Get No) Satisfaction"); // that is its name
  expect(at("Wake-Up Call Again", 1)).toBe("Wake-Up Call Again"); // and so is this
});

describe("a card's words share its four lines", () => {
  const words = (title: string, detail: string, lines = { most: 4, titles: 3 }) => {
    const { titleLines, names, nameLines } = wordsIn({ title, detail }, 10, lines, { title: measure, detail: measure });
    return [titleLines, names, nameLines];
  };
  test("a_short_title_leaves_the_names_a_second_line", () => expect(words("Topnejo", "Panda, Joelma, Nattan")).toEqual([1, ["Panda,", "Joelma"], 2]));
  test("a_title_of_two_leaves_them_one", () => expect(words("Resenha Pagode", "Panda, Joelma")).toEqual([2, ["Panda"], 1]));
  test("a_title_of_three_too", () => expect(words("Churrasco com os Amigos", "Panda, Joelma")).toEqual([3, ["Panda"], 1]));
  test("a_name_that_needs_two_has_them", () => expect(words("Churrasco com os Amigos", "Zé Neto & Cristiano, Ana")).toEqual([2, ["Zé Neto & Cristiano"], 2]));
  test("ones_joined_by_a_word_who_need_more_than_two_go_from_the_last", () => {
    expect(words("Peão", "Jeninho e Mariana Fagundes")).toEqual([1, ["Jeninho"], 1]);
    expect(words("Peão", "Jeninho e Mariana")).toEqual([1, ["Jeninho e Mariana"], 2]);
    expect(words("Peão", "Chitãozinho & Xororó do Sertão")).toEqual([1, ["Chitãozinho & Xororó do Sertão"], 2]); // a duo is never halved
  });
  test("a_title_alone", () => expect(words("Churrasco com os Amigos", "")).toEqual([3, [], 0]));
  test("in_the_songs_bar_of_three_a_title_of_two_has_them", () => {
    const bar = { most: 3, titles: 2 };
    expect(words("Resenha Pagode", "Zé Neto & Cristiano", bar)).toEqual([2, ["Zé Neto & Cristiano"], 1]);
    expect(words("Topnejo", "Zé Neto & Cristiano", bar)).toEqual([1, ["Zé Neto & Cristiano"], 2]);
  });
});
