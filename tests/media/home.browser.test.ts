// The Home, whole in every window: the real app with the gallery's shelves, in a real browser with no window. Nothing it
// shows is cut, across or down, wherever it comes to rest; and a wheel, small steps as a trackpad's, the keys and the arrows all end on whole
// shelves and whole covers. Linux, as `forms.browser.test.ts`, or wherever `CHROME` names one.
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { build } from "vite";
import { footOf, gridOf, HOME, spanOf } from "../../src/home/home";
import { textRows } from "../../src/lib/textRows";
import { type Browser, launchChrome } from "./cdp";

const HAS_CHROME = process.env.CHROME !== undefined || (process.platform === "linux" && Bun.which("google-chrome") !== null);
const ROOT = join(import.meta.dir, "../..");
/** Pictures of every size, for a person to look at. */
const SHOTS = process.env.LINEA_HOME_SHOTS;
setDefaultTimeout(120_000);

const WIDTHS = [360, 420, 600, 712, 1000, 1400];
/** The least a window may be, and the ones people have. */
const HEIGHTS = [320, 400, 470, 520, 600, 700, 900];

/**
 * What is wrong with the Home at each place it rests at, from the first shelf to the last. `cut`: text that ends in "…",
 * or is under something; `names`: a name that is none of the card's; `half`: text or covers the edges cross.
 */
const READ = `(() => {
  const textRows = ${textRows};
  const home = document.querySelector("[data-home=shelves]");
  const [cut, names, half] = [[], [], []];
  const wide = (el) => el.scrollWidth > el.clientWidth;
  const tall = (el) => el.scrollHeight > el.clientHeight + parseFloat(getComputedStyle(el).lineHeight) / 2;
  for (const el of document.querySelectorAll("[data-home] h2, .card__title, .card__detail > *, [data-home-song] .words > b, [data-home-song] .words > span > *"))
    if (wide(el) || tall(el)) cut.push(el.textContent);
  for (const field of document.querySelectorAll("[data-home-search]")) {
    const pen = document.createElement("canvas").getContext("2d");
    pen.font = getComputedStyle(field).font;
    if (field.offsetParent && pen.measureText(field.placeholder).width > field.clientWidth - 8) cut.push(field.placeholder);
  }
  const split = (text) => text.split(/ • |\\s*[,，、،]\\s*/).filter(Boolean);
  for (const card of document.querySelectorAll(".card")) {
    const detail = card.querySelector(".card__detail");
    if (!detail) continue;
    const all = split(card.title.slice(card.title.indexOf(" · ") + 3));
    const lines = detail.innerText.split("\\n").flatMap(split);
    if (lines.length === 0 || lines.some((name) => !all.some((one) => one === name || one.startsWith(name + " e ")))) names.push(detail.innerText);
  }
  const box = home.getBoundingClientRect();
  const song = document.querySelector("[data-home-song]")?.getBoundingClientRect();
  if (song && song.top < box.bottom - 0.5) half.push("the song's bar is over the shelves");
  const said = document.querySelector("[data-home-said]");
  if (said) {
    const r = said.getBoundingClientRect();
    if (r.top < box.bottom - 0.5) half.push("what is said is over the shelves");
    if (r.bottom > (song ? song.top : innerHeight) + 0.5 || r.left < 0 || r.right > innerWidth) half.push("what is said is under an edge");
    for (const el of said.children) if (wide(el) || el.scrollHeight > el.clientHeight + 1 || el.getBoundingClientRect().bottom > r.bottom || el.getBoundingClientRect().right > r.right) cut.push(el.textContent);
  }
  const [top, bottom, left, right] = [box.top + 3, box.bottom - 4, box.left + ${HOME.sideX}, box.right - ${HOME.sideX}];
  const pitch = home.querySelector(".row").getBoundingClientRect().height;
  let places = 0;
  for (let at = 0; ; at += pitch) {
    home.scrollTo({ top: at, behavior: "instant" });
    places += 1;
    for (const el of home.querySelectorAll("h2, .card__title, .card__detail"))
      // The lines past the last one it has are not drawn.
      for (const row of textRows(el)) if (row.top < el.getBoundingClientRect().bottom - 2 && row.bottom > top && row.top < bottom && (row.top < top - 0.5 || row.bottom > bottom + 0.5)) half.push(at + ": " + el.textContent);
    for (const cover of home.querySelectorAll(".card__cover")) {
      const r = cover.getBoundingClientRect();
      if (r.bottom <= top || r.top >= bottom) continue;
      if (r.top < top || r.bottom > bottom) half.push(at + ": a cover, down");
      if (r.right > left + 0.5 && r.left < right - 0.5 && (r.left < left - 0.5 || r.right > right + 0.5)) half.push(at + ": a cover, across");
    }
    if (home.scrollTop + home.clientHeight >= home.scrollHeight - 1) break;
  }
  home.scrollTo({ top: 0, behavior: "instant" });
  return { cut: [...new Set(cut)], names: [...new Set(names)], half: [...new Set(half)], places, covers: home.querySelectorAll(".card__cover").length };
})()`;
interface Read {
  cut: string[];
  names: string[];
  half: string[];
  places: number;
  covers: number;
}

