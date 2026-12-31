// Expressions for the browser's `Runtime.evaluate`: they only read boxes, texts and pixels. The verdicts
// are `check.ts`, which is tested without a browser.

import { textRows } from "../../src/lib/textRows";
import type { DomFact } from "./check";

/** What the page holds for each fact (`DomFound`): the matches' count, the attributes the fact names, their text and their box's height. */
export function DOM_FACTS(facts: readonly DomFact[]): string {
  return `${JSON.stringify(facts)}.map((fact) => {
  const found = Array.from(document.querySelectorAll(fact.selector));
  const names = Object.keys(fact.attrs ?? {});
  return {
    count: found.length,
    attrs: found.map((el) => Object.fromEntries(names.map((name) => [name, el.getAttribute(name)]))),
    texts: found.map((el) => (el.textContent ?? "").trim()),
    heights: found.map((el) => el.getBoundingClientRect().height),
  };
})`;
}

/** Every search result's title and detail line that is wider than its room (`RowText`): what spills past the row's text. */
export const ROW_TEXTS = `Array.from(document.querySelectorAll(".row__title, .row__detail")).map((el) => ({
  text: (el.textContent ?? "").replace(/\\s+/g, " ").trim(),
  over: el.scrollWidth - el.clientWidth,
}))`;

/**
 * The boxes of every `[data-contrast="<role>"]`. The rectangle is the union of the `Range.getClientRects()`
 * of the element's text nodes; for an `svg` it is the `getBoundingClientRect()`. The color is the computed
 * `color`; for an `svg` it is the `fill` unless that is `none`, else the `stroke` (`currentColor` is the
 * `color`: stroke icons have `fill="none"`, so they count by the stroke). The alpha is multiplied by the
 * `opacity` of the element and of each ancestor. `floors` is the nearest `[data-floors]` ancestor's (the
 * backdrop whose floors measure it). `inTopBar` marks the descendants of `[data-optic=top-bar]`; `inList`,
 * those of a `[data-list]` scroller (the queue's and the search's) or of the Home. A text field is its content box, in its typed
 * text's color, or its placeholder's while empty.
 * `clips` are the rects of the element and of the ancestors that clip it (up its containing blocks) whose
 * overflow is not `visible`, each with `scrollsX` / `scrollsY` when that axis's overflow is `auto` or
 * `scroll`: what they cut is not drawn (`measuredPart`). `rows` are the element's rows of text, whole (not cut
 * to any scroller): its text rects, each trimmed to its line box, merged where they share a row (`hardCuts`). An element whose computed
 * `visibility` is not `visible` is not drawn, and is left out. `stained` (`data-stained`): what is behind it has the letters'
 * own shape, as the dark around the lines on the clip.
 */
