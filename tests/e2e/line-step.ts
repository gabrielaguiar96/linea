// A change of the lyrics' current line, frame by frame, as the page draws it (ui.e2e, player.e2e): the list must
// slide and the light pass in one movement (`src/lib/lineStep.ts`).
import { LINE_STEP } from "../../src/lib/lineStep";

/** One frame: when, how far down the window the new line is, and the alpha of the new line and of the one before it. */
export type Frame = [at: number, y: number, lit: number, before: number];
/** The change, from the last frame before it on. */
export type Step = { frames: Frame[]; from: string; to: string; /** How the page went (`data-step`): `slid`, or why not. */ went: string; /** How many frames the page drew in the first half of the slide it asked for; `null`, it asked for none. */ drawn: number | null };

/** Fixes the motion the page is asked for, in its code and in its styles, whatever the machine's own preference (GitHub's
 *  Macs and Windows ask for less); answers with the machine's. `null` gives it back. */
export const preferMotion = (evaluate: (expression: string) => Promise<string>, motion: "full" | "reduced" | null) =>
  evaluate(`(() => {
    const own = window.__lineaMatch ??= window.matchMedia.bind(window);
    window.matchMedia = ${motion === null} ? own : (query) => query.includes('prefers-reduced-motion')
      ? { matches: ${motion === "reduced"} === query.includes('reduce)'), media: query, addEventListener() {}, removeEventListener() {} }
      : own(query);
    const queries = window.__lineaQueries ??= (() => {
      const found = [];
      const look = (rules) => { for (const rule of rules) { if (rule.media?.mediaText.includes('prefers-reduced-motion')) found.push([rule, rule.media.mediaText]); if (rule.cssRules) look(rule.cssRules); } };
      for (const sheet of document.styleSheets) look(sheet.cssRules);
      return found;
    })();
    for (const [rule, text] of queries) rule.media.mediaText = ${motion === null} ? text : ${motion === "reduced"} === text.includes('reduce)') ? 'all' : 'not all';
    return own('(prefers-reduced-motion: reduce)').matches ? 'reduced' : 'full';
  })()`);

/** Notes every frame of the next change of line, for `ms` after it, and when the list was given its slide. The first look
 *  is taken right here, before the answer: whatever brings the change can only come after it. */
const NOTE_STEP = (ms: number) => `(() => {
  const lines = () => [...document.querySelectorAll('[data-lyrics-scroller] [data-line]')];
  const active = () => lines().find((line) => line.dataset.active === 'true')?.dataset.line ?? null;
  const from = active();
  const seen = [];
  let to = null;
  let until = Infinity;
  const read = () => Object.fromEntries(lines().map((line) => [line.dataset.line, [line.getBoundingClientRect().top, Number(getComputedStyle(line).getPropertyValue('--dim'))]]));
  window.__lineaStep = null;
  let slide = null;
  const animate = Element.prototype.animate;
  Element.prototype.animate = function (...asked) { if (this.matches('.ll__list')) slide ??= performance.now(); return animate.apply(this, asked); };
  const look = () => {
    const now = performance.now();
    seen.push([now, read()]);
    return now;
  };
  const frame = () => {
    const now = look();
    if (to === null && active() !== from) { to = active(); until = now + ${ms}; seen.splice(0, seen.length - 2); }
    if (now < until) return requestAnimationFrame(frame);
    Element.prototype.animate = animate;
    const drawn = slide === null ? null : seen.filter(([at]) => at >= slide && at <= slide + ${LINE_STEP.durationS * 500}).length;
    window.__lineaStep = { drawn, from, to, went: document.querySelector('[data-lyrics-scroller]').dataset.step, frames: seen.map(([at, rows]) => [at - seen[0][0], rows[to][0], rows[to][1], rows[from]?.[1] ?? 0]) };
  };
  look();
  requestAnimationFrame(frame);
  return from;
})()`;

const STEP = "JSON.stringify(window.__lineaStep ?? null)";

/** The page has this line's lyrics on (their state comes to it a moment after the app has them). */
export const lineOn = (text: string) => `String(document.querySelector('[data-lyrics-scroller] [data-line][data-active="true"]')?.textContent.includes(${JSON.stringify(text)}) ?? false)`;

/** The next change of line, every frame of it, once `change` (a seek, or nothing: the music goes on) brings it. */
export async function nextStep(evaluate: (expression: string) => Promise<string>, change: () => Promise<unknown> = async () => {}): Promise<Step> {
  await evaluate(NOTE_STEP(LINE_STEP.durationS * 1_000 + 400));
  await change();
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    const step = JSON.parse((await evaluate(STEP)) || "null") as Step | null;
    if (step !== null) return step;
    await Bun.sleep(100);
  }
  throw new Error("the current line never changed");
}

