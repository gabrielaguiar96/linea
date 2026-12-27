// What of a card's words shows: whole titles, and only whole names. Nothing here knows of the page: `measure` says how
// wide a text is drawn.
import { graphemes } from "../player/ellipsize";

export type Measure = (text: string) => number;

/** Chinese, Japanese and Korean break anywhere; the rest, between words. */
const CJK = "\\u3000-\\u30ff\\u3400-\\u9fff\\uac00-\\ud7af\\uf900-\\ufaff\\uff00-\\uffef";
const PIECES = new RegExp(`[${CJK}]|[^\\s${CJK}]+|\\s+`, "g");

/** How many lines `text` takes in `width`, broken as the page does: between words, and inside one too long for a line. */
export function linesOf(text: string, width: number, measure: Measure): number {
  let lines = 1;
  let line = "";
  for (const piece of text.trim().match(PIECES) ?? []) {
    if (measure((line + piece).trimEnd()) <= width) {
      line += piece;
      continue;
    }
    if (line.trim() !== "") lines += 1;
    line = piece.trimStart();
    if (measure(line) <= width) continue;
    let rest = "";
    for (const one of graphemes(line)) {
      if (rest !== "" && measure(rest + one) > width) [lines, rest] = [lines + 1, ""];
      rest += one;
    }
    line = rest;
  }
  return lines;
}

/** Between two names, a comma, of any script; and a dot before what is not a name ("Lia Quintal • 12 músicas"). An "e", an
 *  "&" or an "and" may be a duo's own. */
const BETWEEN = /\s*[,，、،]\s*|\s+•\s+/g;
/** What the thing is, before whose it is ("Álbum • Josh Woodward"). */
const KIND = /^(?:álbum|album|single|ep|playlist|mix)\s+•\s+/i;

/**
 * The lines a card's second text is drawn in, `most` at the most: as many names as fit, each whole and in one line. A
 * first name longer than a line is alone, and the page breaks it.
 */
export function namesIn(text: string, width: number, most: number, measure: Measure): string[] {
  const whole = text.trim();
  if (whole === "" || most < 1) return [];
  if (measure(whole) <= width) return [whole];
  // What it is says less than whose it is, and goes first.
  if (KIND.test(whole)) return namesIn(whole.replace(KIND, ""), width, most, measure);
  const between = [...whole.matchAll(BETWEEN)].map((found) => found[0]);
  const names = whole.split(BETWEEN);
  if (measure(names[0]) > width) return [names[0]];
  const lines = [names[0]];
  for (const [at, name] of names.slice(1).entries()) {
    const line = lines[lines.length - 1];
    if (measure(line + between[at] + name) <= width) lines[lines.length - 1] = line + between[at] + name;
    else if (lines.length < most && measure(name) <= width) {
      const ended = line + between[at].replace("•", "").trimEnd();
      if (measure(ended) <= width) lines[lines.length - 1] = ended;
      lines.push(name);
    } else break;
  }
  return lines;
}

/** Before the last of the ones who share a name's place, which YouTube Music joins by a word: "Jeninho e Mariana Fagundes". */
const JOINED = /^(.*\S)\s(?:e|and|y|et|und)\s.*$/i;

/** A name longer than `most` lines, without the last of the ones it joins, for as long as that is so; one that joins none as it is. */
function nameIn(name: string, width: number, most: number, measure: Measure): string {
  let shown = name;
  while (linesOf(shown, width, measure) > most) {
    const before = JOINED.exec(shown)?.[1];
    if (before === undefined) return name;
    shown = before;
  }
  return shown;
}

/** What a title ends in that is not its name, or is another's: "(Ao Vivo)", "[Remix]", "- Remastered 2011", "/ 60 Dias Apaixonado". */
const AFTER = /^(.*\S)\s*(?:[(\[（][^()[\]（）]*[)\]）]|\s[-–—/]\s.*)$/;

/** The title in `most` lines: whole, or without what is after its name, or as it is, which the page cuts. */
export function titleIn(title: string, width: number, most: number, measure: Measure): string {
  let shown = title.trim();
  while (linesOf(shown, width, measure) > most) {
    const name = AFTER.exec(shown)?.[1];
    if (name === undefined) return title;
    shown = name;
  }
  return shown;
}

/** What a card says: the title in `titleLines` at the most, and `names`, one to a line, or one alone in `nameLines`. */
export interface Words {
  title: string;
  titleLines: number;
  names: string[];
  nameLines: number;
}

/**
 * How a card's title and names share its lines, `most` in all. The first name is always there, in two lines if it needs
 * them; the title has what it needs of the rest, up to `titles`; and more names have a second line where the title leaves
 * it, so a card is three lines tall unless its words need the fourth.
 */
export function wordsIn(card: { title: string; detail: string }, width: number, { most, titles }: { most: number; titles: number }, measure: { title: Measure; detail: Measure }): Words {
  // Nor does the name leave the title less than two, if it needs them.
  const asked = Math.min(2, linesOf(card.title, width, measure.title));
  const nameMost = Math.min(2, most - asked);
  const [whole] = namesIn(card.detail, width, 1, measure.detail);
  const alone = whole && nameIn(whole, width, nameMost, measure.detail);
  const detail = alone === whole ? card.detail : alone;
  const first = alone ? Math.min(nameMost, linesOf(alone, width, measure.detail)) : 0;
  const room = Math.min(titles, most - first);
  const title = titleIn(card.title, width, room, measure.title);
  const titleLines = Math.min(room, linesOf(title, width, measure.title));
  if (!alone || first === 2) return { title, titleLines, names: alone ? [alone] : [], nameLines: first };
  const names = namesIn(detail, width, titleLines === 1 ? 2 : 1, measure.detail);
  return { title, titleLines, names, nameLines: names.length };
}
