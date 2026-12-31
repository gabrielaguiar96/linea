// The lyrics on their way from a form of the window to another, with what no source gives the app yet (word by word,
// another line under each) and with the instrumental's dots: the real screen (`Playing.svelte`) alone in a real
// browser with no window, a frame at a time by a clock of the test's own. Plain lines are the app's e2e
// (`ytmusic.e2e.test.ts`). Linux only, as `ytmusic-page.browser.test.ts`.
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { build } from "vite";
import { launchChrome, type Browser } from "./cdp";

const HAS_CHROME = process.platform === "linux" && Bun.which(process.env.CHROME ?? "google-chrome") !== null;
const ROOT = join(import.meta.dir, "../..");
/** Pictures of every flight, for a person to look at. */
const SHOTS = process.env.LINEA_FORMS_SHOTS;
const FRAME_MS = 1000 / 60;
// Every frame of some twenty ways, with the lines' blur drawn by the processor.
setDefaultTimeout(400_000);

const FORMS = { column: [600, 600], wide: [960, 600], clipColumn: [600, 716], immersive: [800, 450], youtube: [960, 530], bar: [600, 80] } as const;
type Form = keyof typeof FORMS;

/** The page's clock is the test's: `__step(ms)` is one frame, for the code's frames and for the CSS's transitions. */
const CLOCK = `(() => {
  let now = 1000, asked = [], ids = 0;
  const real = requestAnimationFrame.bind(window);
  performance.now = () => now;
  window.requestAnimationFrame = (call) => (asked.push([++ids, call]), ids);
  window.cancelAnimationFrame = (id) => { asked = asked.filter(([mine]) => mine !== id); };
  window.__painted = () => new Promise((done) => real(() => real(() => done(true))));
  window.__step = async (ms) => {
    now += ms;
    const calls = asked; asked = [];
    for (const [, call] of calls) call(now);
    await Promise.resolve();
    for (const animation of document.getAnimations()) {
      const at = animation.__at ?? 0;
      if (animation.__at === undefined) animation.pause();
      animation.__at = at + ms;
      if (animation.__at >= animation.effect.getComputedTiming().endTime) animation.finish(); else animation.currentTime = animation.__at;
    }
    await window.__painted();
    // One that began as this frame was laid out (a ResizeObserver) ran by the browser's own clock since.
    for (const animation of document.getAnimations()) if (animation.__at === undefined) { animation.pause(); animation.currentTime = animation.__at = 0; }
    return window.__read();
  };
  const seen = (el) => { let all = 1; for (let e = el; e instanceof Element; e = e.parentElement) all *= Number(getComputedStyle(e).opacity); return getComputedStyle(el).visibility === "hidden" ? 0 : all; };
  const box = ({ left, top, right, bottom }) => [left, top, right - left, bottom - top];
  const rows = (el, skip) => {
    const all = [];
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (!node.data.trim() || (skip && node.parentElement.closest(skip))) continue;
      const range = document.createRange(); range.selectNodeContents(node);
      for (const r of range.getClientRects()) {
        if (r.width === 0) continue;
        const last = all.at(-1);
        const alpha = seen(node.parentElement);
        if (last && (r.top + r.bottom) / 2 < last.bottom && (r.top + r.bottom) / 2 > last.top) { last.left = Math.min(last.left, r.left); last.right = Math.max(last.right, r.right); }
        else all.push({ left: r.left, top: r.top, right: r.right, bottom: r.bottom, alpha });
      }
    }
    return all.map((row) => [...box(row), row.alpha]);
  };
  window.__read = () => {
    const playing = document.querySelector(".playing").getBoundingClientRect();
    const lines = [...document.querySelectorAll("[data-line]")].map((line) => ({
      id: line.dataset.line, seen: seen(line), current: line.dataset.active === "true", cut: line.querySelectorAll(":scope > .row").length,
      rows: line.querySelector(".instr") ? [] : rows(line, "[data-aux]"),
      dots: [...line.querySelectorAll(".instr")].map((e) => box(e.getBoundingClientRect())),
      aux: [...line.querySelectorAll("[data-aux]")].map((e) => ({ seen: seen(e), cut: e.querySelectorAll(".row").length, rows: rows(e) })),
    }));
    const caption = [...document.querySelectorAll(".caption > .line, .caption > .after > .next")].map((e) => ({ next: e.matches(".next"), seen: seen(e), rows: rows(e), dots: [...e.querySelectorAll(".instr")].map((d) => box(d.getBoundingClientRect())) }));
    const bar = [...document.querySelectorAll(".bar-line")].map((e) => ({ seen: seen(e), rows: rows(e), dots: [...e.querySelectorAll(".instr")].map((d) => box(d.getBoundingClientRect())) }));
    const hands = [...document.querySelectorAll("[data-rate]")].map((e) => ({ name: e.dataset.rate, seen: seen(e), box: box(e.querySelector("g").getBoundingClientRect()) }));
    const words = [...document.querySelectorAll(".text")].map((e) => ({ seen: seen(e), box: box(e.getBoundingClientRect()) }));
    return { hands, words, moving: document.querySelector("[data-form-moving]") !== null, size: [playing.width, playing.height], lines, bar, caption };
  };
})()`;

