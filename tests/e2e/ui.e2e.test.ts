// The floating window in the background (Xvfb, no audio), driven by the control CLI only:
// sizes pick the surfaces, the buttons drive the player, the active line follows the clock.
// Runs with LINEA_E2E=1 through scripts/headless/run-linux.sh, like base.e2e.test.ts (and, like it,
// with the lyric sources on a local fake).
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { COMPACT_SIZES, STATE_TICK_MS } from "../../src/lib/autoCompact";
import { STRINGS } from "../../src/lib/i18n";
import { COLUMN_ANCHOR, anchorScrollTop } from "../../src/lib/playingLayout";
import { hardCuts } from "../../scripts/snapshots/check";
import { textRows } from "../../src/lib/textRows";
import { LINE_STEP } from "../../src/lib/lineStep";
import { type Step, type Top, along, cutAtTop, lineOn, measured, nextStep, nextTop, preferMotion, saidStep, saidTop, twoMovements } from "./line-step";
import { startLyricsFake } from "./lyrics-fake";
import { SYNC_PILL_BAND } from "../../src/lib/syncPill";
import { type Pill, PILL_PROBE, PILL_TEXT, clear } from "./pill-probe";
import { between, quietWith, resizes, windowIsWith } from "./resize-recorder";
import { okWith } from "./ctl-ok";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
/** `ctl` that must work: a failure says the app's answer. */
const ctlOk = okWith(ctl);
type State = {
  nowPlaying: { title: string; playing: boolean } | null;
  activeLine: number | null;
  lyrics: { status: string; document: { synced: boolean } | null; sync?: { status: string; reason?: string } | null };
};
const state = async () => (await ctl("state")).output as State;
const dom = async () => ((await ctl("dom")).output as { html?: string })?.html ?? "";
const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
const windowSize = async () => (await ctl("window")).output as { width: number; height: number };

/** Every wait below is for a state or an event; this limit only stops a hang, it is not a budget. */
const HANG = 60_000;
/** A test's own limit: a few waits in a row, each stopped by `HANG`. */
const TEST_LIMIT = 4 * HANG;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

const surfaceIs = (surface: string) => until(async () => (await dom()).includes(`data-surface="${surface}"`));
const surfaceNow = () => evaluate("document.getElementById('linea')?.dataset.surface ?? ''");

/** The window at `size`, without asking for it (`windowIsWith`). */
const windowIs = windowIsWith(until, windowSize);

/** The window at `size`, asked again while something else still moves it: the mini-player of a moment
 *  ago is fixed until its rule lets go (`COMPACT_DEBOUNCE_MS` after the lyrics come), and gives back the
 *  size it had then. */
const windowAt = (size: { width: number; height: number }) =>
  until(async () => {
    // On its way between two forms it ends at the size of the one it goes to.
    if ((await evaluate("String(!!document.getElementById('linea').style.width)")) === "true") return false;
    const now = await windowSize();
    if (now.width === size.width && now.height === size.height) return true;
    await ctlOk("window", "--size", `${size.width}x${size.height}`);
    return false;
  });
const COLUMN = { width: 600, height: 600 };
/** How long a check that nothing happens watches. */
const QUIET_MS = 1_000;
/** The window is still and the page knows it (`quietWith`): where a step may be marked from. */
const quiet = quietWith(until, evaluate, windowSize, QUIET_MS);
const activeLine = async () => /data-line="([^"]+)"[^>]*data-active="true"/.exec(await dom())?.[1] ?? null;

async function play(title: string, positionMs: number, status = "found") {
  await ctl("fake", "--title", title, "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", String(positionMs));
  await ctlOk("wait", "--state", status, "--timeout", String(HANG));
}

const playing = async () => (await state()).nowPlaying?.playing;

/** How many times app.log (run-linux.sh keeps the app's stderr in `$LINEA_CACHE_DIR/app.log`) has `line`. */
function appLogCount(line: string): number {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(file) ? readFileSync(file, "utf8").split(line).length - 1 : 0;
}

/** app.log's hub lines from the last one that has `mark` on. */
function appLogFrom(mark: string): string {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  if (!existsSync(file)) return "(no app.log)";
  const lines = readFileSync(file, "utf8").split("\n");
  let at = 0;
  lines.forEach((line, i) => {
    if (line.includes(mark)) at = i;
  });
  return lines.slice(at).filter((line) => line.includes("linea_core::playback")).join("\n");
}

/**
 * The lyrics' scroller as the follow sees it: its width, height and scroll, the current line's box, the
 * fade it draws and, for each line drawn (`visibility` visible), its rows of text in the window, each
 * trimmed to its line box (`textRows`), for `hardCuts`.
 */
const SCROLLER = `JSON.stringify((() => {
  const s = document.querySelector('[data-lyrics-scroller]');
  const row = s && s.querySelector('[data-line][data-active="true"]');
  if (!s || !row) return null;
  const r = s.getBoundingClientRect();
  // From where the lyrics are drawn: under the pill while it is there.
  const edge = +s.dataset.edge;
  const fade = { y: r.top + edge, height: r.height - edge, top: +s.dataset.fadeTop, bottom: +s.dataset.fadeBottom, clear: +s.dataset.fadeClear, power: +s.dataset.fadePower, end: { clear: +s.dataset.fadeEndClear, power: +s.dataset.fadeEndPower } };
  const textRows = ${textRows};
  const lines = [...s.querySelectorAll('[data-line]')].filter((l) => getComputedStyle(l).visibility === 'visible').map((l) => ({
    label: l.dataset.line,
    fade,
    rows: textRows(l).map((row) => ({ x: row.left, y: row.top, width: row.right - row.left, height: row.bottom - row.top })),
  }));
  return { width: s.clientWidth, height: s.clientHeight, scrollTop: s.scrollTop, offsetTop: row.offsetTop, offsetHeight: row.offsetHeight, fadeTop: fade.top, clearTop: +s.dataset.clearTop, lines };
})())`;
type Scroller = {
  width: number;
  height: number;
  scrollTop: number;
  offsetTop: number;
  offsetHeight: number;
  fadeTop: number;
  /** How near the top the current line may rest. */
  clearTop: number;
  lines: Parameters<typeof hardCuts>[0];
};
const scroller = async () => JSON.parse((await evaluate(SCROLLER)) || "null") as Scroller | null;
/** How far the scroll is from the one that rests the current line at the column's anchor: `COLUMN_ANCHOR` of the lyrics
 *  under the pill's band, which the scroller goes over. */
const offAnchor = (s: Scroller) => {
  const anchor = (SYNC_PILL_BAND + COLUMN_ANCHOR * (s.height - SYNC_PILL_BAND)) / s.height;
  return Math.abs(s.scrollTop - anchorScrollTop({ offsetTop: s.offsetTop, offsetHeight: s.offsetHeight }, anchor, s.height, s.clearTop, "middle", SYNC_PILL_BAND));
};

/** The app's page process (WebKitGTK's web process): a descendant of `LINEA_APP_PID` (run-linux.sh). */
function pageProcess(): number | null {
  const app = Number(process.env.LINEA_APP_PID ?? 0);
  const parent = new Map<number, number>();
  const name = new Map<number, string>();
  for (const entry of readdirSync("/proc").filter((e) => /^\d+$/.test(e))) {
    try {
      const stat = readFileSync(`/proc/${entry}/stat`, "utf8"); // "pid (comm) state ppid ..."
      const close = stat.lastIndexOf(")");
      name.set(Number(entry), stat.slice(stat.indexOf("(") + 1, close));
      parent.set(Number(entry), Number(stat.slice(close + 2).split(" ")[1]));
    } catch {
      // The process ended while being read.
    }
  }
  const underApp = (pid: number) => {
    for (let p = parent.get(pid); p !== undefined && p > 1; p = parent.get(p)) if (p === app) return true;
    return false;
  };
  return [...name].find(([pid, comm]) => comm.startsWith("WebKitWebProces") && underApp(pid))?.[0] ?? null;
}