/** The page drew enough of the slide to say how it went. A machine too busy to draw it says nothing of it: the slide was
 *  asked for, and the frames of its first half, where the list is on the way at every one but the first, never came. */
export const measured = ({ drawn }: Step) => drawn === null || drawn > 3;

/** For the log: each frame's time and how far the list and the light are. */
export const saidStep = (step: Step) => `${step.went}${measured(step) ? "" : `, NOT MEASURED (the page drew ${step.drawn} frames of the slide's first half)`} ` + JSON.stringify(along(step).map(({ at, slid, lit }) => [Math.round(at), Number(slid.toFixed(2)), Number(lit.toFixed(2))]));

/** How far along each frame is, from 0 to 1: the list's slide, the new line's light and the one before's going. */
export function along({ frames }: Step): { at: number; slid: number; lit: number; gone: number }[] {
  const [first, last] = [frames[0], frames[frames.length - 1]];
  const share = (value: number, from: number, to: number) => (value - from) / (to - from);
  return frames.map(([at, y, lit, before]) => ({ at, slid: share(y, first[1], last[1]), lit: share(lit, first[2], last[2]), gone: share(before, first[3], last[3]) }));
}

/** What is wrong with a step that must be one movement, in words; empty when it is one. */
export function twoMovements(step: Step): string[] {
  const frames = along(step);
  const wrong: string[] = step.went === "slid" ? [] : [`it went straight there: ${step.went}`];
  const near = (a: number, b: number) => Math.abs(a - b) <= 0.05;
  const said = ({ at, slid, lit, gone }: (typeof frames)[number]) => `at ${Math.round(at)} ms the list was ${slid.toFixed(2)} of the way, the new line's light ${lit.toFixed(2)}, the old one's ${gone.toFixed(2)}`;
  if (Math.abs(step.frames[0][1] - step.frames[step.frames.length - 1][1]) < 10) wrong.push("the list did not move");
  for (const frame of frames) if (!near(frame.slid, frame.lit) || !near(frame.slid, frame.gone)) wrong.push(said(frame));
  const between = frames.filter(({ slid }) => slid > 0.02 && slid < 0.98);
  // A loaded machine draws few of them: two are not a jump, and each one is held to the rule above.
  if (between.length < 2 && measured(step)) wrong.push(`only ${between.length} frames between the two lines`);
  frames.forEach((frame, i) => {
    if (i > 0 && frame.slid < frames[i - 1].slid - 0.005) wrong.push(`back: ${said(frame)}`);
  });
  return wrong;
}

/** How the text at the top of the lyrics is drawn in one frame, by the mask alone (however dim a line is, its cut is as
 *  hard): the most it changes from one pixel of a row to the next, how strong it is right where the top (or a clip) cuts
 *  a row, and the most any row cut there shows. `band`: how much of the top is not drawn, the pill's; `fade`: how long the
 *  fade under it is; `faint`: how strong the faintest row the top does not cut starts; `y`: where the list is drawn. */
export type Top = { at: number; jump: number; edge: number; crumb: number; band: number; fade: number; faint: number; y: number };

/** Notes `Top` right here, before the answer, then at every frame until `ms` after the next change of line, off what the
 *  page really draws: the mask, each line's visibility, and any clip on it. A frame is read at its end, by a
 *  ResizeObserver, which the browser calls after every `requestAnimationFrame` of it and before it paints: read among
 *  those, the list was already on its way and the mask, which the lyrics set in one of theirs, still the frame before's.
 *  A row's ink is its line box less the air of its type. */
const NOTE_TOP = (ms: number) => `(() => {
  const scroller = document.querySelector('[data-lyrics-scroller]');
  const list = scroller.querySelector('.ll__list');
  const active = () => scroller.querySelector('[data-active="true"]')?.dataset.line;
  const from = active();
  const start = performance.now();
  const seen = [];
  let until = Infinity;
  window.__lineaTop = null;
  const mask = () => {
    const css = getComputedStyle(scroller);
    const stops = [...(css.maskImage && css.maskImage !== 'none' ? css.maskImage : css.webkitMaskImage).matchAll(/rgba?\\(([^)]*)\\)\\s+([\\d.]+)px/g)].map((m) => [Number(m[2]), Number(m[1].split(',')[3] ?? 1)]);
    return (y) => {
      if (stops.length === 0) return 1;
      if (y <= stops[0][0]) return stops[0][1];
      for (let i = 1; i < stops.length; i++) if (y <= stops[i][0]) {
        const [[a, x], [b, z]] = [stops[i - 1], stops[i]];
        return b === a ? z : x + (z - x) * (y - a) / (b - a);
      }
      return 1;
    };
  };
  const look = () => {
    const band = Number(scroller.dataset.edge);
    const box = scroller.getBoundingClientRect();
    const alpha = mask();
    let [jump, edge, crumb, faint] = [0, 0, 0, 1];
    for (const line of scroller.querySelectorAll('[data-line]')) {
      const css = getComputedStyle(line);
      const own = line.getBoundingClientRect();
      if (css.visibility !== 'visible' || own.bottom < box.top || own.top > box.top + box.height / 2) continue;
      const clip = /^inset\\((-?[\\d.]+)px/.exec(css.clipPath);
      const cut = Math.max(band, clip ? own.top + Number(clip[1]) - box.top : 0);
      const range = document.createRange();
      range.selectNodeContents(line);
      const height = parseFloat(css.lineHeight);
      for (const row of range.getClientRects()) {
        const middle = (row.top + row.bottom) / 2 - box.top;
        const [top, bottom] = [middle - 0.33 * height, middle + 0.33 * height];
        if (bottom <= cut || top >= box.height / 2) continue;
        const first = Math.max(top, cut);
        if (top < cut) { edge = Math.max(edge, alpha(cut)); crumb = Math.max(crumb, alpha(bottom)); }
        else faint = Math.min(faint, alpha(top));
        for (let y = first; y + 1 <= bottom; y++) jump = Math.max(jump, Math.abs(alpha(y + 1) - alpha(y)));
      }
    }
    seen.push({ at: performance.now() - start, jump, edge, crumb, band, fade: Number(scroller.dataset.fadeTop), faint, y: list.getBoundingClientRect().top });
  };
  const probe = document.body.appendChild(document.createElement('i'));
  probe.style.cssText = 'position:fixed;width:1px;height:1px;opacity:0;pointer-events:none';
  const atTheEnd = new ResizeObserver(() => {
    look();
    if (until === Infinity && active() !== from) until = performance.now() + ${ms};
    if (performance.now() < until) return requestAnimationFrame(() => (probe.style.width = probe.offsetWidth === 1 ? '2px' : '1px'));
    atTheEnd.disconnect();
    probe.remove();
    window.__lineaTop = seen;
  });
  look();
  atTheEnd.observe(probe);
  return '';
})()`;

/** The top of the lyrics at every frame from now to the end of the next change of line, which `change` brings (or the music). */
export async function nextTop(evaluate: (expression: string) => Promise<string>, change: () => Promise<unknown> = async () => {}): Promise<Top[]> {
  await evaluate(NOTE_TOP(LINE_STEP.durationS * 1_000 + 200));
  await change();
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    const top = JSON.parse((await evaluate("JSON.stringify(window.__lineaTop ?? null)")) || "null") as Top[] | null;
    if (top !== null) return top;
    await Bun.sleep(100);
  }
  throw new Error("the current line never changed");
}

