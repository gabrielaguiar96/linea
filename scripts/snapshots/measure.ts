// Expressions for the browser's `Runtime.evaluate`: they only read boxes, texts and pixels. The verdicts
// are `check.ts`, which is tested without a browser.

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
 * Starts reading the backdrop's layers every 4 ms into the page (`LookSample`), dropping any earlier reads;
 * `LOOK_SAMPLES` stops and takes them. Read in the page, so the reads keep the fade's own clock.
 */
export const LOOK_SAMPLER = `(() => {
  clearInterval(window.__lineaLookTimer);
  const start = performance.now();
  const samples = [];
  window.__lineaLookSamples = samples;
  const read = () =>
    samples.push({
      t: performance.now() - start,
      layers: Array.from(document.querySelectorAll("[data-look]")).map((el) => ({ look: el.getAttribute("data-look"), opacity: Number(getComputedStyle(el).opacity) })),
    });
  read();
  window.__lineaLookTimer = setInterval(read, 4);
})()`;

/** Stops the reads `LOOK_SAMPLER` started and returns them. */
export const LOOK_SAMPLES = `(() => {
  clearInterval(window.__lineaLookTimer);
  return window.__lineaLookSamples ?? [];
})()`;

/** The top layer's opacity while two are drawn (a look fading in), else -1. */
export const LOOK_MIX = `(() => {
  const layers = document.querySelectorAll("[data-look]");
  return layers.length === 2 ? Number(getComputedStyle(layers[1]).opacity) : -1;
})()`;

/**
 * The boxes of every `[data-contrast="<role>"]`. The rectangle is the union of the `Range.getClientRects()`
 * of the element's text nodes; for an `svg` it is the `getBoundingClientRect()`. The color is the computed
 * `color`; for an `svg` it is the `fill` unless that is `none`, else the `stroke` (`currentColor` is the
 * `color`: stroke icons have `fill="none"`, so they count by the stroke). The alpha is multiplied by the
 * `opacity` of the element and of each ancestor. `floors` is the nearest `[data-floors]` ancestor's (the
 * backdrop whose floors measure it). `inTopBar` marks the descendants of `[data-optic=top-bar]`; `inList`,
 * those of a `[data-list]` scroller (the queue's and the search's). A text field is its content box, in its typed
 * text's color, or its placeholder's while empty.
 * `clips` are the rects of the element and of the ancestors that clip it (up its containing blocks) whose
 * overflow is not `visible`, each with `scrollsX` / `scrollsY` when that axis's overflow is `auto` or
 * `scroll`: what they cut is not drawn (`measuredPart`). `rows` are the element's rows of text, whole (not cut
 * to any scroller): its text rects, each trimmed to its line box, merged where they share a row (`hardCuts`). An element whose computed
 * `visibility` is not `visible` is not drawn, and is left out.
 */