export const MARKED_BOXES = `(() => {
  const textRows = ${textRows};
  const parse = (css) => {
    const m = css.match(/[\\d.]+/g);
    if (css === "transparent") return { r: 0, g: 0, b: 0, a: 0 };
    if (!css.startsWith("rgb") || !m || m.length < 3) throw new Error("unsupported computed color: " + css);
    return { r: +m[0], g: +m[1], b: +m[2], a: m.length > 3 ? +m[3] : 1 };
  };
  const rectOf = (el) => {
    // A text field has no text node: its text is its content box (the rect less its padding), one row.
    if (el instanceof HTMLInputElement) {
      const r = el.getBoundingClientRect();
      const st = getComputedStyle(el);
      const rect = {
        x: r.x + parseFloat(st.paddingLeft) + parseFloat(st.borderLeftWidth),
        y: r.y + parseFloat(st.paddingTop) + parseFloat(st.borderTopWidth),
        width: r.width - parseFloat(st.paddingLeft) - parseFloat(st.paddingRight) - parseFloat(st.borderLeftWidth) - parseFloat(st.borderRightWidth),
        height: r.height - parseFloat(st.paddingTop) - parseFloat(st.paddingBottom) - parseFloat(st.borderTopWidth) - parseFloat(st.borderBottomWidth),
      };
      return rect.width > 0 && rect.height > 0 ? { ...rect, rows: [rect] } : null;
    }
    if (el instanceof SVGElement) {
      const r = el.getBoundingClientRect();
      const rect = { x: r.x, y: r.y, width: r.width, height: r.height };
      return { ...rect, rows: [rect] };
    }
    // Text that is not drawn (an aux line the column hides, \`data-cut\`) is no part of the box.
    const rows = textRows(el, 1, true);
    if (rows.length === 0) return null;
    const x = Math.min(...rows.map((row) => row.left));
    const y = Math.min(...rows.map((row) => row.inkTop));
    return {
      x,
      y,
      width: Math.max(...rows.map((row) => row.right)) - x,
      height: Math.max(...rows.map((row) => row.inkBottom)) - y,
      rows: rows.map((row) => ({ x: row.left, y: row.top, width: row.right - row.left, height: row.bottom - row.top })),
    };
  };
  const colorOf = (el) => {
    // A text field's ink is what it shows: its typed text, or its placeholder when it is empty.
    if (el instanceof HTMLInputElement) return parse(getComputedStyle(el, el.value ? null : "::placeholder").color);
    const style = getComputedStyle(el);
    if (!(el instanceof SVGElement)) return parse(style.color);
    const pick = (value) => (value.toLowerCase() === "currentcolor" ? style.color : value);
    const fill = pick(style.fill);
    return parse(fill !== "none" ? fill : pick(style.stroke));
  };
  // Up the containing blocks, not the parents: an ancestor between an absolutely positioned box and its
  // positioned ancestor (\`offsetParent\`) does not clip it, and nothing above a fixed one does.
  const clipsOf = (el) => {
    const clips = [];
    for (let a = el; a; ) {
      const style = getComputedStyle(a);
      if (style.overflowX !== "visible" || style.overflowY !== "visible") {
        const r = a.getBoundingClientRect();
        const scrolls = (o) => o === "auto" || o === "scroll";
        clips.push({ x: r.x, y: r.y, width: r.width, height: r.height, scrollsX: scrolls(style.overflowX), scrollsY: scrolls(style.overflowY) });
      }
      if (style.position === "fixed") break;
      // An svg has no \`offsetParent\` (undefined), and an HTML box's is null in a fixed or undisplayed
      // ancestor: either way the walk goes on by the parent, so no ancestor's clip is dropped. This runs
      // in the browser only, so \`check.ts\` cannot reach it for a unit test.
      a = style.position === "absolute" ? (a.offsetParent ?? a.parentElement) : a.parentElement;
    }
    return clips;
  };
  const out = [];
  document.querySelectorAll("[data-contrast]").forEach((el, i) => {
    if (getComputedStyle(el).visibility !== "visible") return;
    // Nor is what \`display: none\` takes out (the icons of "Music | Video" where the words fit).
    if (el.getClientRects().length === 0) return;
    // What is under a modal sheet is dimmed on purpose, and partly covered: nobody reads it there.
    if (el.closest("[inert]")) return;
    const rect = rectOf(el);
    if (!rect) return;
    const color = colorOf(el);
    for (let a = el; a; a = a.parentElement) color.a *= +getComputedStyle(a).opacity;
    const text = el.getAttribute("aria-label") || el.textContent.trim().replace(/\\s+/g, " ").slice(0, 40) || el.tagName.toLowerCase();
    // The one in use: the first opening has its own, over the Home's.
    const topBars = [...document.querySelectorAll("[data-optic=top-bar]")];
    const topBar = topBars.find((bar) => !bar.closest("[inert]")) ?? topBars[0];
    const scroller = el.closest("[data-fade-top]");
    const sr = scroller && scroller.getBoundingClientRect();
    out.push({
      fade: scroller ? { y: sr.y + +(scroller.dataset.edge ?? 0), height: sr.height - +(scroller.dataset.edge ?? 0), top: +scroller.dataset.fadeTop, bottom: +scroller.dataset.fadeBottom, clear: +scroller.dataset.fadeClear, power: +scroller.dataset.fadePower, end: { clear: +(scroller.dataset.fadeEndClear ?? scroller.dataset.fadeClear), power: +(scroller.dataset.fadeEndPower ?? scroller.dataset.fadePower) } } : undefined,
      label: el.getAttribute("data-contrast") + ":" + text + "#" + i,
      role: el.getAttribute("data-contrast"),
      floors: el.closest("[data-floors]")?.getAttribute("data-floors") ?? undefined,
      ...rect,
      color,
      // A modal sheet is over the bar, not under it, as is the field the Home puts in it.
      inTopBar: (!!topBar && topBar.contains(el) && topBar !== el) || !!el.closest("[aria-modal], [data-in-bar]"),
      // What is in the bar's middle has no room under the bar's own buttons.
      overBar: !!topBar && [el.closest("[data-in-bar]")].some((put) => put && getComputedStyle(put).visibility === "visible" && [...topBar.querySelectorAll("button")].some((button) => {
        const [a, b] = [put.getBoundingClientRect(), button.getBoundingClientRect()];
        return a.left < b.right && b.left < a.right;
      })),
      inList: !!el.closest("[data-list], [data-home]"),
      clips: clipsOf(el),
      stained: el.hasAttribute("data-stained"),
    });
  });
  return out;
})()`;

