// How wide a text is drawn, asked of a canvas: with no layout, for a screen of many cards. The widths are read again
// once a font arrives.
import { type Type, WORDS, type WordsType } from "./home";
import type { Measure } from "./words";

let fonts = $state(0);
const asked = new Set<string>();
const widths = new Map<string, number>();
let canvas: CanvasRenderingContext2D | null = null;

function arrived() {
  widths.clear();
  // One given the same font again keeps the one it stood for before (WebKit).
  canvas = null;
  fonts += 1;
}

/** Until `font` is there its texts are as wide as another's. It is asked for by name, and says when it came: WebKit never
 *  says `loadingdone` of one the page itself asked for (measured, 2026-12). */
function ask(font: string) {
  if (asked.has(font)) return;
  asked.add(font);
  if (!document.fonts.check(font)) void document.fonts.load(font).then(arrived, () => {});
}

/** The measure of a text of a type, in `family`; what reads it is read again when the fonts change. */
export function measureIn(family: string, { px, weight }: Pick<Type, "px" | "weight">): Measure {
  void fonts;
  const font = `${weight} ${px}px ${family}`;
  ask(font);
  return (text) => {
    const key = `${font}\n${text}`;
    let width = widths.get(key);
    if (width === undefined) {
      canvas ??= document.createElement("canvas").getContext("2d")!;
      canvas.font = font;
      width = canvas.measureText(text).width;
      widths.set(key, width);
    }
    return width;
  };
}

/** The measures of a card's words (`wordsIn`). */
export function measuresIn(family: string, type: WordsType): { title: Measure; detail: Measure } {
  return { title: measureIn(family, WORDS[type].title), detail: measureIn(family, WORDS[type].detail) };
}
