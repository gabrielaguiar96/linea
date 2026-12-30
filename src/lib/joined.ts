/**
 * Scripts whose letters touch: Arabic and the others written joined, and the ones that hang from one line, as Devanagari.
 * Where a letter meets the next their two drawings overlap, and a white with an alpha is laid there twice: a lighter
 * stroke in the middle of the word.
 */
const JOINED = /[\p{Script=Arabic}\p{Script=Syriac}\p{Script=Nko}\p{Script=Mongolian}\p{Script=Devanagari}\p{Script=Bengali}\p{Script=Gurmukhi}]/u;

export const isJoined = (text: string): boolean => JOINED.test(text);

/** White at this alpha: of the colour, or, for joined letters, of the whole text once it is drawn opaque. */
export const whiteInk = (text: string, alpha: number): string => (isJoined(text) ? `color:#fff;opacity:${alpha}` : `color:rgba(255,255,255,${alpha})`);