describe.skipIf(!HAS_CHROME)("the Home, whole, in a real browser", () => {
  const dist = mkdtempSync(join(tmpdir(), "linea-home-"));
  let server: ReturnType<typeof Bun.serve>;
  let browser: Browser;
  beforeAll(async () => {
    await build({ configFile: join(ROOT, "vite.config.ts"), logLevel: "error", root: ROOT, build: { outDir: dist, emptyOutDir: true, sourcemap: false } });
    server = Bun.serve({
      port: 0,
      async fetch(request) {
        const path = new URL(request.url).pathname;
        const file = Bun.file(path.startsWith("/fixture-covers/") ? join(ROOT, "tests/fixtures/covers", basename(path)) : join(dist, path === "/" ? "index.html" : path));
        return (await file.exists()) ? new Response(file) : new Response("not found", { status: 404 });
      },
    });
    browser = await launchChrome("about:blank", { headless: true, args: ["--hide-scrollbars"] });
  });
  afterAll(async () => {
    await browser?.close();
    server?.stop(true);
    rmSync(dist, { recursive: true, force: true });
  });

  /** What is under the shelves of a fixture. */
  const footIn = (fixture: string) => footOf(fixture.includes("-song"), /-(update|update-ready|list-failed|still-in)$/.test(fixture));
  const frame = () => browser.evaluate("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))");
  const resize = (width: number, height: number) => browser.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
  /** The Home as it is in a window of this size, once it has it. */
  async function readAt(width: number, height: number, fixture: string): Promise<Read> {
    await resize(width, height);
    const { pitch, side } = gridOf({ width, height }, footIn(fixture));
    const there = `document.querySelector("[data-home] .row").offsetHeight === ${pitch} && document.querySelector(".card__cover").offsetWidth === ${side}`;
    for (let tries = 0; tries < 100 && !(await browser.evaluate(there)); tries += 1) await frame();
    expect(await browser.evaluate(there)).toBe(true);
    await frame();
    return (await browser.evaluate<Read>(READ))!;
  }
  async function open(fixture: string, language = "pt-BR") {
    await browser.send("Emulation.setUserAgentOverride", { userAgent: "Linea's tests", acceptLanguage: language });
    await browser.send("Page.navigate", { url: `http://127.0.0.1:${server.port}/?fixture=${fixture}&tone=dark` });
    for (let tries = 0; tries < 200 && !(await browser.evaluate(`navigator.language === ${JSON.stringify(language)} && location.search.includes("fixture=${fixture}&") && !!document.querySelector("${fixture === "home-loading" ? "[data-home=loading] .ghost" : "[data-home=shelves] .card"}")`)); tries += 1) await Bun.sleep(25);
    await browser.evaluate("document.fonts.ready.then(() => true)");
    await frame();
  }

  for (const language of ["pt-BR", "en-US"]) {
    // Whatever is said has the same room: a new version in every window, and the others in the narrowest, where their words are longest.
    for (const [fixture, narrow] of ["", "-update", "-update-ready", "-list-failed", "-still-in"].flatMap((said) => ["home-full", "home-full-song"].map((home) => [home + said, /ready|failed|still/.test(said)] as const))) {
      test(`${fixture} in ${language}: nothing is cut in any window`, async () => {
        await open(fixture, language);
        const wrong: [string, Read][] = [];
        for (const width of narrow ? [360, 420] : WIDTHS) {
          for (const height of HEIGHTS) {
            const read = await readAt(width, height, fixture);
            expect(read.covers).toBeGreaterThan(40);
            if (read.cut.length + read.names.length + read.half.length > 0) wrong.push([`${width}x${height}`, read]);
            if (SHOTS) {
              mkdirSync(SHOTS, { recursive: true });
              writeFileSync(join(SHOTS, `${fixture}-${language}-${width}x${height}.png`), await browser.picture());
            }
          }
        }
        expect(wrong).toEqual([]);
      });
    }
  }

  /** What no card has room for: over three lines of a title, or two of one name. */
  const TOO_LONG = ["Saboteurs, um título comprido demais para caber", "Supercalifragilisticexpialidocious", "Orquestra Sinfônica do Estado de São Paulo", "群青日和と長い長い曲の名前"];
  for (const fixture of ["home-words", "home-words-song"]) {
    test(`${fixture}: long words, Chinese, Japanese, Korean and Arabic are whole, but the ones no card has room for`, async () => {
      await open(fixture);
      const wrong: [string, Read][] = [];
      for (const width of WIDTHS) {
        for (const height of HEIGHTS) {
          const read = await readAt(width, height, fixture);
          if (gridOf({ width, height }, footIn(fixture)).side < 160) read.cut = read.cut.filter((text) => !TOO_LONG.includes(text));
          if (read.cut.length + read.names.length + read.half.length > 0) wrong.push([`${width}x${height}`, read]);
        }
      }
      expect(wrong).toEqual([]);
    });
  }

  const downOf = () => browser.evaluate<number>("document.querySelector('[data-home]').scrollTop");
  const acrossOf = () => browser.evaluate<number>("document.querySelector('[data-home] .shelf').scrollLeft");
  /** Where it is once nothing has moved for a while. */
  async function rested(where: () => Promise<number | null>): Promise<number> {
    let [last, since] = [await where(), Date.now()];
    while (Date.now() - since < 600) {
      await Bun.sleep(25);
      const now = await where();
      if (now !== last) [last, since] = [now, Date.now()];
    }
    return last!;
  }
  const wheel = (deltaX: number, deltaY: number) => browser.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: 300, y: 200, deltaX, deltaY });

  test("the_wheel_rests_on_whole_shelves_and_the_same_one_is_there_in_another_window", async () => {
    await resize(712, 470);
    await open("home-full");
    const { pitch } = gridOf({ width: 712, height: 470 });
    expect(await rested(downOf)).toBe(0);
    await wheel(0, 53);
    expect(await rested(downOf)).toBeCloseTo(pitch, 0); // a notch is a shelf, and is not taken back
    for (let n = 0; n < 12; n += 1) await wheel(0, 25);
    const far = (await rested(downOf)) / pitch;
    expect(far).toBeGreaterThan(1.5); // a long one, wherever it ends
    expect(far).toBeCloseTo(Math.round(far), 1);
    await wheel(0, -30);
    const at = (await rested(downOf)) / pitch;
    expect(at).toBeCloseTo(Math.round(at), 1);
    await resize(712, 600);
    expect((await rested(downOf)) / gridOf({ width: 712, height: 600 }).pitch).toBeCloseTo(at, 1);
    await wheel(0, 9_000);
    const last = (await rested(downOf)) / gridOf({ width: 712, height: 600 }).pitch;
    expect(last).toBeCloseTo(Math.round(last), 1);
  });

  test("what_is_said_gives_its_room_back_and_the_shelf_on_the_screen_stays", async () => {
    const [plain, less] = [gridOf({ width: 712, height: 600 }, footOf(true, false)), gridOf({ width: 712, height: 600 }, footOf(true, true))];
    expect(plain.pitch).not.toBe(less.pitch);
    await resize(712, 600);
    await open("home-full-song-list-failed");
    const pitchNow = () => browser.evaluate<number>("document.querySelector('[data-home] .row').offsetHeight");
    expect(await pitchNow()).toBe(less.pitch);
    await wheel(0, 53);
    expect(await rested(downOf)).toBeCloseTo(less.pitch, 0);
    await browser.evaluate("document.querySelector('[data-action=retryList]').click()");
    await frame();
    expect(await browser.evaluate("document.querySelector('[data-home-said]') === null")).toBe(true);
    expect(await pitchNow()).toBe(plain.pitch);
    expect(await rested(downOf)).toBeCloseTo(plain.pitch, 0);
    expect((await browser.evaluate<Read>(READ))!.half).toEqual([]);
  });

  test("the_shelves_are_in_one_order_with_what_is_said_and_without_it", async () => {
    await resize(712, 470);
    await open("home-short-list-failed");
    // Short shelves in a row of six, that fill one of three.
    expect([footOf(false, false), footOf(false, true)].map((foot) => gridOf({ width: 712, height: 470 }, foot).covers)).toEqual([6, 3]);
    const order = () => browser.evaluate<string>("JSON.stringify([...document.querySelectorAll('[data-home] h2')].map((h) => h.textContent))");
    const said = await order();
    await browser.evaluate("document.querySelector('[data-action=retryList]').click()");
    await frame();
    expect(await browser.evaluate("document.querySelector('[data-home-said]') === null")).toBe(true);
    expect(await order()).toBe(said);
  });

  test("the_queue_over_the_shelves_leaves_them_where_they_were_under_what_is_said", async () => {
    await resize(712, 470);
    await open("home-full-song-update");
    const { covers, side, gap } = gridOf({ width: 712, height: 470 }, footOf(true, true));
    // At the ends, which more covers and shelves in the window would bring nearer.
    await browser.evaluate("document.querySelector('[data-home]').scrollTo({ top: 1e6, behavior: 'instant' })");
    await browser.evaluate("document.querySelector('[data-home] .shelf').scrollTo({ left: 1e6, behavior: 'instant' })");
    const were = [await rested(downOf), await rested(acrossOf)];
    expect(were[1]).toBeCloseTo((10 - covers) * (side + gap), 0);
    const queue = () => browser.evaluate("document.querySelector('[data-player-tab=queue]').click()");
    await queue();
    await frame();
    expect(await browser.evaluate("!!document.querySelector('[data-regular-panel]') && !document.querySelector('[data-home-said]')")).toBe(true);
    await queue();
    await frame();
    expect(await browser.evaluate("!document.querySelector('[data-regular-panel]') && !!document.querySelector('[data-home-said]')")).toBe(true);
    expect([await rested(downOf), await rested(acrossOf)]).toEqual(were);
  });

  test("small_steps_with_a_pause_are_not_carried_off_and_end_on_a_whole_shelf", async () => {
    await resize(712, 470);
    await open("home-full");
    const { pitch } = gridOf({ width: 712, height: 470 });
    const steps = async () => {
      for (let n = 0; n < 6; n += 1) {
        await wheel(0, 8);
        await Bun.sleep(16);
      }
    };
    await steps();
    await Bun.sleep(200); // the fingers rest on it
    expect(await downOf()).toBeLessThanOrEqual(48);
    await steps();
    expect(await rested(downOf)).toBeCloseTo(pitch, 0);
  });

  // The ghosts of a Home on its way are where what comes is: nothing moves as it does.
  test("what_loads_takes_the_place_of_its_ghosts", async () => {
    const boxes = (cover: string, line: string) => `(() => {
      const box = (el) => { const r = el.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round); };
      return [...document.querySelectorAll("[data-home] section")].slice(0, 2).map((row) => ({
        covers: [...row.querySelectorAll(${JSON.stringify(cover)})].slice(0, 2).map(box),
        lines: [...row.querySelectorAll(${JSON.stringify(line)})].slice(0, 1).map((el) => box(el).slice(0, 2)),
        head: box(row.querySelector("header")),
      }));
    })()`;
    for (const [width, height] of [[360, 320], [420, 600], [712, 470], [1000, 700], [1400, 900]] as const) {
      await resize(width, height);
      await open("home-loading");
      const ghosts = await browser.evaluate<unknown[]>(boxes(".ghost--cover", ".ghost__line"));
      const stops = await browser.evaluate(`[...document.querySelectorAll("[data-home=loading], [data-home=loading] *")].filter((el) => el.tabIndex >= 0 || (el.scrollWidth > el.clientWidth && /auto|scroll/.test(getComputedStyle(el).overflowX))).length`);
      await open("home-full");
      await readAt(width, height, "home-full");
      const loaded = await browser.evaluate<unknown[]>(boxes(".card__cover", ".card__title"));
      expect(ghosts!.length).toBeGreaterThan(0);
      expect(loaded!.slice(0, ghosts!.length), `${width}x${height}`).toEqual(ghosts!);
      expect(stops, "Tab stops at a ghost").toBe(0);
    }
  });

  test("the_page_is_in_the_apps_language", async () => {
    for (const language of ["pt-BR", "en-US"]) {
      await open("home", language);
      expect(await browser.evaluate("document.documentElement.lang")).toBe(language === "pt-BR" ? "pt-BR" : "en");
    }
  });

  test("the_keys_go_past_the_edges_to_whole_shelves_and_covers", async () => {
    await resize(712, 470);
    await open("home-full");
    const grid = gridOf({ width: 712, height: 470 });
    const key = async (name: string) => {
      for (const type of ["keyDown", "keyUp"]) await browser.send("Input.dispatchKeyEvent", { type, key: name, code: name });
    };
    await browser.evaluate("document.querySelector('[data-at] button').focus()");
    for (let n = 0; n < grid.covers; n += 1) await key("ArrowRight");
    expect(await rested(acrossOf)).toBeCloseTo(grid.side + grid.gap, 0);
    for (let n = 0; n < grid.shelves; n += 1) await key("ArrowDown");
    expect(await rested(downOf)).toBeCloseTo(grid.pitch, 0);
    for (let n = 0; n < grid.shelves; n += 1) await key("ArrowUp");
    expect(await rested(downOf)).toBeCloseTo(0, 0);
  });

  test("a_shelf_rests_on_whole_covers_and_its_arrows_turn_a_page", async () => {
    await resize(712, 470);
    await open("home-full");
    const grid = gridOf({ width: 712, height: 470 });
    const step = grid.side + grid.gap;
    await wheel(40, 0);
    expect(await rested(acrossOf)).toBeCloseTo(step, 0);
    await wheel(-40, 0);
    expect(await rested(acrossOf)).toBeCloseTo(0, 0);
    const press = (name: "first" | "last") => browser.evaluate(`document.querySelector('[data-home] .turn:${name}-of-type').click()`);
    await press("last");
    expect(await rested(acrossOf)).toBeCloseTo((10 - grid.covers) * step, 0); // ten covers: the last page is whole too
    expect((await browser.evaluate<Read>(READ))!.half).toEqual([]);
    await press("first");
    expect(await rested(acrossOf)).toBeCloseTo(0, 0);
    expect(spanOf(grid, grid.covers)).toBeCloseTo(712 - 2 * HOME.sideX);
  });
});