/** What cuts the text at the top, in words; empty when it melts there at every frame, still and moving. */
export function cutAtTop(frames: Top[]): string[] {
  const said = ({ at, jump, edge, crumb }: Top) => `at ${Math.round(at)} ms: ${jump.toFixed(2)} from one pixel to the next, ${edge.toFixed(2)} at the edge, ${crumb.toFixed(2)} left of a row`;
  const wrong = frames.filter(({ jump, edge }) => jump > 0.08 || edge > 0.08).map(said);
  // Still: nothing is left of a row the edge cuts.
  for (const rest of [frames[0], frames[frames.length - 1]]) if (rest.crumb > 0.02) wrong.push(`still, ${said(rest)}`);
  // Where nothing melts at rest, nothing does with the list still there: the fade comes and goes with it.
  for (const rest of [frames[0], frames[frames.length - 1]].filter(({ fade }) => fade === 0)) {
    const early = frames.find(({ y, band, faint }) => Math.abs(y - rest.y) < 1 && band === rest.band && faint < 0.9);
    if (early) wrong.push(`at ${Math.round(early.at)} ms: a row melts to ${early.faint.toFixed(2)} with the list where nothing does`);
  }
  return wrong;
}

/** For the log: the worst frame. */
export const saidTop = (frames: Top[]) => `${frames.length} frames, at most ${Math.max(...frames.map((f) => f.jump)).toFixed(3)} from one pixel to the next and ${Math.max(...frames.map((f) => f.edge)).toFixed(3)} at the edge; still ${frames[frames.length - 1].crumb.toFixed(3)}`;