/**
 * The lyrics' scroller as the follow left it (`LyricsRead`), for `aboveLineFailures` and `firstLineFailures`:
 * its rect, from where it draws (`data-edge`), the top of the lyrics' own area (the panel's, or the pill's foot),
 * the fade drawn at its top, the default one (`data-clear-top`), the anchor (`data-anchor-*`); and
 * each line (`[data-line]`) with its box, whether it is drawn (`visibility`), the current one (`data-active`),
 * its own rows of text and, apart, its aux rows (`[data-aux]`), whole (not cut to the scroller), each trimmed to its line
 * box and merged by row (`textRows`). A line with no text (the instrumental dots) is one row,
 * its box.
 * `null` when there is no scroller.
 */
export const LYRICS_READ = `(() => {
  const textRows = ${textRows};
  const s = document.querySelector("[data-lyrics-scroller]");
  if (!s) return null;
  const r = s.getBoundingClientRect();
  const rowsOf = (line, aux) => {
    const rows = textRows(line).filter((row) => row.aux === aux);
    if (rows.length > 0 || aux) return rows.map((row) => ({ y: row.top, height: row.bottom - row.top }));
    const b = line.getBoundingClientRect();
    return [{ y: b.top, height: b.height }];
  };
  const lines = Array.from(s.querySelectorAll("[data-line]"), (line) => {
    const b = line.getBoundingClientRect();
    return {
      id: line.getAttribute("data-line"),
      active: line.getAttribute("data-active") === "true",
      drawn: getComputedStyle(line).visibility === "visible",
      y: b.top,
      height: b.height,
      rows: rowsOf(line, false),
      auxRows: rowsOf(line, true),
    };
  });
  const edge = Number(s.dataset.edge ?? 0);
  const pill = document.querySelector("[data-sync-status]");
  return {
    top: pill ? pill.getBoundingClientRect().bottom : s.parentElement.getBoundingClientRect().top,
    scroller: {
      y: r.top + edge,
      height: r.height - edge,
      fadeTop: Number(s.dataset.fadeTop),
      fadeBottom: Number(s.dataset.fadeBottom),
      endClear: Number(s.dataset.fadeEndClear),
      endPower: Number(s.dataset.fadeEndPower),
      clear: Number(s.dataset.fadeClear),
      power: Number(s.dataset.fadePower),
      clearTop: Number(s.dataset.clearTop) - edge,
      anchorAt: Number(s.dataset.anchorAt) - edge,
      edge: s.dataset.anchorEdge,
    },
    lines,
  };
})()`;

/**
 * The YouTube mode, beside the video or below it, and the regular window side by side (`PlayerBoxes`), for
 * `emptyBandFailures`: the window's size and the rects of the top bar, the video or the cover, the block under
 * it, the lyrics' panel, their scroller and the sync pill (`null` where absent). `null` on another surface.
 */
export const PLAYER_BOXES = `(() => {
  const rect = (selector) => {
    const el = document.querySelector(selector);
    if (!el) return null;
    const b = el.getBoundingClientRect();
    return { x: b.x, y: b.y, width: b.width, height: b.height };
  };
  const size = { width: window.innerWidth, height: window.innerHeight };
  const surface = document.querySelector("[data-player-layout]");
  if (surface) {
    return {
      layout: surface.getAttribute("data-player-layout"),
      ...size,
      header: rect(".yt__top"),
      top: rect(".yt .frame"),
      foot: rect(".yt__strip"),
      panel: rect(".yt__panel"),
      scroller: rect(".yt__panel [data-lyrics-scroller]"),
      pill: rect(".yt__panel [data-sync-status]"),
    };
  }
  if (!document.querySelector(".ptc__cover")) return null;
  return { layout: "wide", ...size, header: rect("[data-regular-chrome]"), top: rect(".ptc__cover"), foot: rect(".ptc__meta"), panel: rect(".ptc__body"), scroller: null, pill: null };
})()`;

/**
 * Hides what is marked and nothing else: color, fill, stroke and text-shadow go transparent. `!important`
 * beats the inline `style:color` of the karaoke words. Not `visibility`: that would hide the background
 * of a button too.
 */
export const HIDE_MARKED = `(() => {
  const style = document.createElement("style");
  style.id = "linea-hide-marked";
  style.textContent = "[data-contrast], [data-contrast] * { color: transparent !important; -webkit-text-fill-color: transparent !important; fill: transparent !important; stroke: transparent !important; text-shadow: none !important; } [data-contrast]::placeholder { color: transparent !important; -webkit-text-fill-color: transparent !important; }";
  document.head.appendChild(style);
})()`;

