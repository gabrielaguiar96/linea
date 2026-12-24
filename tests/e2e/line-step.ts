// A change of the lyrics' current line, frame by frame, as the page draws it (ui.e2e, player.e2e): the list must
// slide and the light pass in one movement (`src/lib/lineStep.ts`).
import { LINE_STEP } from "../../src/lib/lineStep";

/** One frame: when, how far down the window the new line is, and the alpha of the new line and of the one before it. */
export type Frame = [at: number, y: number, lit: number, before: number];
/** The change, from the last frame before it on. */
export type Step = { frames: Frame[]; from: string; to: string };

/** Notes every frame of the next change of line, for `ms` after it: `takeStep` reads them. */
const NOTE_STEP = (ms: number) => `(() => {
  const lines = () => [...document.querySelectorAll('[data-lyrics-scroller] [data-line]')];
  const active = () => lines().find((line) => line.dataset.active === 'true')?.dataset.line ?? null;
  const from = active();
  const seen = [];
  let to = null;
  let until = Infinity;
  const read = () => Object.fromEntries(lines().map((line) => [line.dataset.line, [line.getBoundingClientRect().top, Number(getComputedStyle(line).getPropertyValue('--dim'))]]));
  window.__lineaStep = null;
  const frame = () => {
    const now = performance.now();
    seen.push([now, read()]);
    if (to === null && active() !== from) { to = active(); until = now + ${ms}; seen.splice(0, seen.length - 2); }
    if (now < until) return requestAnimationFrame(frame);
    window.__lineaStep = { from, to, frames: seen.map(([at, rows]) => [at - seen[0][0], rows[to][0], rows[to][1], rows[from]?.[1] ?? 0]) };
  };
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

/** For the log: each frame's time and how far the list and the light are. */
export const saidStep = (step: Step) => JSON.stringify(along(step).map(({ at, slid, lit }) => [Math.round(at), Number(slid.toFixed(2)), Number(lit.toFixed(2))]));

/** How far along each frame is, from 0 to 1: the list's slide, the new line's light and the one before's going. */
export function along({ frames }: Step): { at: number; slid: number; lit: number; gone: number }[] {
  const [first, last] = [frames[0], frames[frames.length - 1]];
  const share = (value: number, from: number, to: number) => (value - from) / (to - from);
  return frames.map(([at, y, lit, before]) => ({ at, slid: share(y, first[1], last[1]), lit: share(lit, first[2], last[2]), gone: share(before, first[3], last[3]) }));
}

/** What is wrong with a step that must be one movement, in words; empty when it is one. */
export function twoMovements(step: Step): string[] {
  const frames = along(step);
  const wrong: string[] = [];
  const near = (a: number, b: number) => Math.abs(a - b) <= 0.05;
  const said = ({ at, slid, lit, gone }: (typeof frames)[number]) => `at ${Math.round(at)} ms the list was ${slid.toFixed(2)} of the way, the new line's light ${lit.toFixed(2)}, the old one's ${gone.toFixed(2)}`;
  if (Math.abs(step.frames[0][1] - step.frames[step.frames.length - 1][1]) < 10) wrong.push("the list did not move");
  for (const frame of frames) if (!near(frame.slid, frame.lit) || !near(frame.slid, frame.gone)) wrong.push(said(frame));
  const between = frames.filter(({ slid }) => slid > 0.02 && slid < 0.98);
  // A loaded machine draws few of them: two are not a jump, and each one is held to the rule above.
  if (between.length < 2) wrong.push(`only ${between.length} frames between the two lines`);
  frames.forEach((frame, i) => {
    if (i > 0 && frame.slid < frames[i - 1].slid - 0.005) wrong.push(`back: ${said(frame)}`);
  });
  return wrong;
}