type Rect = [x: number, y: number, width: number, height: number];
/** And how much of it is seen. */
type Row = [...Rect, number];
interface Line {
  id: string;
  seen: number;
  current: boolean;
  cut: number;
  rows: Row[];
  dots: Rect[];
  aux: { seen: number; cut: number; rows: Row[] }[];
}
interface Frame {
  moving: boolean;
  size: [number, number];
  lines: Line[];
  /** Like and dislike, and the title and the artist. */
  hands: { name: string; seen: number; box: Rect }[];
  words: { seen: number; box: Rect }[];
  bar: { seen: number; rows: Row[]; dots: Rect[] }[];
  /** The two lines on the clip. */
  caption: { next: boolean; seen: number; rows: Row[]; dots: Rect[] }[];
}

describe.skipIf(!HAS_CHROME)("the lyrics between two forms, in a real browser", () => {
  const dist = mkdtempSync(join(tmpdir(), "linea-forms-"));
  let server: ReturnType<typeof Bun.serve>;
  beforeAll(async () => {
    await build({ configFile: false, logLevel: "error", root: join(import.meta.dir, "forms"), publicDir: join(ROOT, "public"), plugins: [svelte()], build: { outDir: dist, emptyOutDir: true, target: "es2022" } });
    server = Bun.serve({
      port: 0,
      async fetch(request) {
        const path = new URL(request.url).pathname;
        const file = Bun.file(path.startsWith("/fixture-covers/") ? join(ROOT, "tests/fixtures/covers", basename(path)) : join(dist, path === "/" ? "index.html" : path));
        return (await file.exists()) ? new Response(file) : new Response("not found", { status: 404 });
      },
    });
  });
  afterAll(() => {
    server?.stop(true);
    rmSync(dist, { recursive: true, force: true });
  });

  /** The screen with `fixture`, and how to take it from a form to another: every frame of the way, the one before it
   *  first and the one it rests in last. `turn`, how many frames in it goes to `then` instead. */
  async function opened(fixture: string) {
    const browser: Browser = await launchChrome(`http://127.0.0.1:${server.port}/?fixture=${fixture}`, { headless: true, size: [1200, 900], script: CLOCK });
    for (let tries = 0; tries < 100 && !(await browser.evaluate("!!window.go && !!document.querySelector('[data-line]')")); tries += 1) await Bun.sleep(50);
    await browser.evaluate("document.fonts.ready.then(() => __painted())");
    const step = async (ms = FRAME_MS) => (await browser.evaluate<Frame>(`__step(${ms})`))!;
    const go = (form: Form) => browser.evaluate(`go("${form}", ${FORMS[form].join(", ")}).then(() => true)`);
    const fly = async (from: Form, to: Form, turn?: { after: number; then: Form }) => {
      const frames = [await step()];
      const name = `${fixture}-${from}-${to}${turn ? `-${turn.then}` : ""}`;
      await go(to);
      for (let n = 1; n < 200; n += 1) {
        if (turn && n === turn.after) await go(turn.then);
        frames.push(await step());
        if (SHOTS && n % 6 === 0 && n <= 60) {
          mkdirSync(SHOTS, { recursive: true });
          writeFileSync(join(SHOTS, `${name}-${String(n).padStart(2, "0")}.png`), await browser.picture());
        }
        if (!frames.at(-1)!.moving) break;
      }
      // What passes a little after it (CSS), and the box's own size.
      for (let n = 0; n < 3; n += 1) await step(200);
      frames.push(await step());
      return frames;
    };
    return { fly, close: browser.close };
  }

  const WAYS: [Form, Form, { after: number; then: Form }?][] = [
    ["column", "wide"],
    ["wide", "bar"],
    ["bar", "column"],
    ["column", "youtube"],
    ["youtube", "column"],
    ["column", "bar", { after: 12, then: "wide" }],
    ["wide", "column", { after: 12, then: "wide" }],
    ["wide", "column"],
    // The clip in one column: from its cover and back, from two columns and back, and from the bar.
    ["column", "clipColumn"],
    ["clipColumn", "youtube"],
    ["youtube", "clipColumn"],
    ["clipColumn", "bar"],
    ["bar", "clipColumn"],
    ["clipColumn", "column", { after: 12, then: "clipColumn" }],
    ["clipColumn", "column"],
    // And with the lyrics on it, two lines of their own: the same, and from one to the other.
    ["column", "immersive"],
    ["immersive", "clipColumn"],
    ["clipColumn", "immersive"],
    ["immersive", "youtube"],
    ["youtube", "immersive"],
    ["immersive", "bar"],
    ["bar", "immersive"],
    ["immersive", "column", { after: 12, then: "immersive" }],
    ["immersive", "column"],
  ];

  test.concurrent.each(["playing-words", "playing-instrumental", "playing-aux"])("%s", async (fixture) => {
    const { fly, close } = await opened(fixture);
    const wrong: string[] = [];
    try {
      for (const [from, to, turn] of WAYS) {
        const began = Date.now();
        const frames = await fly(from, to, turn);
        console.log(`MEASURE ${fixture} ${from} to ${to}${turn ? `, then ${turn.then}` : ""}: ${frames.length} frames in ${Date.now() - began} ms`);
        wrong.push(...faults(frames, turn !== undefined, [from, to, turn?.then].includes("bar")).map((fault) => `${from} ${to}${turn ? ` ${turn.then}` : ""}: ${fault}`));
      }
    } finally {
      await close();
    }
    expect(wrong).toEqual([]);
  });
});