export const MARKED_BOXES = `(() => {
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
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    const rects = [];
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      // Text that is not drawn (an aux line the column hides, \`data-cut\`) is no part of the box.
      if (!n.textContent.trim() || getComputedStyle(n.parentElement).visibility !== "visible") continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      // A row's line box: the text rect is the font's content area, which overhangs a tight line-height
      // by a pixel or so above and below (no ink there); the half-leading is even, so the middles agree.
      const lineHeight = parseFloat(getComputedStyle(n.parentElement).lineHeight);
      for (const r of range.getClientRects()) {
        if (r.width === 0 || r.height === 0) continue;
        x0 = Math.min(x0, r.left); y0 = Math.min(y0, r.top);
        x1 = Math.max(x1, r.right); y1 = Math.max(y1, r.bottom);
        const trim = lineHeight < r.height ? (r.height - lineHeight) / 2 : 0;
        rects.push({ x0: r.left, y0: r.top + trim, x1: r.right, y1: r.bottom - trim });
      }
    }
    if (x0 === Infinity) return null;
    // One row per band: a rect whose middle is inside the last row belongs to it (the words of a row; the
    // next row's content area overlaps this one's by a pixel or so, but its middle is far below).
    rects.sort((a, b) => a.y0 - b.y0);
    const rows = [];
    for (const r of rects) {
      const last = rows[rows.length - 1];
      if (last && (r.y0 + r.y1) / 2 < last.y1) {
        last.x0 = Math.min(last.x0, r.x0); last.x1 = Math.max(last.x1, r.x1); last.y1 = Math.max(last.y1, r.y1);
      } else rows.push({ ...r });
    }
    return { x: x0, y: y0, width: x1 - x0, height: y1 - y0, rows: rows.map((r) => ({ x: r.x0, y: r.y0, width: r.x1 - r.x0, height: r.y1 - r.y0 })) };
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
    // What is under a modal sheet is dimmed on purpose, and partly covered: nobody reads it there.
    if (el.closest("[inert]")) return;
    const rect = rectOf(el);
    if (!rect) return;
    const color = colorOf(el);
    for (let a = el; a; a = a.parentElement) color.a *= +getComputedStyle(a).opacity;
    const text = el.getAttribute("aria-label") || el.textContent.trim().replace(/\\s+/g, " ").slice(0, 40) || el.tagName.toLowerCase();
    const topBar = document.querySelector("[data-optic=top-bar]");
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
      inList: !!el.closest("[data-list]"),
      clips: clipsOf(el),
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
 * box and merged by row, as `MARKED_BOXES` reads them. A line with no text (the instrumental dots) is one row,
 * its box.
 * `null` when there is no scroller.
 */
export const LYRICS_READ = `(() => {
  const s = document.querySelector("[data-lyrics-scroller]");
  if (!s) return null;
  const r = s.getBoundingClientRect();
  const rowsOf = (line, aux) => {
    const rects = [];
    const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (!n.textContent.trim() || (n.parentElement.closest("[data-aux]") !== null) !== aux) continue;
      const lineHeight = parseFloat(getComputedStyle(n.parentElement).lineHeight);
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const q of range.getClientRects()) {
        if (q.width === 0 || q.height === 0) continue;
        const trim = lineHeight < q.height ? (q.height - lineHeight) / 2 : 0;
        rects.push({ y0: q.top + trim, y1: q.bottom - trim });
      }
    }
    rects.sort((a, b) => a.y0 - b.y0);
    const rows = [];
    for (const q of rects) {
      const last = rows[rows.length - 1];
      if (last && (q.y0 + q.y1) / 2 < last.y1) last.y1 = Math.max(last.y1, q.y1);
      else rows.push({ ...q });
    }
    if (rows.length === 0 && !aux) {
      const b = line.getBoundingClientRect();
      return [{ y: b.top, height: b.height }];
    }
    return rows.map((q) => ({ y: q.y0, height: q.y1 - q.y0 }));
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
  const pill = s.parentElement.querySelector(".pill");
  return {
    top: pill ? pill.getBoundingClientRect().bottom : s.parentElement.getBoundingClientRect().top,
    scroller: {
      y: r.top + edge,
      height: r.height - edge,
      fadeTop: Number(s.dataset.fadeTop),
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

/**
 * Runs in a second target (`about:blank`) of the same Chrome: decodes the PNG into a canvas and, for each
 * box (CSS pixels, scaled by `dpr`), returns the lightest and the darkest pixel inside it.
 */
export function WORST_PIXELS(
  pngBase64: string,
  boxes: { x: number; y: number; width: number; height: number }[],
  dpr: number,
): string {
  return `(async () => {
  const bitmap = await createImageBitmap(await (await fetch("data:image/png;base64,${pngBase64}")).blob());
  const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(bitmap, 0, 0);
  const lin = Array.from({ length: 256 }, (_, v) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });
  return ${JSON.stringify(boxes)}.map((box) => {
    const x0 = Math.max(0, Math.floor(box.x * ${dpr}));
    const y0 = Math.max(0, Math.floor(box.y * ${dpr}));
    const x1 = Math.min(bitmap.width, Math.ceil((box.x + box.width) * ${dpr}));
    const y1 = Math.min(bitmap.height, Math.ceil((box.y + box.height) * ${dpr}));
    if (x1 <= x0 || y1 <= y0) return null;
    const { data } = ctx.getImageData(x0, y0, x1 - x0, y1 - y0);
    let light = null, dark = null, lightL = -1, darkL = 2;
    for (let i = 0; i < data.length; i += 4) {
      const l = 0.2126 * lin[data[i]] + 0.7152 * lin[data[i + 1]] + 0.0722 * lin[data[i + 2]];
      if (l > lightL) { lightL = l; light = { r: data[i], g: data[i + 1], b: data[i + 2] }; }
      if (l < darkL) { darkL = l; dark = { r: data[i], g: data[i + 1], b: data[i + 2] }; }
    }
    return { light, dark };
  });
})()`;
}