describe.if(process.env.LINEA_E2E === "1" && process.platform === "linux")("floating window, in the background", () => {
  let lyrics: { release: (title: string) => void; stop: () => void } | null = null;
  beforeAll(() => {
    lyrics = startLyricsFake();
  });
  afterAll(() => lyrics?.stop());

  test("each_size_shows_its_surface", async () => {
    await play("the cure", 60_000);
    for (const [size, surface] of [["420x640", "column"], ["820x480", "wide"], ["600x90", "bar"], ["600x600", "column"]] as const) {
      const [width, height] = size.split("x").map(Number);
      expect(await windowAt({ width, height })).toBe(true);
      expect(await surfaceIs(surface)).toBe(true);
    }
  }, TEST_LIMIT);

  test("the_next_line_comes_and_lights_in_one_movement", async () => {
    await preferMotion(evaluate, "full");
    // A line every 4 s: the fifth, at 21 s, goes to the sixth at 25 s.
    for (const size of [COLUMN, { width: 820, height: 480 }]) {
      await play("the cure", 22_000);
      expect(await windowAt(size)).toBe(true);
      expect(await until(async () => (await evaluate(lineOn("the cure line 5"))) === "true")).toBe(true);
      const step = await nextStep(evaluate);
      console.log(`MEASURE line step ${size.width}: ${saidStep(step)}`);
      expect(twoMovements(step)).toEqual([]);
      const at = along(step).find(({ slid }) => slid > 0.999)?.at ?? Infinity;
      if (measured(step)) expect(at).toBeLessThan(LINE_STEP.durationS * 1_000 + 300);
      // Drawn where it is scrolled to, at the anchor.
      if (size === COLUMN) expect(offAnchor((await scroller())!)).toBeLessThan(1);
    }
  }, TEST_LIMIT);

  test("a_clock_put_right_late_and_by_much_still_slides_to_the_line_beside", async () => {
    await preferMotion(evaluate, "full");
    await play("the cure", 21_500);
    expect(await windowAt(COLUMN)).toBe(true);
    // The fifth first: the sixth may still be there from the test before.
    for (const line of ["the cure line 5", "the cure line 6"]) expect(await until(async () => (await evaluate(lineOn(line))) === "true", 6_000)).toBe(true);
    // Stopped just past the line's start, at 25 s, and read again only 1.5 s later: the player's report puts the
    // clock most of a second back, on the line before. Neither the wait nor the size of it is the person's jump.
    await ctlOk("action", "pause");
    await Bun.sleep(1_500);
    const step = await nextStep(evaluate, () => ctlOk("action", "seek", "24300"));
    console.log(`MEASURE line step back: ${saidStep(step)}`);
    // Back a line: the lyrics come down.
    expect(step.frames[step.frames.length - 1][1]).toBeGreaterThan(step.frames[0][1]);
    expect(twoMovements(step)).toEqual([]);
  }, TEST_LIMIT);

  test("a_song_that_plays_draws_the_window_again_only_as_something_seen_changes", async () => {
    // The clock moves the bar a few pixels a second, the time once and the lyrics every 4 s: a frame for each, and the
    // step of the lyrics between two lines, which is some half a second of them. A loop would draw at every one.
    await preferMotion(evaluate, "full");
    for (const [size, surface] of [[COLUMN, "column"], [{ width: 820, height: 480 }, "wide"], [{ width: 600, height: 90 }, "bar"]] as const) {
      await play("the cure", 60_000);
      expect(await windowAt(size)).toBe(true);
      expect(await surfaceIs(surface)).toBe(true);
      expect(await quiet()).toBe(true);
      await evaluate(`(() => {
        window.__drawn?.watch.disconnect();
        const seen = (window.__drawn = { from: performance.now(), frames: new Set(), bar: new Set(), said: new Set() });
        const look = () => {
          seen.frames.add(document.timeline.currentTime);
          seen.bar.add(document.querySelector(".progress__track span")?.getBoundingClientRect().width);
          seen.said.add(document.querySelector("[aria-valuetext]")?.getAttribute("aria-valuetext"));
        };
        seen.watch = new MutationObserver(look);
        seen.watch.observe(document.getElementById("app"), { subtree: true, childList: true, characterData: true, attributes: true });
        return "on";
      })()`);
      const line = await activeLine();
      await Bun.sleep(8_000);
      const drawn = JSON.parse(await evaluate("(window.__drawn.watch.disconnect(), JSON.stringify({ s: (performance.now() - window.__drawn.from) / 1000, frames: window.__drawn.frames.size, bar: window.__drawn.bar.size, said: window.__drawn.said.size }))")) as { s: number; frames: number; bar: number; said: number };
      const perSecond = drawn.frames / drawn.s;
      console.log(`MEASURE redraws ${surface}: ${perSecond.toFixed(1)} a second in ${drawn.s.toFixed(1)} s, ${drawn.bar} places of the bar, ${drawn.said} times said`);
      expect(perSecond).toBeLessThan(25);
      // And it did go on.
      expect(drawn.bar).toBeGreaterThan(5);
      expect(drawn.said).toBeGreaterThan(5);
      if (line !== null) expect(await activeLine()).not.toBe(line);
    }
  }, TEST_LIMIT);

  test("the_blurred_cover_is_a_picture_drawn_once_for_a_song_and_a_form", async () => {
    await play("the cure", 60_000);
    const wide = { width: 820, height: 480 };
    expect(await windowAt(wide)).toBe(true);
    expect(await surfaceIs("wide")).toBe(true);
    const art = () => evaluate("(() => { const e = document.querySelector('.backdrop__art'); return e === null ? 'none' : e.tagName + ' ' + getComputedStyle(e).filter; })()");
    expect(await until(async () => (await art()) === "CANVAS none", 10_000)).toBe(true);
    expect(await quiet()).toBe(true);
    await evaluate(`(() => {
      if (window.__puts === undefined) {
        const put = CanvasRenderingContext2D.prototype.putImageData;
        CanvasRenderingContext2D.prototype.putImageData = function (...given) {
          if (this.canvas.classList.contains("backdrop__art")) window.__puts++;
          return put.apply(this, given);
        };
      }
      window.__puts = 0;
      return "on";
    })()`);
    const puts = async () => Number(await evaluate("String(window.__puts)"));
    // The song that plays draws none, whatever its clock, its lines and its buttons do.
    await Bun.sleep(3 * QUIET_MS);
    expect(await puts()).toBe(0);
    await play("interlude song", 5_000);
    expect(await until(async () => (await puts()) > 0, 10_000)).toBe(true);
    await ctlOk("action", "pause");
    await ctlOk("action", "play");
    await Bun.sleep(3 * QUIET_MS);
    expect(await puts()).toBe(1);
    expect(await art()).toBe("CANVAS none");
  }, TEST_LIMIT);

  test("the_top_melts_at_every_frame_and_no_edge_cuts_a_letter", async () => {
    await preferMotion(evaluate, "full");
    const still = () => Bun.sleep(LINE_STEP.durationS * 1_000 + 100);
    /** The track from `from` on, at `size`, with its line `on` lit and at rest. */
    const at = async (title: string, from: number, size: { width: number; height: number }, on: string) => {
      await play(title, from);
      expect(await windowAt(size)).toBe(true);
      expect(await until(async () => (await evaluate(lineOn(on))) === "true")).toBe(true);
      await still();
    };
    const melts = (name: string, top: Top[]) => {
      console.log(`MEASURE top ${name}: ${saidTop(top)}`);
      expect(cutAtTop(top)).toEqual([]);
    };
    const WIDE = { width: 820, height: 480 };
    // Lines on one row, and the fourth line of the other on four rows or more, whose last ones go up past the top.
    for (const size of [{ width: 380, height: 600 }, COLUMN, { width: 600, height: 900 }, WIDE]) {
      await at("the cure", 21_500, size, "the cure line 5");
      melts(`the cure ${size.width}x${size.height}`, await nextTop(evaluate));
      await at("wrap song", 17_500, size, "wrap song line 4");
      melts(`wrap song ${size.width}x${size.height}`, await nextTop(evaluate));
      // The first line to go past the top, where nothing melted before, and the way back in: a line at a time.
      await at("the cure", 9_500, size, "the cure line 2");
      await ctlOk("action", "pause");
      const to = async (line: number) => {
        const top = await nextTop(evaluate, () => ctlOk("action", "seek", String(4_000 * line + 2_000)));
        return { top, melted: [top[0].fade > 0, top[top.length - 1].fade > 0] };
      };
      let line = 3;
      let out = await to(line);
      while (!out.melted[1] && line < 9) out = await to(++line);
      expect(out.melted).toEqual([false, true]);
      melts(`the first out ${size.width}x${size.height}, line ${line}`, out.top);
      const back = await to(line - 1);
      expect(back.melted).toEqual([true, false]);
      melts(`and back in ${size.width}x${size.height}`, back.top);
    }
    // Under the pill, which takes the top of the lyrics side by side: a track of its own, whose sync has just ended.
    await at("the cure", 60_000, WIDE, "the cure line 14");
    await play("wrap song", 10_500);
    expect(await until(async () => (await evaluate(lineOn("wrap song line 2"))) === "true" && (await evaluate("document.querySelector('[data-lyrics-scroller]').dataset.edge")) !== "0", 2_400)).toBe(true);
    const under = await nextTop(evaluate);
    expect(under.some(({ band }) => band > 0)).toBe(true);
    melts("under the pill", under);
  }, 2 * TEST_LIMIT);

  test("quick_lines_go_on_from_where_the_list_is", async () => {
    await preferMotion(evaluate, "full");
    await play("quick song", 10_000);
    expect(await windowAt(COLUMN)).toBe(true);
    expect(await until(async () => (await evaluate(lineOn("quick line"))) === "true")).toBe(true);
    // Several steps, each begun before the last one ended: one line's way down the window, frame by frame.
    await evaluate(`(() => {
      window.__lineaWay = null;
      const line = () => document.querySelector('[data-line][data-active="true"]');
      const followed = line().dataset.line;
      const way = [];
      const start = performance.now();
      const frame = () => {
        const row = document.querySelector('[data-line="' + followed + '"]');
        way.push([performance.now() - start, row.getBoundingClientRect().top]);
        if (performance.now() - start < 1500) requestAnimationFrame(frame); else window.__lineaWay = way;
      };
      requestAnimationFrame(frame);
      return followed;
    })()`);
    let way: [number, number][] | null = null;
    expect(await until(async () => (way = JSON.parse((await evaluate("JSON.stringify(window.__lineaWay)")) || "null")) !== null)).toBe(true);
    const moves = way!.slice(1).map(([at, y], i) => ({ ms: at - way![i][0], up: way![i][1] - y }));
    const total = moves.reduce((sum, { up }) => sum + up, 0);
    expect(total).toBeGreaterThan(150);
    // Never back, never still for long, and never a whole line in one frame.
    expect(moves.filter(({ up }) => up < -0.5)).toEqual([]);
    const line = total / (1_500 / 300);
    expect(moves.filter(({ up, ms }) => ms < 40 && up > 0.6 * line)).toEqual([]);
  }, TEST_LIMIT);

  /** Nothing in between: the frame the light is on the new line, all of it is, and the list is there. */
  const onTheWay = (step: Step) => along(step).filter(({ slid, lit }) => (slid > 0.01 || lit > 0.01) && (slid < 0.99 || lit < 0.99));
  /** What moves in the lyrics now: the list and the lines' transitions. */
  const moving = () => evaluate("String(document.querySelector('[data-lyrics-scroller]').getAnimations({ subtree: true }).length)");
  /** On the fifth line, from 22 s on. */
  const onFifth = async () => {
    await play("the cure", 22_000);
    expect(await windowAt(COLUMN)).toBe(true);
    expect(await until(async () => (await evaluate(lineOn("the cure line 5"))) === "true")).toBe(true);
    await Bun.sleep(LINE_STEP.durationS * 1_000);
  };

  test("a_jump_goes_there_at_once_with_its_light", async () => {
    await preferMotion(evaluate, "full");
    await onFifth();
    // The player's own jump, three lines further: near enough to slide, were it played.
    const lines = await nextStep(evaluate, () => ctlOk("action", "seek", "38000"));
    expect([lines.went, onTheWay(lines)]).toEqual(["lines", []]);
    // The person's, to the line beside: a tap on it, as the page takes it.
    await onFifth();
    const next = await evaluate("[...document.querySelectorAll('[data-line]')].find((line) => line.textContent.includes('the cure line 6')).dataset.line");
    const seek = await nextStep(evaluate, () => ctlOk("click", `[data-line="${next}"]`));
    expect([seek.went, onTheWay(seek)]).toEqual(["seek", []]);
    // Asked for less motion.
    await onFifth();
    await preferMotion(evaluate, "reduced");
    const less = await nextStep(evaluate);
    await preferMotion(evaluate, "full");
    expect([less.went, onTheWay(less)]).toEqual(["reduced-motion", []]);
    // Laid out anew under the step, which only the layout says: the light waits for no list. By more than the blank before
    // the first line gives back (`leadBlank`), or no line moves.
    await onFifth();
    await evaluate("(document.querySelector('.ll__list').style.paddingTop = '300px')");
    const anew = await nextStep(evaluate);
    await evaluate("(document.querySelector('.ll__list').style.paddingTop = '')");
    expect([anew.went, onTheWay(anew)]).toEqual(["layout", []]);
  }, TEST_LIMIT);

  test("a_line_that_came_while_hidden_is_there_when_the_window_is_back", async () => {
    await preferMotion(evaluate, "full");
    await onFifth();
    /** The app is on this line: the page, which draws nothing hidden, may only learn it when it is back. */
    const plays = (line: number) => until(async () => (await state()).activeLine === line - 1);
    /** The window shown again, and whether the page is on that line the moment it knows it is back, before it draws: the
     *  page is told of it a while after the window is asked for, on a slow machine. */
    const backOn = async (line: number) => {
      await evaluate(`(() => { window.__back = ''; const back = () => { if (document.hidden) return; document.removeEventListener('visibilitychange', back); window.__back = ${lineOn(`the cure line ${line}`)}; }; document.addEventListener('visibilitychange', back); return 'on'; })()`);
      await ctlOk("window", "--show");
      expect(await until(async () => (await evaluate("window.__back")) !== "")).toBe(true);
      return evaluate("window.__back");
    };
    await ctlOk("window", "--hide");
    expect(await plays(6)).toBe(true);
    expect(await backOn(6)).toBe("true");
    expect(await evaluate("document.querySelector('[data-lyrics-scroller]').dataset.step")).toBe("hidden");
    expect(await moving()).toBe("0");
    expect(offAnchor((await scroller())!)).toBeLessThan(1);
    // Hidden, and far from where it was.
    await ctlOk("window", "--hide");
    await ctlOk("action", "seek", "60000");
    expect(await plays(14)).toBe(true);
    await Bun.sleep(2 * STATE_TICK_MS);
    expect(await backOn(14)).toBe("true");
    expect(await moving()).toBe("0");
    expect(offAnchor((await scroller())!)).toBeLessThan(1);
    // The next one, seen, slides again.
    expect((await nextStep(evaluate)).went).toBe("slid");
  }, TEST_LIMIT);

  test("nothing_fades_but_with_a_step", async () => {
    await preferMotion(evaluate, "full");
    await onFifth();
    // Too low for a fade that melts a whole row: there the bottom hides the line it would cut (`cutLines`).
    expect(await windowAt({ width: 600, height: 320 })).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    // Scrolled by hand, a line that an edge hides or lets go is hidden or there, with no fade.
    await evaluate(`(() => {
      const scroller = document.querySelector('[data-lyrics-scroller]');
      const seen = { cuts: new Set(), moving: 0 };
      window.__lineaHand = null;
      let left = 40;
      scroller.dispatchEvent(new WheelEvent('wheel'));
      const frame = () => {
        seen.cuts.add([...scroller.querySelectorAll('.line[data-cut]')].map((line) => line.dataset.line).join());
        seen.moving = Math.max(seen.moving, scroller.getAnimations({ subtree: true }).length);
        scroller.scrollTop += 5;
        if (left-- > 0) requestAnimationFrame(frame); else window.__lineaHand = { cuts: seen.cuts.size, moving: seen.moving };
      };
      requestAnimationFrame(frame);
      return '';
    })()`);
    let hand: { cuts: number; moving: number } | null = null;
    expect(await until(async () => (hand = JSON.parse((await evaluate("JSON.stringify(window.__lineaHand)")) || "null")) !== null)).toBe(true);
    expect(hand!.cuts).toBeGreaterThan(1);
    expect(hand!.moving).toBe(0);
    // The change of line that comes while the person reads elsewhere takes nothing with it either.
    const from = await evaluate("document.querySelector('[data-line][data-active=true]').dataset.line");
    let most = 0;
    expect(await until(async () => {
      most = Math.max(most, Number(await moving()));
      return (await evaluate("document.querySelector('[data-line][data-active=true]').dataset.line")) !== from;
    }, 6_000)).toBe(true);
    expect(await evaluate("document.querySelector('[data-lyrics-scroller]').dataset.step")).toBe("hand");
    expect(Math.max(most, Number(await moving()))).toBe(0);
  }, TEST_LIMIT);

  test("crossing_the_switch_back_and_forth_leaves_one_transport", async () => {
    // One tree draws both forms: at no moment of a quick run across the line (`WIDTH_TWO_COLUMN_MIN`) are there two.
    await play("the cure", 60_000);
    // Asked after the track plays: run alone, the app opens on nothing playing, the fixed mini-player.
    expect(await windowAt({ width: 630, height: 560 })).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    await evaluate(`(() => { const seen = (window.__crossed = { transports: [], surfaces: [] }); const add = (list, one) => list.at(-1) === one || list.push(one);
      const look = () => { add(seen.transports, document.querySelectorAll("[data-action=playPause]").length); add(seen.surfaces, document.getElementById("linea").dataset.surface); }; look();
      new MutationObserver(look).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["data-surface"] }); return "on"; })()`);
    for (const [size, surface] of [["650x560", "wide"], ["630x560", "column"], ["650x560", "wide"], ["630x560", "column"], ["650x560", "wide"]]) {
      await ctlOk("window", "--size", size);
      expect(await until(async () => (await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''")) === size)).toBe(true);
      expect(await surfaceNow()).toBe(surface);
    }
    expect(JSON.parse(await evaluate("JSON.stringify(window.__crossed)"))).toEqual({ transports: [1], surfaces: ["column", "wide", "column", "wide", "column", "wide"] });
    const before = await playing();
    await ctlOk("click", "[data-action=playPause]");
    expect(await until(async () => (await playing()) !== before)).toBe(true);
  }, TEST_LIMIT);

  test("the_bar_sits_over_the_cover_column_and_never_over_the_lyrics", async () => {
    await play("the cure", 60_000);
    expect(await windowAt({ width: 420, height: 640 })).toBe(true);
    const rects = async () =>
      JSON.parse(
        await evaluate(
          "JSON.stringify((() => { const r = (s) => { const e = document.querySelector(s); if (!e) return null; const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom]; }; return { bar: r('[data-regular-chrome]'), body: r('.ptc__body'), input: r('[data-search-input]') }; })())",
        ),
      ) as { bar: number[] | null; body: number[] | null; input: number[] | null };
    const overlaps = (a: number[], b: number[]) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    for (const [size, surface] of [["420x640", "column"], ["820x480", "wide"]] as const) {
      await ctlOk("window", "--size", size);
      expect(await surfaceIs(surface)).toBe(true);
      expect(await until(async () => {
        const { bar, body } = await rects();
        return bar !== null && body !== null && !overlaps(bar, body);
      })).toBe(true);
      // 🔍 opens the search in the lyrics' rectangle, under the bar (beside it in two columns).
      await ctlOk("click", "[data-player-tab=search]");
      expect(await until(async () => {
        const { bar, body, input } = await rects();
        return bar !== null && body !== null && input !== null && !overlaps(bar, input) && input[0] >= body[0] - 1 && input[2] <= body[2] + 1;
      })).toBe(true);
      // Again: back to the lyrics.
      await ctlOk("click", "[data-player-tab=search]");
      expect(await until(async () => (await rects()).input === null)).toBe(true);
      // ≡ opens Linea's queue in the same place, lit while it shows; again, back to the lyrics.
      const queueShown = () => evaluate("String(!!document.querySelector('.ptc__panel') && !!document.querySelector('[data-player-tab=queue][aria-selected=true]'))");
      await ctlOk("click", "[data-player-tab=queue]");
      expect(await until(async () => (await queueShown()) === "true")).toBe(true);
      await ctlOk("click", "[data-player-tab=queue]");
      expect(await until(async () => (await queueShown()) === "false")).toBe(true);
    }
    // ≡ and 🔍 are the bar's tabs: no ♫ (the window is the lyrics), and the key's ⚙ went with the key.
    expect(await evaluate("JSON.stringify([...document.querySelectorAll('[data-player-tab]')].map((e) => e.dataset.playerTab))")).toBe(JSON.stringify(["queue", "search"]));
    // The dock bar has no top bar.
    await ctlOk("window", "--size", "600x90");
    expect(await surfaceIs("bar")).toBe(true);
    expect((await rects()).bar).toBeNull();
    await ctlOk("window", "--size", "600x600");
    expect(await surfaceIs("column")).toBe(true);
  }, TEST_LIMIT);

  test("a volume nobody was asked about shows no level, and the system's question comes as the person first uses it", async () => {
    const drawn = () => evaluate("document.querySelector('[data-volume]')?.dataset.volume ?? ''");
    const heard = async () => ((await ctlOk("state")) as { volume: number | string | null }).volume;
    const fake = (title: string, ...volume: string[]) => ctlOk("fake", "--title", title, "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "15000", ...volume);
    await fake("the cure", "--volume", "48", "--asks", "allow");
    expect(await until(async () => (await drawn()) === "unasked")).toBe(true);
    // Neither the pointer over it nor time asks.
    await evaluate("(() => { document.querySelector('[data-volume]').dispatchEvent(new PointerEvent('pointerenter')); return ''; })()");
    expect(await until(async () => (await evaluate("String(document.querySelector('[data-volume-open]') !== null)")) === "true")).toBe(true);
    expect(await evaluate("document.querySelector('[data-volume] [role=slider]').getAttribute('aria-valuenow') ?? 'none'")).toBe("none");
    await Bun.sleep(1_000);
    expect((await heard())).toBe("unasked");
    // A press of the icon does, and is then done: silence, and back to the level the player was at.
    await ctlOk("click", "[data-action=mute]");
    expect(await until(async () => (await drawn()) === "0" && (await heard()) === 0)).toBe(true);
    await ctlOk("click", "[data-action=mute]");
    expect(await until(async () => (await drawn()) === "48" && (await heard()) === 48)).toBe(true);

    // They say no: a player with no volume, as any other.
    await fake("drivers license", "--volume", "48", "--asks", "deny");
    expect(await until(async () => (await drawn()) === "unasked")).toBe(true);
    await ctlOk("click", "[data-action=mute]");
    expect(await until(async () => (await evaluate("String(document.querySelector('[data-volume]') === null)")) === "true")).toBe(true);
    expect((await heard())).toBeNull();
  }, 60_000);

  test("a player with a volume has a speaker, and one with none leaves the row as it was", async () => {
    // Whatever is on: the play keeps its place, and the queue its own.
    const row = async () => JSON.parse(await evaluate("JSON.stringify(['[data-volume]', '[data-action=playPause]', '[data-player-tab=queue]'].map((at) => { const r = document.querySelector(at)?.getBoundingClientRect(); return r ? Math.round(r.left) : null; }))")) as (number | null)[];
    await ctlOk("window", "--size", "600x600");
    const fake = (...volume: string[]) => ctlOk("fake", "--title", "the cure", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "15000", ...volume);
    await fake("--volume", "30");
    expect(await until(async () => (await row())[0] !== null)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    const [, play, queue] = await row();
    await ctlOk("volume", "80");
    expect(await until(async () => (await evaluate("document.querySelector('[data-volume]')?.dataset.volume ?? ''")) === "80")).toBe(true);
    await fake();
    expect(await until(async () => (await row())[0] === null)).toBe(true);
    expect(await row()).toEqual([null, play, queue]);
    expect((await ctl("volume", "10")).code).not.toBe(0);
  }, TEST_LIMIT);

  test("the search over the idle screen takes the idle text's place", async () => {
    await ctlOk("fake", "--clear");
    expect(await surfaceIs("idle")).toBe(true);
    const shown = async () => {
      const html = await dom();
      return { idle: html.includes('data-action="openHome"'), search: html.includes("data-search-input") };
    };
    expect(await shown()).toEqual({ idle: true, search: false });
    await ctlOk("click", "[data-player-tab=search]");
    expect(await until(async () => {
      const now = await shown();
      return now.search && !now.idle;
    })).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    expect(await until(async () => {
      const now = await shown();
      return now.idle && !now.search;
    })).toBe(true);
  }, TEST_LIMIT);

  test("no lyrics turns the window into the fixed mini-player, and back", async () => {
    await play("zzqx linea sem letra", 0, "not-found");
    expect(await surfaceIs("nolyrics")).toBe(true);
    expect(await until(async () => {
      const { width, height } = await windowSize();
      return width === 320 && height === 488;
    })).toBe(true);
    await play("the cure", 60_000);
    expect(await until(async () => {
      const { width, height } = await windowSize();
      return width === 600 && height === 600;
    })).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
  }, TEST_LIMIT);

  test("nothing_playing_is_the_mini_player_and_a_song_brings_the_size_back", async () => {
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    await ctlOk("fake", "--clear");
    expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    expect(await surfaceIs("idle")).toBe(true);
    await play("the cure", 60_000);
    expect(await windowIs(COLUMN)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
  }, TEST_LIMIT);

  test("a_panel_over_the_mini_player_has_room_and_a_song_still_brings_the_size_back", async () => {
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    await ctlOk("fake", "--clear");
    expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    // The search and the queue need the height; closing them gives it back.
    for (const tab of ["search", "queue"]) {
      await ctlOk("click", `[data-player-tab=${tab}]`);
      expect(await windowIs(COMPACT_SIZES.open)).toBe(true);
      await ctlOk("click", `[data-player-tab=${tab}]`);
      expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    }
    // A song that starts with the search open: the size from before the mini-player, not one of its own.
    await ctlOk("click", "[data-player-tab=search]");
    expect(await windowIs(COMPACT_SIZES.open)).toBe(true);
    await play("the cure", 60_000);
    expect(await windowIs(COLUMN)).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    // Lyrics that are not there: the same, from its own height.
    await play("zzqx linea sem letra", 0, "not-found");
    expect(await windowIs(COMPACT_SIZES.nolyrics)).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]");
    expect(await windowIs(COMPACT_SIZES.open)).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]");
    expect(await windowIs(COMPACT_SIZES.nolyrics)).toBe(true);
    await play("the cure", 60_000);
    expect(await windowIs(COLUMN)).toBe(true);
  }, TEST_LIMIT);

  test("a_track_change_through_nothing_never_resizes_the_window", async () => {
    // A player that lets the track go for a moment between two songs: nothing playing for less than the
    // mini-player's debounce (`COMPACT_DEBOUNCE_MS`, 600 ms: two 250 ms state ticks plus a margin, since a
    // gap shorter than a tick can show for two) never moves the window (Review Focus 5).
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    await quiet();
    const mark = Number(await evaluate("Math.round(performance.now())"));
    await ctlOk("fake", "--clear");
    // The page's surface, read every ~20 ms (the state comes every 250 ms) until nothing plays; the next
    // song at that same moment, so it comes within the debounce even a tick late.
    const deadline = Date.now() + HANG;
    while ((await surfaceNow()) !== "idle" && Date.now() < deadline) await Bun.sleep(20);
    await ctl("fake", "--title", "plain song", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "15000");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    await Bun.sleep(QUIET_MS);
    const moved = between(await resizes(evaluate), mark);
    console.log(`MEASURE through nothing ${process.platform}: ${JSON.stringify(moved)} window ${JSON.stringify(await windowSize())}`);
    expect(moved).toEqual([]);
    const size = await windowSize();
    expect({ width: size.width, height: size.height }).toEqual(COLUMN);
  }, TEST_LIMIT);

  test("retry_now_finds_the_lyrics_that_failed", async () => {
    // LRCLIB is down for the flaky song until the test lets it up: the lyrics did not load and wait for a
    // retry (the core's own come with backoff, `retry_delay`, and fail too while it is down), and the
    // screen offers "Try again", which asks the core now. While LRCLIB is down the lyrics can only be
    // waiting, so the press reaches `retry_lyrics` while they are, however late a loaded machine runs it.
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    const RETRIED = "lyrics retried now";
    const retriedBefore = appLogCount(RETRIED);
    await ctlOk("fake", "--title", "flaky song", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "15000");
    const pillEnabled = async () => (await evaluate("String(document.querySelector('[data-action=retryLyrics]')?.disabled === false)")) === "true";
    expect(await until(pillEnabled)).toBe(true);
    await ctlOk("click", "[data-action=retryLyrics]");
    // The press asked the core while the lyrics waited: `retry_lyrics` writes this line only then (hub.rs).
    // Read from the log, never from the clock.
    const asked = await until(async () => appLogCount(RETRIED) === retriedBefore + 1);
    // A red says why: the hub's lines from this track on (its detection, each resolution, the retry).
    if (!asked) console.log(`app.log from the flaky song:\n${appLogFrom("title=flaky song")}`);
    expect(asked).toBe(true);
    // Its lookup failed too (LRCLIB is still down): the answer comes back and the pill is enabled again.
    expect(await until(pillEnabled)).toBe(true);
    // LRCLIB comes back: the next press finds the lyrics (unless the core's own retry got there first,
    // which is why the click's answer is not checked).
    lyrics!.release("flaky song");
    const released = Date.now();
    await ctl("click", "[data-action=retryLyrics]");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    console.log(`MEASURE retry now ${process.platform}: found ${Date.now() - released} ms after LRCLIB came back`);
    // Lyrics: the mini-player gives the window back.
    expect(await windowIs(COLUMN)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
  }, TEST_LIMIT);

  test("the_search_over_no_lyrics_leaves_its_margins_dragging", async () => {
    // With the search open, the panel stacks over the bottom block: the 20 px sides, the 18 px foot and
    // the gap between the panel and the block hold no control, so they drag the window (Tauri drags only
    // when the element under the press carries the mark itself).
    await play("zzqx linea sem letra", 0, "not-found");
    expect(await surfaceIs("nolyrics")).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    expect(await until(async () => (await dom()).includes("data-search-input"))).toBe(true);
    const probe = `JSON.stringify((() => {
      const b = document.querySelector('[data-optic="bottom-block"]').getBoundingClientRect();
      const mid = (b.top + b.bottom) / 2;
      const points = { left: [b.left / 2, mid], right: [(b.right + innerWidth) / 2, mid], foot: [innerWidth / 2, (b.bottom + innerHeight) / 2], gap: [innerWidth / 2, b.top - 4] };
      return Object.fromEntries(Object.entries(points).map(([name, [x, y]]) => {
        const el = document.elementFromPoint(x, y);
        return [name, !!el && el.hasAttribute('data-tauri-drag-region')];
      }));
    })())`;
    expect(JSON.parse(await evaluate(probe))).toEqual({ left: true, right: true, foot: true, gap: true });
    await ctlOk("click", "[data-player-tab=search]");
    expect(await until(async () => !(await dom()).includes("data-search-input"))).toBe(true);
  }, TEST_LIMIT);

  test("from_nothing_playing_a_slow_song_without_lyrics_never_moves_the_window", async () => {
    // The lookup outlasts the mini-player's debounce (1.5 s against 600 ms): while the lyrics resolve the
    // window keeps its size, and the outcome (no lyrics) takes it once to that screen's own size.
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    await ctlOk("fake", "--clear");
    expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    expect(await surfaceIs("idle")).toBe(true);
    await quiet();
    const mark = Number(await evaluate("Math.round(performance.now())"));
    const asked = Date.now();
    await play("slow song without lyrics", 0, "not-found");
    console.log(`MEASURE slow lookup ${process.platform}: not-found ${Date.now() - asked} ms after the track`);
    expect(await surfaceIs("nolyrics")).toBe(true);
    await Bun.sleep(QUIET_MS);
    const moved = between(await resizes(evaluate), mark);
    console.log(`MEASURE slow no lyrics ${process.platform}: ${JSON.stringify(moved)} window ${JSON.stringify(await windowSize())}`);
    expect(moved.every(([, width, height]) => width === COMPACT_SIZES.nolyrics.width && height === COMPACT_SIZES.nolyrics.height)).toBe(true);
    expect(await windowIs(COMPACT_SIZES.nolyrics)).toBe(true);
    // Lyrics again: the size from before the mini-player, once.
    await play("the cure", 60_000);
    expect(await windowIs(COLUMN)).toBe(true);
  }, TEST_LIMIT);

  test("transport_buttons_drive_the_player", async () => {
    await play("the cure", 60_000);
    expect(await playing()).toBe(true);
    await ctlOk("click", "[data-action=playPause]");
    expect(await until(async () => (await playing()) === false)).toBe(true);
    await ctlOk("click", "[data-action=playPause]");
    expect(await until(async () => (await playing()) === true)).toBe(true);
  }, TEST_LIMIT);

  test("a_click_the_page_answers_late_still_drives_the_player", async () => {
    await play("the cure", 60_000);
    expect(await playing()).toBe(true);
    const page = pageProcess();
    expect(page).not.toBeNull();
    // The page stops for longer than the control endpoint once waited for it, as a page starved
    // of CPU on a loaded machine does; it runs the click when it resumes.
    process.kill(page!, "SIGSTOP");
    const click = ctl("click", "[data-action=playPause]");
    try {
      await Bun.sleep(3_000);
    } finally {
      process.kill(page!, "SIGCONT");
    }
    expect((await click).code).toBe(0);
    expect(await until(async () => (await playing()) === false)).toBe(true);
  }, TEST_LIMIT);

  test("active_line_follows_the_clock", async () => {
    await play("the cure", 15_000);
    let first: string | null = null;
    expect(await until(async () => (first = await activeLine()) !== null)).toBe(true);
    expect(await until(async () => {
      const now = await activeLine();
      return now !== null && now !== first;
    })).toBe(true);
  }, TEST_LIMIT);

  test("a_width_only_resize_keeps_the_current_line_at_its_anchor", async () => {
    // At a fixed height the column's type stays at its 40 px cap from about 507 px wide, and its text
    // grows up to 12 em (530), so a drag of the width rewraps the lines while the font, the height and the current line stay: the follow (and
    // the lines the edges hide) must still run again, or the current line rests where the old wrap put
    // it. Paused, so no new line re-runs the follow for it.
    await ctlOk("fake", "--title", "wrap song", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "60000", "--paused");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    expect(await windowAt({ width: 508, height: 600 })).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    let before: Scroller | null = null;
    // Laid out for this window, not for the one before it: from 530 px on the text is as wide as it gets.
    expect(await until(async () => (before = await scroller()) !== null && before.width <= 508 && offAnchor(before) <= 2)).toBe(true);
    expect(await windowAt({ width: 636, height: 600 })).toBe(true);
    let after: Scroller | null = null;
    expect(await until(async () => (after = await scroller()) !== null && after.width > before!.width)).toBe(true);
    // The follow lands on the next tick, and the line the edge hides fades: give them the quiet time, then read.
    await until(async () => offAnchor((after = (await scroller())!)) <= 2 && hardCuts(after!.lines).length === 0, QUIET_MS);
    console.log(`MEASURE width-only resize ${process.platform}: ${JSON.stringify({ before: { ...before!, lines: undefined }, after: { ...after!, lines: undefined } })}`);
    // The resize moved the current line in its scroller (the lines above it rewrapped): else this proves nothing.
    expect(Math.abs(after!.offsetTop - before!.offsetTop)).toBeGreaterThan(2);
    expect(after!.height).toBe(before!.height);
    expect(offAnchor(after!)).toBeLessThanOrEqual(2);
    expect(hardCuts(after!.lines)).toEqual([]);
  }, TEST_LIMIT);

  test("plain lyrics whose sync found no audio say plainly they have no timing", async () => {
    // LINEA_SYNC_OFFLINE=1 and no audio given: the sync ends `unavailable`, deterministically.
    await play("plain song", 15_000);
    expect(await windowAt({ width: 380, height: 600 })).toBe(true);
    expect(await until(async () => (await state()).lyrics.sync?.status === "unavailable")).toBe(true);
    const shown = await state();
    expect(shown.lyrics.document?.synced).toBe(false);
    const pill = async () => JSON.parse((await evaluate(PILL_TEXT)) || "null") as string | null;
    expect(await until(async () => {
      const text = await pill();
      return text === STRINGS.en.unsynced || text === STRINGS["pt-BR"].unsynced;
    })).toBe(true);
    // The pill takes a band at the top of the lyrics: their scroller, which clips the lines, starts
    // below it, so no line is ever under it, in one column and in two.
    for (const size of ["380x600", "820x560"]) {
      await ctlOk("window", "--size", size);
      const [w, h] = size.split("x").map(Number);
      expect(await until(async () => {
        const now = await windowSize();
        return now.width === w && now.height === h;
      })).toBe(true);
      await Bun.sleep(300);
      const shown = JSON.parse(await evaluate(PILL_PROBE)) as Pill;
      console.log(`MEASURE pill ${process.platform} ${size}: ${JSON.stringify(shown)}`);
      expect(clear(shown)).toBe(true);
    }
  }, TEST_LIMIT);

  test("plain lyrics of a player that never reports a duration say they have no timing", async () => {
    // A duration of 0 is a player that has not read it: no sync session can start (no upload is
    // the equivalent without one), and after the hub's wait (`DURATION_WAIT_MS`, 5 s) the sync is
    // unavailable, so the grey lines say why.
    await ctl("fake", "--title", "plain song no duration", "--artist", "Olivia Rodrigo", "--duration", "0", "--position", "15000");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    expect(await windowAt({ width: 380, height: 600 })).toBe(true);
    expect((await state()).lyrics.document?.synced).toBe(false);
    let sync: unknown = null;
    const said = await until(async () => {
      sync = (await state()).lyrics.sync;
      const s = sync as { status?: string; reason?: string } | null;
      return s?.status === "unavailable" && s.reason === "no-duration";
    }, 15_000);
    console.log(`MEASURE no-duration ${process.platform}: ${JSON.stringify(sync)}`);
    expect(said).toBe(true);
    const pill = async () => JSON.parse((await evaluate(PILL_TEXT)) || "null") as string | null;
    expect(await until(async () => {
      const text = await pill();
      return text === STRINGS.en.unsynced || text === STRINGS["pt-BR"].unsynced;
    })).toBe(true);
  }, TEST_LIMIT);

  test("timed lyrics whose sync ended show its word as a cue, then the lyrics alone", async () => {
    // The same rule as the YouTube mode (`syncPill`, App's `cuedSyncPill`): with no audio
    // (LINEA_SYNC_OFFLINE=1) the sync of timed lyrics ends `unavailable`, and the pill says the
    // timing was not adjusted for 4 s, as the old "approximate timing" pill did; then it goes,
    // the lines are drawn over its band, and none moves when the pill comes or goes: the clock is stopped here.
    // Asked before the track too, so the cue is laid out at this size from its first frame when the
    // window is free; after it, for a run alone, which opens on the fixed mini-player of nothing playing.
    await ctl("window", "--size", "820x560");
    const source = [STRINGS.en.syncUnavailable, STRINGS["pt-BR"].syncUnavailable];
    // How long the cue is there, as the page has it: asked from outside, it would be how soon a busy machine asks. By its
    // words: the last track's own pill is still there as this begins.
    await evaluate(`(() => { const cue = (window.__cue = {}); new MutationObserver(() => { const on = ${JSON.stringify(source)}.includes(document.querySelector("[data-sync-status]")?.textContent.trim()); if (on) cue.from ??= performance.now(); else if (cue.from !== undefined) cue.to ??= performance.now(); }).observe(document.body, { subtree: true, childList: true }); return "on"; })()`);
    await ctlOk("fake", "--title", "the cure", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "60000", "--paused");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    expect(await windowAt({ width: 820, height: 560 })).toBe(true);
    // Its own word: the sync that runs until then says "Syncing", for as long as it takes to end.
    let seen: Pill | null = null;
    expect(await until(async () => {
      const now = JSON.parse(await evaluate(PILL_PROBE)) as Pill | null;
      if (now !== null && now.text !== null && source.includes(now.text)) seen = now;
      return seen !== null;
    }, 15_000)).toBe(true);
    console.log(`MEASURE cue ${process.platform}: ${JSON.stringify(seen)}`);
    expect(clear(seen!)).toBe(true);
    let gone: Pill | null = null;
    expect(await until(async () => {
      const now = JSON.parse(await evaluate(PILL_PROBE)) as Pill;
      if (now.text === null) gone = now;
      else seen = now;
      return gone !== null;
    }, 15_000)).toBe(true);
    const shownMs = Number(await evaluate("String(window.__cue.to - window.__cue.from)"));
    // A move of the lines would have ended by now.
    await Bun.sleep(1_000);
    const after = JSON.parse(await evaluate(PILL_PROBE)) as Pill;
    console.log(`MEASURE cue ${process.platform}: gone after ${shownMs} ms, ${JSON.stringify([seen, gone, after])}`);
    expect(shownMs).toBeGreaterThanOrEqual(2_500);
    expect([seen!.scrollerTop, gone!.scrollerTop, after.scrollerTop]).toEqual([SYNC_PILL_BAND, 0, 0]);
    expect(seen!.linesTop).toBeLessThan(0);
    expect([gone!.linesTop, after.linesTop]).toEqual([seen!.linesTop, seen!.linesTop]);
  }, TEST_LIMIT);

  test("lyrics_with_no_timing_stay_where_they_are_read_until_another_song", async () => {
    await play("plain song", 15_000);
    expect(await windowAt({ width: 600, height: 400 })).toBe(true);
    /** The line at the top of the lyrics, how far into it, and the scroll. */
    const top = async () =>
      JSON.parse(await evaluate(`JSON.stringify((() => { const s = document.querySelector("[data-lyrics-scroller]"); if (!s) return null; const from = s.getBoundingClientRect().top + ${SYNC_PILL_BAND}; const line = [...s.querySelectorAll("[data-line]")].find((l) => l.getBoundingClientRect().bottom > from); const r = line.getBoundingClientRect(); return { text: line.textContent.trim(), into: (from - r.top) / r.height, scroll: s.scrollTop }; })())`)) as { text: string; into: number; scroll: number } | null;
    // A resize still on its way would come in one frame with the scroll, before the page hears of it.
    await quiet();
    expect(await until(async () => (await top())?.scroll === 0)).toBe(true);
    await evaluate("(() => { const s = document.querySelector('[data-lyrics-scroller]'); const line = s.querySelectorAll('[data-line]')[4]; s.addEventListener('scroll', () => (window.scrollHeard = true), { once: true }); s.scrollTop = line.offsetTop - 30; return ''; })()");
    expect(await until(async () => (await evaluate("String(window.scrollHeard === true)")) === "true")).toBe(true);
    const read = (await top())!;
    expect(read.scroll).toBeGreaterThan(100);
    const still = async (where: string) => {
      let now: Awaited<ReturnType<typeof top>> = null;
      const same = await until(async () => (now = await top()) !== null && now.text === read.text && Math.abs(now.into - read.into) < 0.15, 5_000);
      expect([where, same, now]).toEqual([where, true, now]);
      // And nothing takes it away a moment after.
      await Bun.sleep(QUIET_MS);
      expect([where, (await top())!.text]).toEqual([where, read.text]);
    };
    for (const size of [{ width: 520, height: 420 }, { width: 820, height: 450 }]) {
      expect(await windowAt(size)).toBe(true);
      await still(JSON.stringify(size));
    }
    // The queue takes the lyrics' place, and the bar has none: they come back where they were.
    await ctlOk("click", "[data-player-tab=queue]");
    expect(await until(async () => (await top()) === null)).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]");
    await still("after the queue");
    await play("plain song no duration", 15_000);
    expect(await until(async () => { const now = await top(); return now !== null && now.text.startsWith("plain song no duration") && now.scroll === 0; }, 5_000)).toBe(true);
  }, TEST_LIMIT);

  test("another_songs_lyrics_follow_it_though_the_last_ones_were_scrolled_by_hand", async () => {
    // Known by then, its lyrics come with the song and take the place of the ones there, with nothing between them.
    await play("wrap song", 100_000);
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    await evaluate("(() => { const s = document.querySelector('[data-lyrics-scroller]'); s.dispatchEvent(new WheelEvent('wheel')); s.scrollTop = 0; return ''; })()");
    const scrolledAt = Date.now();
    await play("wrap song", 100_000);
    expect(await until(async () => { const now = await scroller(); return now !== null && now.scrollTop > 0 && offAnchor(now) <= 2; }, 3_500 - (Date.now() - scrolledAt))).toBe(true);
  }, TEST_LIMIT);

  test("the_keyboard_goes_from_line_to_line_and_to_its_time", async () => {
    await ctlOk("fake", "--title", "the cure", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "60000", "--paused");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    expect(await windowAt(COLUMN)).toBe(true);
    const stops = () => evaluate("JSON.stringify([...document.querySelectorAll('[data-lyrics-scroller] [tabindex=\"0\"]')].map((l) => l.dataset.line))");
    // Tab stops once in the lyrics, at the line that plays (which is told a moment after the lyrics are there).
    expect(await until(async () => (await stops()) === (await evaluate("JSON.stringify([document.querySelector('[data-line][data-active=true]')?.dataset.line])")), 5_000)).toBe(true);
    await evaluate("(document.querySelector('[data-line][data-active=true]').focus(), '')");
    const press = (key: string) => evaluate(`(document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: '${key}', bubbles: true, cancelable: true })), '')`);
    /** The line with the focus: how far it is from the one that plays, and that all of it is drawn in the lyrics. */
    const focused = async () => JSON.parse(await evaluate("JSON.stringify((() => { const lines = [...document.querySelectorAll('[data-line]')]; const line = document.activeElement; const [r, s] = [line.getBoundingClientRect(), document.querySelector('[data-lyrics-scroller]').getBoundingClientRect()]; return [lines.indexOf(line) - lines.findIndex((l) => l.dataset.active === 'true'), getComputedStyle(line).visibility === 'visible' && r.top >= s.top && r.bottom <= s.bottom]; })())")) as [number, boolean];
    for (const [key, at] of [["ArrowDown", 1], ["ArrowDown", 2], ["ArrowDown", 3], ["ArrowDown", 4], ["ArrowDown", 5], ["ArrowUp", 4]] as const) {
      await press(key);
      expect(await until(async () => JSON.stringify(await focused()) === JSON.stringify([at, true]), 5_000)).toBe(true);
    }
    expect(JSON.parse(await stops())).toHaveLength(1);
    const line = await evaluate("document.activeElement.dataset.line");
    await press("Enter");
    expect(await until(async () => (await evaluate("document.querySelector('[data-line][data-active=true]').dataset.line")) === line, 10_000)).toBe(true);
    // Lyrics with no timing have no line to stop at: the list itself, for the keys to scroll it.
    await play("plain song", 15_000);
    expect(await until(async () => (await evaluate("(() => { const s = document.querySelector('[data-lyrics-scroller]'); return String(s?.tabIndex === 0 && !!s.getAttribute('aria-label') && s.querySelectorAll('[tabindex]').length === 0); })()")) === "true", 5_000)).toBe(true);
  }, TEST_LIMIT);

  test("the_interludes_dots_take_the_song_there", async () => {
    await ctlOk("fake", "--title", "interlude song", "--artist", "Olivia Rodrigo", "--duration", "214000", "--position", "46000", "--paused");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    expect(await windowAt(COLUMN)).toBe(true);
    const active = () => evaluate("(() => { const l = document.querySelector('[data-line][data-active=true]'); return l === null ? 'none' : l.querySelector('.instr') ? 'dots' : l.textContent.trim(); })()");
    expect(await until(async () => (await active()).startsWith("interlude song line"), 5_000)).toBe(true);
    // The whole of it takes the click: nothing in it drags the window instead.
    expect(await evaluate("(() => { const dots = [...document.querySelectorAll('[data-line] .instr')].at(-1); const line = dots.closest('[data-line]'); const drags = [line, ...line.querySelectorAll('*')].filter((el) => el.hasAttribute('data-tauri-drag-region') && el.getAttribute('data-tauri-drag-region') !== 'false').length; dots.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })); return line.getAttribute('role') + ' ' + drags; })()")).toBe("button 0");
    expect(await until(async () => (await active()) === "dots", 10_000)).toBe(true);
  }, TEST_LIMIT);

  test("a_bar_asked_for_as_a_song_with_no_lyrics_comes_stays_a_bar", async () => {
    await play("the cure", 60_000);
    expect(await windowAt(COLUMN)).toBe(true);
    // The window is slow to answer: two forms wait their turn, and the mini-player's comes behind them.
    await ctlOk("hold", "--before");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => ((await ctl("hold")).output as { resizeHeld: boolean }).resizeHeld)).toBe(true);
    await ctlOk("click", "[data-action=dock]");
    await play("zzqx linea sem letra", 0, "not-found");
    await Bun.sleep(QUIET_MS); // past the mini-player's debounce (600 ms)
    await ctlOk("hold", "--end");
    const bar = async () => { const { height } = await windowSize(); return height === 70 && (await surfaceNow()) === "bar"; };
    expect(await until(bar, 10_000)).toBe(true);
    await Bun.sleep(2 * QUIET_MS);
    expect(await bar()).toBe(true);
    // Nor does it keep the bar from opening again, on the song's own form.
    await ctlOk("click", "[data-action=expand]");
    expect(await windowIs(COMPACT_SIZES.nolyrics)).toBe(true);
    await play("the cure", 60_000);
    expect(await windowIs({ width: 820, height: 560 })).toBe(true); // two columns, the last one asked for
  }, TEST_LIMIT);

  test("the_bottom_block_and_the_bar_are_always_shown", async () => {
    // The owner's rule (2026-12-16): the transport, the title and the bar never wait for the pointer.
    // No mouse event at all here: each is laid out and fully opaque at rest.
    await play("the cure", 60_000);
    expect(await windowAt({ width: 380, height: 600 })).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    // Shown means: the opacity multiplied up every ancestor is 1 (a fade on a parent, the old hover
    // and idle look, would hide it all the same), not `visibility: hidden`, and inside the window.
    type Shown = { height: number; opacity: number; visibility: string; inside: boolean };
    const shown = async () =>
      JSON.parse(
        await evaluate(
          "JSON.stringify(['[data-action=playPause]', '.ptc > [data-contrast=meta]', '[data-action=hideWindow]'].map((s) => { const e = document.querySelector(s); if (!e) return null; const r = e.getBoundingClientRect(); let opacity = 1; for (let a = e; a; a = a.parentElement) opacity *= +getComputedStyle(a).opacity; return { height: r.height, opacity, visibility: getComputedStyle(e).visibility, inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight }; }))",
        ),
      ) as (Shown | null)[];
    let seen: (Shown | null)[] = [];
    expect(await until(async () => {
      seen = await shown();
      return seen.every((e) => e !== null && e.height > 0 && e.opacity === 1 && e.visibility !== "hidden" && e.inside);
    })).toBe(true);
    console.log(`MEASURE always shown ${process.platform}: ${JSON.stringify(seen)}`);
  }, TEST_LIMIT);
});
