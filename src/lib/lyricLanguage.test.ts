import { expect, test } from "bun:test";
import { locale } from "./i18n";
import { lineLanguage, readingLanguage, sayLanguage } from "./lyricLanguage";

test("the_page_is_in_the_apps_language", () => {
  const root = { lang: "xx" };
  sayLanguage(root);
  expect(root.lang).toBe(locale());
});

test("a_line_is_in_the_lyrics_language_when_it_has_its_script", () => {
  expect(lineLanguage("ar", "أمشي وحيدا")).toBe("ar");
  expect(lineLanguage("ja", "夜に駆ける")).toBe("ja");
  expect(lineLanguage("pt", "Não há saudade")).toBe("pt");
});

test("nothing_is_guessed", () => {
  expect(lineLanguage(null, "Szeretlek téged")).toBe("");
  expect(lineLanguage("ko", "Baby, one more time")).toBe("");
  expect(lineLanguage("pt", "東京")).toBe("");
  expect(lineLanguage("en", "…")).toBe("");
});

test("how_a_line_reads_is_in_latin_letters", () => {
  expect(readingLanguage("ja")).toBe("ja-Latn");
  expect(readingLanguage("")).toBe("");
});
