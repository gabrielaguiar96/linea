// The languages said to who reads the window aloud: the app's own, for the page, and the lyrics', line by line.
import { locale } from "./i18n";

/** The page is in the app's language (`index.html` is written before it is known). */
export function sayLanguage(root: Pick<HTMLElement, "lang">): void {
  root.lang = locale();
}

/** The script of each language that has one of its own; the others Linea knows are written in Latin letters. */
const SCRIPTS: Record<string, RegExp> = {
  ar: /\p{Script=Arabic}/u,
  el: /\p{Script=Greek}/u,
  ja: /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u,
  ko: /\p{Script=Hangul}/u,
  zh: /\p{Script=Han}/u,
};
const LATIN = /\p{Script=Latin}/u;

/**
 * The `lang` of a line of lyrics in `language` (Rust `language_of`, the one owner of it). A line with nothing of its script,
 * as the English chorus of a Korean song, and the lyrics whose language nobody knows, are in none ("", which
 * HTML has for it): with no `lang` they would be in the page's.
 */
export const lineLanguage = (language: string | null, text: string): string => (language !== null && (SCRIPTS[language] ?? LATIN).test(text) ? language : "");

/** The `lang` of how that line reads in Latin letters. */
export const readingLanguage = (of: string): string => (of === "" ? "" : `${of}-Latn`);
