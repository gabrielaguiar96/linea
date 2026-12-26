// The script a text is written in, as the app tells it (`main_script` in `crates/linea-core/src/text/mod.rs`): by it both know
// a file that has under each line its translation, or how it is read. `contract/lyrics.json` holds the two to each other.

const HAN_OR_KANA = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
const HANGUL = /\p{Script=Hangul}/u;
const LONG_MARK = "ー";
/** Thai, Lao, Burmese and Khmer, which are written with no spaces too. */
const UNSPACED = /[\u0E00-\u0EFF\u1000-\u109F\u1780-\u17FF]/;
/** What a text may have or not and be the same: accents, vowel points, and what is not seen. */
const OPTIONAL =
  /[\u0300-\u036F\u0591-\u05BD\u05BF\u05C1\u05C2\u05C4\u05C5\u05C7\u0610-\u061A\u061C\u0640\u064B-\u065F\u0670\u06D6-\u06DC\u06DF-\u06E4\u06E7\u06E8\u06EA-\u06ED\u093C\u00AD\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u2069\uFE00-\uFE0F\uFEFF]/g;
const APOSTROPHES = /['\u2019\u02BC\u05F3\u05F4`]/g;

const SPANS: [script: number, from: number, to: number][] = [
  [0x0000, 0x0000, 0x02af],
  [0x0000, 0x1d00, 0x1eff],
  [0x0000, 0xff21, 0xff5a],
  [0x0370, 0x0370, 0x03ff],
  [0x0370, 0x1f00, 0x1fff],
  [0x0400, 0x0400, 0x052f],
  [0x0590, 0x0590, 0x05ff],
  [0x0590, 0xfb1d, 0xfb4f],
  [0x0600, 0x0600, 0x08ff],
  [0x0600, 0xfb50, 0xfdff],
  [0x0600, 0xfe70, 0xfeff],
];

/** The script of a letter, by a number of its own; `null` for what is no letter. Han and kana are one. */
function scriptOf(letter: string): number | null {
  if (!/\p{Alphabetic}/u.test(letter)) return null;
  if (HAN_OR_KANA.test(letter) || letter === LONG_MARK) return 0x3000;
  if (HANGUL.test(letter)) return 0xac00;
  const code = letter.codePointAt(0)!;
  return SPANS.find(([, from, to]) => code >= from && code <= to)?.[0] ?? code - (code % 0x80);
}

/** The scripts of the words of `text`, one each; of what is written with no spaces, one a letter. */
function* scriptsOf(text: string): Generator<number> {
  const plain = text.normalize("NFKD").toLowerCase().normalize("NFD").replace(OPTIONAL, "").normalize("NFC").replace(APOSTROPHES, "");
  /** The word that goes on: whether it is of a script with no spaces (`null`, there is none), and whether its own is known. */
  let unspaced: boolean | null = null;
  let known = false;
  for (const letter of plain) {
    if (!/\p{M}/u.test(letter)) {
      if (!/[\p{Alphabetic}\p{N}]/u.test(letter)) {
        unspaced = null;
        continue;
      }
      const before: boolean | null = unspaced;
      unspaced = HAN_OR_KANA.test(letter) || UNSPACED.test(letter) || (letter === LONG_MARK && before === true);
      if (unspaced || before !== false) known = false;
    }
    const script = unspaced === null || known ? null : scriptOf(letter);
    if (script === null) continue;
    known = true;
    yield script;
  }
}

/** The script most of the words of `text` are in; `null` when it has none. */
export function mainScript(text: string): number | null {
  const count = new Map<number, number>();
  for (const script of scriptsOf(text)) count.set(script, (count.get(script) ?? 0) + 1);
  let main: number | null = null;
  // Of two with as many, the one with the higher number, as there.
  for (const [script, words] of [...count].sort(([a], [b]) => a - b)) if (main === null || words >= count.get(main)!) main = script;
  return main;
}