export const SHOW_MARKED = `document.getElementById("linea-hide-marked")?.remove()`;

/** The visible texts outside `[data-content]` (the content is not the interface), and every `aria-label` and `title`. */
export const VISIBLE_TEXTS = `(() => {
  const out = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const text = n.textContent.replace(/\\s+/g, " ").trim();
    const parent = n.parentElement;
    if (!text || !parent || parent.closest("[data-content], script, style")) continue;
    out.push(text);
  }
  document.querySelectorAll("[aria-label], [title]").forEach((el) => {
    for (const name of ["aria-label", "title"]) {
      const value = el.getAttribute(name);
      if (value) out.push(value);
    }
  });
  return out;
})()`;

/** The rectangles of every `[data-optic]`, by name. */
export const OPTIC_GROUPS = `Array.from(document.querySelectorAll("[data-optic]")).map((el) => {
  const r = el.getBoundingClientRect();
  return { name: el.getAttribute("data-optic"), x: r.x, y: r.y, width: r.width, height: r.height };
})`;

/** How far from a stroke its background still counts, in CSS pixels. */
const NEXT_TO_INK = 1;

/**
 * Runs in a second target (`about:blank`) of the same Chrome: decodes the PNG into a canvas and, for each
 * box (CSS pixels, scaled by `dpr`), returns the lightest and the darkest pixel inside it. Of a `stained` one, only of the
 * pixels behind its strokes and up to `NEXT_TO_INK` px from them, which `inkedBase64`, the same shot with the ink, tells: what is
 * between two words, or over a short letter, is not what a letter is read against.
 */
export function WORST_PIXELS(
  pngBase64: string,
  inkedBase64: string,
  boxes: { x: number; y: number; width: number; height: number; stained?: boolean }[],
  dpr: number,
): string {
  return `(async () => {
  const drawn = async (png) => {
    const bitmap = await createImageBitmap(await (await fetch("data:image/png;base64," + png)).blob());
    const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d", { willReadFrequently: true });
    ctx.drawImage(bitmap, 0, 0);
    return { bitmap, ctx };
  };
  const { bitmap, ctx } = await drawn("${pngBase64}");
  const boxes = ${JSON.stringify(boxes)};
  const inked = boxes.some((box) => box.stained) ? (await drawn("${inkedBase64}")).ctx : null;
  const reach = Math.round(${NEXT_TO_INK} * ${dpr});
  const lin = Array.from({ length: 256 }, (_, v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });
  return boxes.map((box) => {
    const x0 = Math.max(0, Math.floor(box.x * ${dpr}));
    const y0 = Math.max(0, Math.floor(box.y * ${dpr}));
    const x1 = Math.min(bitmap.width, Math.ceil((box.x + box.width) * ${dpr}));
    const y1 = Math.min(bitmap.height, Math.ceil((box.y + box.height) * ${dpr}));
    if (x1 <= x0 || y1 <= y0) return null;
    const { data } = ctx.getImageData(x0, y0, x1 - x0, y1 - y0);
    let near = null;
    if (box.stained) {
      const ink = inked.getImageData(x0, y0, x1 - x0, y1 - y0).data;
      const [wide, high] = [x1 - x0, y1 - y0];
      near = new Uint8Array(wide * high);
      for (let y = 0; y < high; y++) for (let x = 0; x < wide; x++) {
        const i = (y * wide + x) * 4;
        if (Math.abs(ink[i] - data[i]) + Math.abs(ink[i + 1] - data[i + 1]) + Math.abs(ink[i + 2] - data[i + 2]) < 96) continue;
        for (let v = Math.max(0, y - reach); v <= Math.min(high - 1, y + reach); v++) near.fill(1, v * wide + Math.max(0, x - reach), v * wide + Math.min(wide - 1, x + reach) + 1);
      }
      if (!near.includes(1)) return null;
    }
    let light = null, dark = null, lightL = -1, darkL = 2;
    for (let i = 0; i < data.length; i += 4) {
      if (near !== null && near[i / 4] === 0) continue;
      const l = 0.2126 * lin[data[i]] + 0.7152 * lin[data[i + 1]] + 0.0722 * lin[data[i + 2]];
      if (l > lightL) { lightL = l; light = { r: data[i], g: data[i + 1], b: data[i + 2] }; }
      if (l < darkL) { darkL = l; dark = { r: data[i], g: data[i + 1], b: data[i + 2] }; }
    }
    return { light, dark };
  });
})()`;
}