/** Some of it in the window. */
const inside = ({ size }: Frame, [x, y, width, height]: Rect | Row) => x + width > 0 && y + height > 0 && x < size[0] && y < size[1];
/** What a person would see wrong in a flight: `turned` midway, or `withBar` at an end of it. */
function faults(frames: Frame[], turned: boolean, withBar: boolean): string[] {
  const wrong = new Map<string, string>();
  const say = (what: string, detail: string) => wrong.has(what) || wrong.set(what, `${what}: ${detail}`);
  const middle = ([x, y, width, height]: Rect | Row) => [x + width / 2, y + height / 2] as const;
  /** Each text by name, where its middle is, as far as it is seen. */
  const places = (frame: Frame) => {
    const all = new Map<string, { at: readonly [number, number]; box: Rect | Row; seen: number }>();
    const put = (name: string, box: Rect | Row, seen: number) => all.set(name, { at: middle(box), box, seen });
    for (const line of frame.lines) {
      line.rows.forEach((row, n) => put(`${line.id} row ${n}`, row, row[4]));
      line.dots.forEach((dots) => put(`${line.id} dots`, dots, line.seen));
      line.aux.forEach((aux, k) => aux.rows.forEach((row, n) => put(`${line.id} aux ${k} row ${n}`, row, row[4])));
    }
    for (const hand of frame.hands) put(hand.name, hand.box, hand.seen);
    frame.bar.forEach((line, k) => [...line.rows, ...line.dots].forEach((box) => put(line.dots.length > 0 ? "bar dots" : `bar ${frame.bar.length - k}`, box, line.seen)));
    for (const line of frame.caption) [...line.rows, ...line.dots].forEach((box, n) => put(`caption ${line.next ? "next" : "current"} row ${n}`, box, line.seen));
    return all;
  };
  const before = frames.map(places);
  // How far each one goes: the spring gathers speed by it, under two hundredths of it more in each frame than in the last.
  // Turned back, by more than it covered. The two lines on the clip are gone long before they get there: all of their way counts.
  const gathers = (name: string) => {
    const at = before.flatMap((frame) => {
      const here = frame.get(name);
      return here && (name.startsWith("caption") || here.seen > 0.05) ? [here.at] : [];
    });
    const wide = (axis: 0 | 1) => Math.max(...at.map((one) => one[axis])) - Math.min(...at.map((one) => one[axis]));
    return 1.5 + (turned ? 0.06 : 0.03) * Math.hypot(wide(0), wide(1));
  };
  frames.forEach((frame, n) => {
    const here = before[n];
    for (const line of frame.lines) {
      if (line.seen < 0.05) continue;
      if (frame.moving && ((line.rows.length > 0 && line.cut !== line.rows.length) || line.aux.some((aux) => aux.seen > 0.05 && aux.cut !== aux.rows.length))) say(`${line.id} is not in rows`, `frame ${n}: ${JSON.stringify(line)}`);
      const end = Math.max(...line.rows.map(([, y, , height]) => y + height));
      line.aux.forEach((aux, k) => aux.seen > 0.05 && aux.rows.some(([, y, , height]) => y + height / 2 < end - 2) && say(`${line.id} aux ${k} is over its line`, `frame ${n}`));
    }
    for (const [name, { box, seen }] of here) {
      if (seen > 0.05 && frame.moving && (box[0] < -1 || box[0] + box[2] > frame.size[0] + 1)) say(`${name} is out of the window`, `frame ${n}: ${JSON.stringify([box, frame.size])}`);
      const [one, two] = [before[n - 1]?.get(name), before[n - 2]?.get(name)];
      if (!one || seen < 0.05 || one.seen < 0.05) continue;
      if (n === 1 || n === frames.length - 1) {
        const off = Math.hypot(box[0] - one.box[0], box[1] - one.box[1]);
        if (off > (n === 1 ? gathers(name) : 1.5)) say(`${name} ${n === 1 ? "starts" : "lands"} elsewhere`, `${JSON.stringify([one.box, box])}`);
      } else if (two && two.seen > 0.05) {
        const jump = Math.hypot(here.get(name)!.at[0] - 2 * one.at[0] + two.at[0], here.get(name)!.at[1] - 2 * one.at[1] + two.at[1]);
        if (jump > gathers(name)) say(`${name} jumps`, `frame ${n}: ${jump.toFixed(1)}, ${JSON.stringify([two.at, one.at, here.get(name)!.at])}`);
      }
    }
    // Like and dislike are there all the way, but to the bar and from it, where the transport would go over them
    // (`crossing.ts`): there, whole at both ends. And no text is under them.
    const whole = !withBar || n === 0 || n === frames.length - 1;
    if (whole && (frame.hands.length !== 2 || frame.hands.some((hand) => hand.seen < 0.99))) say("like and dislike go", `frame ${n}: ${JSON.stringify(frame.hands)}`);
    for (const { name, box: [x, y, width, height] } of frame.hands)
      for (const word of [...frame.words, ...frame.bar.flatMap((line) => line.rows.map((row) => ({ seen: line.seen, box: row })))])
        if (word.seen > 0.05 && word.box[0] < x + width && word.box[0] + word.box[2] > x && word.box[1] < y + height && word.box[1] + word.box[3] > y) say(`${name} is over a text`, `frame ${n}: ${JSON.stringify([[x, y, width, height], word])}`);
    // Nothing is there at once, nor gone, whatever it was (the last frame is a while after the one before it).
    if (n > 0 && n < frames.length - 1)
      for (const name of new Set([...here.keys(), ...before[n - 1].keys()])) {
        const [was, is] = [before[n - 1].get(name), here.get(name)];
        if (Math.abs((is?.seen ?? 0) - (was?.seen ?? 0)) > 0.25 && inside(frame, (is ?? was)!.box)) say(`${name} blinks`, `frame ${n}: ${was?.seen} to ${is?.seen}, ${JSON.stringify((is ?? was)!.box)}`);
      }
    // The bar's text comes as the lyrics' goes: never both to be read, but the row it is over.
    const barSeen = Math.max(0, ...frame.bar.map((line) => line.seen));
    for (const line of frame.lines)
      for (const [k, row] of [...line.rows.slice(line.current ? 1 : 0), ...line.aux.flatMap((aux) => aux.rows)].entries()) if (row[4] + barSeen > 1.1) say(`${line.id} other row ${k} under the bar's`, `frame ${n}: ${row[4]} and ${barSeen}`);
    // The dots of the lyrics and the bar's are one: where both show, they are in one place and of one size.
    const list = frame.lines.find((line) => line.current && line.dots.length > 0);
    const bar = frame.bar.find((line) => line.dots.length > 0);
    if (list && bar && list.seen > 0.05 && bar.seen > 0.05) {
      const off = list.dots[0].map((value, i) => Math.abs(value - bar.dots[0][i]));
      if (Math.max(...off) > 1.5) say("the dots are two", `frame ${n}: ${JSON.stringify([list.seen, list.dots[0], bar.seen, bar.dots[0]])}`);
    }
  });
  return [...wrong.values()];
}
