// How the app opens (spec 5.2): the first thing on screen is the right screen at its own size, and the window keeps
// that size. Each test starts its own app, already in the state it opens in, and notes the sizes of the window from
// its first moment on screen: from outside, one look after another, and from inside (`seenSizes`,
// `control/seen.rs`), where a size between two looks is noted too. Both must have exactly one.
//
// The lyrics come from a local fake of its own, and nothing plays a sound. Under the runners, which give it a screen:
//   LINEA_E2E=1 LINEA_E2E_OPENING=1 sh scripts/headless/run-linux.sh "bun test tests/e2e/opening.e2e.test.ts"
// On macOS and Windows, `bun scripts/run-app.ts bun test tests/e2e/opening.e2e.test.ts` (CI only: windows).
// Lines starting with `MEASURE` say how long each took from its start to the screen.
import { afterAll, afterEach, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { COMPACT_DEBOUNCE_MS, COMPACT_SIZES, STATE_TICK_MS } from "../../src/lib/autoCompact";
import { HOME_SIZE, SHEET } from "../../src/home/home";
import { DOCK_DEFAULT_HEIGHT } from "../../src/lib/dock";
import { PLAYER_DEFAULT_SIZE, besideHeight } from "../../src/player/layout";
import { STRINGS } from "../../src/lib/i18n";
import { DEMO_SIZES } from "../../src/onboarding/onboarding";
import { type FakeLyrics, startLrclibFake } from "../media/lrclib-fake";
import { startYtmusicFake } from "../media/ytmusic-fake";
import { SLOW_NO_LYRICS, THE_CURE } from "./lyrics-fake";
import { preferMotion } from "./line-step";
import { clipColumnSize, cornerAt, immersiveSizeOn, insets, placedOnScreen } from "./screen-place";

const chosen = process.env.LINEA_E2E === "1" && process.env.LINEA_E2E_OPENING === "1";
/** Away from the runner's own app, and one for each app: a port just let go may not be taken again at once. */
const FIRST_PORT = Number(process.env.LINEA_CONTROL_PORT ?? 17900) + 40;
const LYRICS_PORT = FIRST_PORT - 1;
const PAGE_PORT = FIRST_PORT - 2;
/** The size the window is made at (`tauri.conf.json`), where lyrics open and where the mini-player goes back to. */
const TALL = { width: 600, height: 600 };
/** From the first moment on screen: past the wait of a track change, the late step this is here to catch. */
const WATCHED_MS = COMPACT_DEBOUNCE_MS + 4 * STATE_TICK_MS;
/** `opening.rs`: when the window is shown though its page never said it was ready. */
const SHOW_WITHIN_MS = 10_000;
const HANG = 60_000;

type Size = { width: number; height: number };
type Window = Size & { visible: boolean; seenSizes?: [number, number, number][] };

const track = ({ title, artist, durationMs }: FakeLyrics, playing: boolean) => JSON.stringify({ title, artist, durationMs, positionMs: 15_000, playing });
const near = (a: Size, b: Size) => Math.abs(a.width - b.width) <= 1 && Math.abs(a.height - b.height) <= 1;
/** The sizes one after another, each once in a row. */
const steps = (sizes: Size[]) => sizes.filter((size, i) => i === 0 || !near(size, sizes[i - 1])).map(({ width, height }) => ({ width, height }));

let ports = FIRST_PORT;
const apps: { stop: () => Promise<void> }[] = [];

/** Starts an app that opens with `playing` (or, `paused`, left there with nobody at it), over the saved `settings`, YouTube `queue` and last `home`;
 *  or over what another one, closed, left in `config`. */
function start(options: { config?: string; playing?: FakeLyrics; paused?: boolean; settings?: object | null; queue?: object; home?: object; port?: number } = {}) {
  const port = options.port ?? ports++;
  const bin = process.env.APP ?? process.env.LINEA_APP_BIN ?? join(import.meta.dir, `../../target/debug/linea${process.platform === "win32" ? ".exe" : ""}`);
  const config = options.config ?? mkdtempSync(join(tmpdir(), "linea-opening-config-"));
  const cache = mkdtempSync(join(tmpdir(), "linea-opening-cache-"));
  // Its first opening was seen, unless the test says it was not; `null`, Linea never ran there.
  if (options.settings !== null && !options.config) writeFileSync(join(config, "settings.json"), JSON.stringify({ onboarded: true, ...options.settings }));
  if (options.queue) writeFileSync(join(config, "queue.json"), JSON.stringify(options.queue));
  if (options.home) writeFileSync(join(cache, "home.json"), JSON.stringify(options.home));
  const lyrics = `http://127.0.0.1:${LYRICS_PORT}`;
  const env: Record<string, string | undefined> = {
    ...process.env,
    LINEA_CONTROL_PORT: String(port),
    LINEA_CONFIG_DIR: config,
    LINEA_CACHE_DIR: cache,
    LINEA_SYNC_OFFLINE: "1",
    // The page that plays, a local fake as everything else.
    LINEA_YTMUSIC_URL: `http://127.0.0.1:${PAGE_PORT}`,
    LINEA_LRCLIB_URL: lyrics,
    LINEA_NETEASE_URL: lyrics,
    LINEA_ITUNES_URL: lyrics,
    LINEA_INNERTUBE_URL: lyrics,
  };
  if (options.playing) env.LINEA_FAKE_TRACK = track(options.playing, !options.paused);
  const from = Date.now();
  const app = Bun.spawn([bin], { env, stdin: "ignore", stdout: "ignore", stderr: "pipe" });
  const said = new Response(app.stderr).text();
  const ctl = (...argv: string[]) => run(argv, { port }).catch(() => ({ code: -1, output: null }));
  const look = async () => {
    const out = await ctl("window");
    return out.code === 0 ? (out.output as Window) : null;
  };
  /** The app's first answer, which comes before its page. */
  const answers = () => until(async () => (await look()) !== null);
  /** Every size seen from outside, from now until the window has been on screen for `WATCHED_MS`. */
  const watch = async (onScreen?: () => Promise<void>): Promise<{ sizes: Size[]; shownAfter: number }> => {
    const sizes: Size[] = [];
    let shown: number | null = null;
    while (shown === null ? Date.now() - from < HANG : Date.now() - shown < WATCHED_MS) {
      const now = await look();
      if (now?.visible) {
        sizes.push(now);
        if (shown === null) {
          shown = Date.now();
          await onScreen?.();
        }
      }
      await Bun.sleep(5);
    }
    if (shown === null) throw new Error("the window never came on screen");
    return { sizes, shownAfter: shown - from };
  };
  const stop = async () => {
    if (app.exitCode === null && app.signalCode === null) app.kill("SIGKILL");
    await app.exited;
    // The page's processes let go of their files in the config a moment after the app (Windows).
    for (const dir of [config, cache]) expect(await until(async () => removed(dir), 20_000)).toBe(true);
  };
  /** Closed at once, with what it kept still there. */
  const quit = async () => {
    app.kill("SIGKILL");
    await app.exited;
  };
  const opened = { ctl, look, answers, watch, stop, quit, from, port, config, cache, said, process: app };
  apps.push(opened);
  return opened;
}

function removed(dir: string): boolean {
  try {
    rmSync(dir, { recursive: true, force: true });
    return true;
  } catch {
    return false;
  }
}

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(20);
  }
  return false;
}

/** The window opens at `size` and only there, `onScreen` its first moment; answers with how long the screen waited. */
async function opensAt(app: ReturnType<typeof start>, name: string, size: Size, onScreen?: () => Promise<void>): Promise<number> {
  const { sizes, shownAfter } = await app.watch(onScreen);
  const inside = ((await app.look())?.seenSizes ?? []).map(([at, width, height]) => ({ at, width, height }));
  console.log(`MEASURE opening ${process.platform} ${name}: on screen after ${shownAfter} ms; sizes ${JSON.stringify(inside.map(({ at, width, height }) => [at - app.from, width, height]))}`);
  expect(steps(sizes)).toEqual([size]);
  expect(steps(inside)).toEqual([size]);
  return shownAfter;
}

const sizeIs = (app: ReturnType<typeof start>, size: Size) =>
  until(async () => {
    const now = await app.look();
    return now !== null && near(now, size);
  }, 10_000);
const surface = async (app: ReturnType<typeof start>) => ((await app.ctl("eval", "document.getElementById('linea').dataset.surface")).output as { value: string } | null)?.value;
const plays = (app: ReturnType<typeof start>, { title, artist, durationMs }: FakeLyrics) =>
  app.ctl("fake", "--title", title, "--artist", artist, "--duration", String(durationMs), "--position", "15000");

/** The settings of who left Linea in two columns with the clip. */
const TWO_WITH_THE_CLIP = { twoColumns: true, playerView: "video" };

describe.skipIf(!chosen)("the opening", () => {
  let fake: ReturnType<typeof startLrclibFake>;
  let page: ReturnType<typeof startYtmusicFake>;
  beforeAll(() => {
    fake = startLrclibFake(LYRICS_PORT, [THE_CURE, SLOW_NO_LYRICS]);
    page = startYtmusicFake(PAGE_PORT);
  });
  afterEach(async () => {
    // The last one first: one started over another's config still has it in use.
    for (const app of apps.splice(0).reverse()) await app.stop();
  }, HANG);
  afterAll(() => {
    fake?.stop();
    page?.stop();
  });

  test("nothing_playing_opens_at_home_and_lyrics_take_the_window_back", async () => {
    const app = start();
    await opensAt(app, "nothing playing", HOME_SIZE);
    expect([await surface(app), await onboarding(app)]).toEqual(["home", "over"]);
    // The page is told the size the window really has, though it was given while hidden.
    expect((await app.ctl("eval", "(window.__TAURI_INTERNALS__.invoke('window_now').then((now) => (window.__now = now)), 'asked')")).code).toBe(0);
    const told = async () => ((await app.ctl("eval", "JSON.stringify([window.__now?.size, window.__now?.coming])")).output as { value: string }).value;
    expect(await until(async () => (await told()) === JSON.stringify([HOME_SIZE, null]), 5_000)).toBe(true);
    // The size to go back to is the one before Home, never its own.
    await plays(app, THE_CURE);
    expect(await sizeIs(app, TALL)).toBe(true);
  }, 2 * HANG);

  test("what_was_left_paused_opens_at_home_which_says_nothing_of_it_until_it_plays", async () => {
    const app = start({ playing: THE_CURE, paused: true });
    await opensAt(app, "a paused tab", HOME_SIZE);
    expect(await surface(app)).toBe("home");
    const bar = async () => ((await app.ctl("eval", "String(!!document.querySelector('[data-home-song]'))")).output as { value: string }).value;
    expect(await bar()).toBe("false");
    await plays(app, THE_CURE);
    expect(await sizeIs(app, TALL)).toBe(true);
    // By the house the person stays, whatever another player does, until they choose.
    expect((await app.ctl("click", "[data-action=home]")).code).toBe(0);
    expect(await until(async () => (await surface(app)) === "home")).toBe(true);
    expect(await bar()).toBe("true");
    expect((await app.ctl("fake", "--clear")).code).toBe(0);
    expect(await until(async () => (await bar()) === "false")).toBe(true);
    await plays(app, THE_CURE);
    expect(await until(async () => (await bar()) === "true")).toBe(true);
    await Bun.sleep(700);
    expect(await surface(app)).toBe("home");
  }, 2 * HANG);

  test("a_cover_pressed_over_what_was_left_paused_leads_to_its_own_song", async () => {
    const app = start({ playing: THE_CURE, paused: true });
    await opensAt(app, "a paused tab, a cover", HOME_SIZE);
    const value = async (expression: string) => ((await app.ctl("eval", expression)).output as { value: string } | null)?.value ?? "";
    const card = "[data-home] [aria-label*='Linea player one']";
    expect(await until(async () => (await value(`String(!!document.querySelector("${card}"))`)) === "true")).toBe(true);
    // Everything drawn on the way there.
    await value("(() => { window.__drawn = []; const look = () => { const e = document.getElementById('linea'); if (e.dataset.surface !== 'home') window.__drawn.push(e.innerText); requestAnimationFrame(look); }; look(); return 'on'; })()");
    expect((await app.ctl("click", card)).code).toBe(0);
    // Linea's player takes over before the state has its song: the tab's, which the state still has, is never gone on to.
    // (The fake track owns the state while it is there; a real paused tab gives it up by itself.)
    const player = async () => ((await app.ctl("state")).output as { player: { shown: boolean; status: { status: string } } | null } | null)?.player ?? null;
    expect(await until(async () => (await player())?.shown === true && (await player())?.status.status === "playing")).toBe(true);
    expect(await surface(app)).toBe("home");
    expect((await app.ctl("fake", "--clear")).code).toBe(0);
    expect(await until(async () => (await value("String(window.__drawn.length > 30)")) === "true")).toBe(true);
    const drawn = JSON.parse(await value("JSON.stringify([...new Set(window.__drawn)])")) as string[];
    expect(drawn.filter((words) => !words.includes("Linea player one"))).toEqual([]);
    expect(drawn.some((words) => words.includes(THE_CURE.title))).toBe(false);
  }, 2 * HANG);

  test("youtubes_question_of_consent_never_opens_by_itself", async () => {
    page.options.needsConsent = true;
    try {
      const sheet = async (app: ReturnType<typeof start>) => ((await app.ctl("eval", "String(document.querySelector('[data-sign-in]') !== null)")).output as { value: string } | null)?.value;
      // Who follows another player has nothing to do with YouTube Music: its page is not even opened.
      const openings = page.openings();
      const follows = start({ playing: THE_CURE });
      await opensAt(follows, "another player's song, in the European Union", TALL);
      await Bun.sleep(3_000);
      expect([await sheet(follows), page.openings()]).toEqual(["false", openings]);
      // At Home it is said, with the way to it, and the window is as it was.
      const app = start();
      await opensAt(app, "nothing playing, in the European Union", HOME_SIZE);
      const says = async () => ((await app.ctl("eval", "document.querySelector('[data-home=failed]')?.innerText ?? ''")).output as { value: string } | null)?.value ?? "";
      expect(await until(async () => ((words) => [STRINGS.en, STRINGS["pt-BR"]].some((strings) => words.includes(strings.consentAsked) && words.includes(strings.consentAnswer)))(await says()))).toBe(true);
      await Bun.sleep(1_500);
      expect([await sheet(app), await sizeIs(app, HOME_SIZE), page.answered()]).toEqual(["false", true, []]);
    } finally {
      page.options.needsConsent = false;
    }
  }, 3 * HANG);

  /** A Home of the last run that came `ago` ms ago: nothing of it is in the fake's but one shelf's name and one video. */
  const lastHome = (ago: number) => {
    const card = (title: string, detail: string, videoId = "lineasyncfx") => ({ opens: { type: "video", videoId, kind: "video" }, title, detail, thumbnailUrl: null });
    const shelf = (title: string, detail: string) => ({ title, items: ["one", "two", "three", "four", "five", "six"].map((name) => card(`${title}, ${name}`, detail)) });
    return { signedIn: false, cameMs: Date.now() - ago, shelves: [shelf("Kept", ""), shelf("Álbuns", "Linea Sync")] };
  };
  const HOUR_MS = 3_600_000;
  type Drawn = { opacity: number; at: [string, number, number, number, number][] };
  /**
   * Everything the Home shows in the window at each frame, each state once in a row, from now on. The cover under the
   * machine's pointer, which is wherever it was left, does not grow meanwhile. A fade that is over is where it ends: until
   * WebKit draws again it says the opacity of its first frame, which the screen never goes back to (seen in a recording).
   */
  const record = (app: ReturnType<typeof start>, first = "") =>
    until(async () => {
      const on = await app.ctl("eval", `(() => { const home = document.querySelector("[data-home=shelves]"); if (!home) return ""; ${first}
        const still = new CSSStyleSheet(); still.replaceSync(".card__cover { transform: none !important }"); document.adoptedStyleSheets = [...document.adoptedStyleSheets, still];
        const seen = window.__home = []; const look = () => { if (document.hidden || innerWidth < 300) return void requestAnimationFrame(look); const now = document.querySelector("[data-home]"); const end = now?.getBoundingClientRect().bottom ?? 0;
          const at = [...(now?.querySelectorAll("h2, .card__cover, .card__title, .card__detail") ?? [])].map((e) => { const r = e.getBoundingClientRect(); return [e.textContent.trim(), r.x, r.y, r.width, r.height]; }).filter(([, x, y]) => y < end && x < innerWidth);
          const way = now?.getAnimations().find((one) => one.transitionProperty === "opacity" && one.playState === "finished");
          const state = { opacity: now ? Number(way ? way.effect.getKeyframes().at(-1).opacity : getComputedStyle(now).opacity) : 0, at }; if (JSON.stringify(seen.at(-1)) !== JSON.stringify(state)) seen.push(state); requestAnimationFrame(look); }; look(); return "on"; })()`);
      return (on.output as { value?: string } | null)?.value === "on";
    });
  const drawn = async (app: ReturnType<typeof start>) => JSON.parse(((await app.ctl("eval", "JSON.stringify(window.__home)")).output as { value: string }).value) as Drawn[];
  const homeOf = async (app: ReturnType<typeof start>) => (await app.ctl("home")).output as { fresh: boolean; parts: number[] } | null;
  const titlesOf = async (app: ReturnType<typeof start>) => JSON.parse(((await app.ctl("eval", "JSON.stringify([...document.querySelectorAll('[data-home] h2')].map((h) => h.textContent))")).output as { value: string }).value) as string[];

  test("what_a_person_sees_of_the_last_home_stays_and_the_new_one_is_there_the_next_time", async () => {
    const app = start({ home: lastHome(HOUR_MS) });
    expect(await record(app)).toBe(true);
    expect(await homeOf(app)).toMatchObject({ fresh: false });
    // The new one came, and the shelves after its first ones, under what is there.
    expect(await until(async () => { const home = await homeOf(app); return home !== null && home.fresh && home.parts.length > 1; })).toBe(true);
    expect(await until(async () => (await titlesOf(app)).includes("Mixes para você"))).toBe(true);
    await Bun.sleep(500);
    const states = await drawn(app);
    console.log(`MEASURE the last Home ${process.platform}: ${states.length} state(s) of ${states[0].at.length} things in the window`);
    // What moved, came or went from one state to the next.
    for (const [i, { opacity, at }] of states.entries()) {
      if (i === 0) continue;
      const [was, is] = [states[i - 1].at, at].map((things) => things.map((thing) => JSON.stringify(thing)));
      console.log(`MEASURE the last Home's state ${i}: opacity ${states[i - 1].opacity} -> ${opacity}; gone ${was.filter((thing) => !is.includes(thing)).slice(0, 6)}; came ${is.filter((thing) => !was.includes(thing)).slice(0, 6)}`);
    }
    expect(states).toHaveLength(1);
    expect(states[0].at.filter(([text]) => text.startsWith("Kept, ")).length).toBeGreaterThanOrEqual(4);
    const titles = await titlesOf(app);
    expect(titles.slice(0, 2)).toEqual(["Kept", "Álbuns"]);
    expect(titles.filter((title) => title === "Álbuns")).toHaveLength(1);
    // What is in no other Home plays as ever; and by the house, the new one.
    expect((await app.ctl("click", "[data-home] [aria-label*='Kept, two']")).code).toBe(0);
    expect(await until(async () => ((await app.ctl("state")).output as { nowPlaying: { videoId?: string } | null } | null)?.nowPlaying?.videoId === "lineasyncfx")).toBe(true);
    // Gone, and not on its way: asked for again before that, it would be the same one. The song has no lyrics: its screen is
    // a column only while they are looked for.
    expect(await until(async () => (await surface(app)) !== "home" && ((await app.ctl("eval", "String(document.querySelector('[data-home]') === null)")).output as { value: string }).value === "true")).toBe(true);
    expect((await app.ctl("click", "[data-action=home]")).code).toBe(0);
    expect(await until(async () => (await surface(app)) === "home" && (await titlesOf(app))[0] === "Vídeos em alta")).toBe(true);
    expect(await titlesOf(app)).not.toContain("Kept");
  }, 2 * HANG);

  test("a_last_home_half_a_day_old_gives_way_once_unless_a_person_is_at_it", async () => {
    const alone = start({ home: lastHome(13 * HOUR_MS) });
    expect(await record(alone)).toBe(true);
    // With the motion whole, whatever the machine asks for.
    const asked = await preferMotion(async (expression) => ((await alone.ctl("eval", expression)).output as { value: string }).value, "full");
    console.log(`MEASURE motion ${process.platform}: the machine asks for ${asked}`);
    expect(await until(async () => (await titlesOf(alone))[0] === "Vídeos em alta")).toBe(true);
    // Whole: a machine with much to draw takes longer than the fade.
    expect(await until(async () => (await drawn(alone)).at(-1)!.opacity === 1)).toBe(true);
    const states = await drawn(alone);
    // It goes, the new one comes, and nothing is half of each: the change itself is not seen.
    const texts = states.map(({ at }) => at.map((one) => one[0]).join());
    const changes = texts.map((_, i) => i).filter((i) => i > 0 && texts[i] !== texts[i - 1]);
    console.log(`MEASURE an old Home ${process.platform}: ${JSON.stringify(states.map(({ opacity }) => opacity))}, changed at ${changes}`);
    expect(changes).toHaveLength(1);
    // The old one was all but gone, and the new one comes in from there: its first frame may be one or two late on a busy machine.
    const [gone, ...comes] = states.slice(changes[0] - 1).map(({ opacity }) => opacity);
    expect(gone).toBeLessThan(0.1);
    expect(comes[0]).toBeLessThan(0.5);
    expect(comes).toEqual([...comes].sort((a, b) => a - b));

    const watched = start({ home: lastHome(13 * HOUR_MS) });
    // At it from the very moment it is there: the new Home may come at any time after that.
    expect(await record(watched, "window.dispatchEvent(new WheelEvent('wheel'));")).toBe(true);
    expect(await until(async () => (await homeOf(watched))?.fresh === true)).toBe(true);
    await Bun.sleep(1_000);
    const stayed = await drawn(watched);
    // What differs is said: a state is all there is in the window.
    expect(stayed.slice(1).map(({ opacity, at }) => ({ opacity, at: at.filter((one, i) => JSON.stringify(one) !== JSON.stringify(stayed[0].at[i])) }))).toEqual([]);
    expect((await titlesOf(watched))[0]).toBe("Kept");
  }, 2 * HANG);

  /** Where the first opening is (`src/onboarding/`): its mark, Linea's own song, the places to listen; or over. */
  const onboarding = async (app: ReturnType<typeof start>) =>
    ((await app.ctl("eval", "document.getElementById('linea').dataset.firstOpening ?? 'over'")).output as { value: string } | null)?.value;
  /** Asked for less motion (GitHub's Macs and Windows are), there is no mark and no song: the places are there at once. */
  const calm = async (app: ReturnType<typeof start>) => ((await app.ctl("eval", "String(matchMedia('(prefers-reduced-motion: reduce)').matches)")).output as { value: string }).value === "true";
  const settingsOf = (app: ReturnType<typeof start>) => JSON.parse(readFileSync(join(app.config, "settings.json"), "utf8")) as { onboarded: boolean; dockLocked: boolean; twoColumns: boolean };
  /** To the places to listen, without waiting for the song. */
  const skips = async (app: ReturnType<typeof start>) => {
    if (await calm(app)) return expect(await onboarding(app)).toBe("places");
    expect(await until(async () => (await onboarding(app)) === "song")).toBe(true);
    expect((await app.ctl("click", "[data-action=onboardingSkip]")).code).toBe(0);
    expect(await onboarding(app)).toBe("places");
  };

  test("the_first_time_the_window_takes_each_form_with_a_song_of_its_own_and_keeps_none", async () => {
    // What was left paused is no song to go on to, and hears nothing of what is pressed.
    const app = start({ settings: null, playing: THE_CURE, paused: true });
    await opensAt(app, "the first time", HOME_SIZE);
    if (!(await calm(app))) {
      expect(await until(async () => (await onboarding(app)) === "song")).toBe(true);
      expect(await surface(app)).toBe("wide");
      const sings = async () => ((await app.ctl("eval", "document.querySelector('[data-action=playPause]')?.dataset.playing")).output as { value: string }).value;
      for (const [now, then] of [["true", "false"], ["false", "true"]]) {
        expect(await until(async () => (await sings()) === now, 5_000)).toBe(true);
        expect((await app.ctl("click", "[data-action=playPause]")).code).toBe(0);
        expect(await until(async () => (await sings()) === then, 5_000)).toBe(true);
        expect(((await app.ctl("state")).output as { nowPlaying: { playing: boolean } }).nowPlaying.playing).toBe(false);
      }
      expect(await sizeIs(app, DEMO_SIZES.one)).toBe(true);
      expect(await sizeIs(app, { width: DEMO_SIZES.bar, height: DOCK_DEFAULT_HEIGHT })).toBe(true);
      expect(await sizeIs(app, DEMO_SIZES.two)).toBe(true);
    }
    expect(await until(async () => (await onboarding(app)) === "places")).toBe(true);
    expect(await sizeIs(app, DEMO_SIZES.two)).toBe(true);
    expect(existsSync(join(app.config, "settings.json"))).toBe(false);
    expect((await app.ctl("click", "[data-action=onboardingHome]")).code).toBe(0);
    expect(await until(async () => (await surface(app)) === "home" && (await onboarding(app)) === "over")).toBe(true);
    expect(await sizeIs(app, HOME_SIZE)).toBe(true);
    expect(await until(async () => existsSync(join(app.config, "settings.json")), 5_000)).toBe(true);
    expect(settingsOf(app)).toMatchObject({ onboarded: true, dockLocked: false, twoColumns: true });
    await plays(app, THE_CURE);
    expect(await until(async () => (await app.ctl("click", "[data-action=backToSong]")).code === 0)).toBe(true);
    expect(await until(async () => (await surface(app)) === "wide")).toBe(true);
    expect(await sizeIs(app, DEMO_SIZES.two)).toBe(true);
  }, 2 * HANG);

  // On Linux it died as the window first changed size, and another one took its place, a good second later (`native::add_soft`).
  test("the_first_page_of_the_first_opening_is_the_one_that_stays", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, the page", HOME_SIZE);
    await skips(app);
    expect((await app.ctl("click", "[data-action=onboardingHome]")).code).toBe(0);
    const cards = async () => ((await app.ctl("eval", "String(document.querySelectorAll('[data-home=shelves] [data-at]').length > 0)")).output as { value: string } | null)?.value;
    expect(await until(async () => (await cards()) === "true")).toBe(true);
    await app.quit();
    const said = (await app.said).split("\n").filter((line) => /the YouTube Music page (opens|is replaced|failed)/.test(line));
    expect(said).toEqual([expect.stringContaining("the YouTube Music page opens")]);
  }, 2 * HANG);

  test("a_song_that_begins_has_the_window_of_the_first_opening", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, then a song", HOME_SIZE);
    await skips(app);
    await plays(app, THE_CURE);
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    expect(await surface(app)).toBe("wide");
    // In the window as it is, for who never had a form of their own.
    expect(await sizeIs(app, HOME_SIZE)).toBe(true);
    expect(steps(((await app.look())?.seenSizes ?? []).map(([, width, height]) => ({ width, height })))).toEqual([HOME_SIZE]);
    expect(await until(async () => existsSync(join(app.config, "settings.json")), 5_000)).toBe(true);
    expect(settingsOf(app)).toMatchObject({ onboarded: true, twoColumns: true });
  }, 2 * HANG);

  test("the_first_opening_with_a_song_on_is_that_song", async () => {
    const app = start({ settings: null, playing: THE_CURE });
    const seen = new Set<string | undefined>();
    const looks = async () => {
      const at = await onboarding(app);
      seen.add(at);
      return at === "over";
    };
    await opensAt(app, "the first time, a song on", HOME_SIZE, async () => void (await looks()));
    expect(await until(looks)).toBe(true);
    expect([...seen]).toEqual((await calm(app)) ? ["over"] : ["mark", "over"]);
    expect(await surface(app)).toBe("wide");
    expect(await until(async () => existsSync(join(app.config, "settings.json")) && settingsOf(app).onboarded, 5_000)).toBe(true);
  }, 2 * HANG);

  test("the_first_opening_ends_on_the_mini_player_of_a_song_without_lyrics", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, no lyrics", HOME_SIZE);
    await skips(app);
    await plays(app, SLOW_NO_LYRICS);
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    expect(await sizeIs(app, COMPACT_SIZES.nolyrics)).toBe(true);
    expect(await surface(app)).toBe("nolyrics");
  }, 2 * HANG);

  test("who_had_the_bar_has_it_back_from_the_first_opening", async () => {
    const app = start({ settings: { onboarded: false, dockLocked: true } });
    await opensAt(app, "the first time, over a bar", HOME_SIZE);
    await skips(app);
    expect(settingsOf(app)).toMatchObject({ onboarded: false, dockLocked: true });
    await plays(app, THE_CURE);
    expect(await sizeIs(app, { width: DEMO_SIZES.bar, height: DOCK_DEFAULT_HEIGHT })).toBe(true);
    expect(await until(async () => (await surface(app)) === "bar")).toBe(true);
    expect(await until(async () => settingsOf(app).onboarded, 5_000)).toBe(true);
    expect(settingsOf(app).dockLocked).toBe(true);
  }, 2 * HANG);

  test("a_song_that_begins_under_the_mark_has_the_window_at_once_and_nothing_there_hears_the_keyboard", async () => {
    const app = start({ settings: { onboarded: false, dockLocked: true } });
    expect(await until(async () => (await app.look())?.visible === true)).toBe(true);
    if (!(await calm(app))) {
      const under = JSON.parse(((await app.ctl("eval", "JSON.stringify([document.getElementById('linea').dataset.firstOpening, document.querySelector('.song').inert])")).output as { value: string }).value);
      expect(under).toEqual(["mark", true]);
    }
    await plays(app, THE_CURE);
    expect(await until(async () => (await onboarding(app)) === "over" && (await surface(app)) === "bar")).toBe(true);
    expect(await sizeIs(app, { width: DEMO_SIZES.bar, height: DOCK_DEFAULT_HEIGHT })).toBe(true);
    expect(await until(async () => settingsOf(app).onboarded, 5_000)).toBe(true);
    expect(settingsOf(app).dockLocked).toBe(true);
    expect(((await app.ctl("eval", "String(document.querySelector('.song').inert)")).output as { value: string }).value).toBe("false");
  }, 2 * HANG);

  test("who_had_two_columns_of_another_size_has_that_size_back", async () => {
    const app = start({ settings: { onboarded: false, twoColumns: true, lastWideSize: [820, 520] } });
    await opensAt(app, "the first time, over a size", HOME_SIZE);
    await skips(app);
    await plays(app, THE_CURE);
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    expect(await sizeIs(app, { width: 820, height: 520 })).toBe(true);
    expect(await surface(app)).toBe("wide");
    // The app writes them on a thread of its own, a moment after the screen has them.
    expect(await until(async () => settingsOf(app).onboarded, 5_000)).toBe(true);
    expect(settingsOf(app)).toMatchObject({ onboarded: true, twoColumns: true, lastWideSize: [820, 520] });
  }, 2 * HANG);

  test("google_s_sheet_opens_over_the_places_to_listen_and_gives_them_back", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, signing in", HOME_SIZE);
    await skips(app);
    const sheet = async () => ((await app.ctl("eval", "String(document.querySelector('[data-sign-in]') !== null)")).output as { value: string }).value === "true";
    /** The sheet, with the height it asks for. */
    const signsIn = async () => {
      expect(await until(async () => (await app.ctl("click", "[data-action=onboardingSignIn]")).code === 0)).toBe(true);
      expect(await until(sheet)).toBe(true);
      expect(await sizeIs(app, { width: HOME_SIZE.width, height: SHEET.window.height })).toBe(true);
    };
    const cancels = async () => {
      expect((await app.ctl("click", "[data-action=signInCancel]")).code).toBe(0);
      expect(await until(async () => !(await sheet()))).toBe(true);
    };
    await signsIn();
    await cancels();
    expect(await onboarding(app)).toBe("places");
    expect(await sizeIs(app, HOME_SIZE)).toBe(true);
    // A song waits for who is signing in, and then has the window, with nothing of the sheet's left to it.
    await signsIn();
    await plays(app, THE_CURE);
    await Bun.sleep(1_500);
    expect([await sheet(), await onboarding(app)]).toEqual([true, "places"]);
    await cancels();
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    expect(await sizeIs(app, HOME_SIZE)).toBe(true);
    expect((await app.ctl("click", "[data-action=dock]")).code).toBe(0);
    expect(await until(async () => (await surface(app)) === "bar" && (await app.look())?.height === DOCK_DEFAULT_HEIGHT, 10_000)).toBe(true);
  }, 2 * HANG);

  test("a_song_that_begins_out_of_sight_ends_the_first_opening", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, then hidden", HOME_SIZE);
    if (!(await calm(app))) expect(await until(async () => (await onboarding(app)) === "song")).toBe(true);
    expect((await app.ctl("window", "--hide")).code).toBe(0);
    expect(await until(async () => ((await app.ctl("eval", "String(document.hidden)")).output as { value: string }).value === "true")).toBe(true);
    await plays(app, THE_CURE);
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    await Bun.sleep(500);
    expect((await app.ctl("window", "--show")).code).toBe(0);
    await Bun.sleep(1_500);
    expect([await surface(app), await onboarding(app)]).toEqual(["wide", "over"]);
    expect(settingsOf(app).onboarded).toBe(true);
  }, 2 * HANG);

  test("a_drag_that_began_on_linea_s_own_song_moves_no_other", async () => {
    const app = start({ settings: null });
    await opensAt(app, "the first time, a drag", HOME_SIZE);
    await skips(app);
    // As the page hears a pointer; and what it then asks of the player.
    const point = (type: string, share: number) =>
      app.ctl("eval", `(() => { const bar = document.querySelector('.progress__band'); bar.setPointerCapture = () => {}; const at = bar.getBoundingClientRect(); bar.dispatchEvent(new PointerEvent('${type}', { bubbles: true, pointerId: 1, clientX: at.left + at.width * ${share}, clientY: at.top + at.height / 2 })); return bar.getAttribute('aria-valuenow') ?? ''; })()`);
    const position = async () => Number(((await app.ctl("eval", "document.querySelector('.progress__band').getAttribute('aria-valuenow')")).output as { value: string }).value);
    await point("pointerdown", 0.5);
    await point("pointermove", 0.9);
    const dragged = await position();
    await plays(app, THE_CURE);
    expect(await until(async () => (await onboarding(app)) === "over")).toBe(true);
    await point("pointerup", 0.9);
    const left = await position();
    console.log(`MEASURE a drag over the change of song ${process.platform}: ${dragged}, then ${left}`);
    expect(dragged).toBeGreaterThan(3 * left);
    // The same drag, all on one song, does move it: the check above looks at what it should.
    await point("pointerdown", 0.5);
    await point("pointerup", 0.9);
    expect(await until(async () => (await position()) > 3 * left, 1_000)).toBe(true);
  }, 2 * HANG);

  test("closed_before_its_end_the_first_opening_is_there_again_and_after_it_never", async () => {
    const mark = start({ settings: null, playing: THE_CURE });
    expect(await until(async () => (await mark.look())?.visible === true)).toBe(true);
    let left: { config?: string } = {};
    if (!(await calm(mark))) {
      expect(await onboarding(mark)).toBe("mark");
      await mark.quit();
      expect(existsSync(join(mark.config, "settings.json"))).toBe(false);
      left = { config: mark.config };
    }
    const song = start({ settings: null, ...left });
    expect(await until(async () => (await song.look())?.visible === true)).toBe(true);
    await skips(song);
    await song.quit();
    const again = start({ config: song.config });
    expect(await until(async () => (await again.look())?.visible === true)).toBe(true);
    await skips(again);
    expect((await again.ctl("click", "[data-action=onboardingHome]")).code).toBe(0);
    expect(await until(async () => existsSync(join(again.config, "settings.json")), 5_000)).toBe(true);
    await again.quit();
    const over = start({ config: song.config });
    await opensAt(over, "the second time", HOME_SIZE, async () => expect(await onboarding(over)).toBe("over"));
    expect([await surface(over), await onboarding(over)]).toEqual(["home", "over"]);
  }, 3 * HANG);

  test("closed_as_a_bar_nothing_playing_opens_at_home_and_a_song_leads_to_the_bar", async () => {
    const app = start({ settings: { dockLocked: true } });
    await opensAt(app, "bar, nothing playing", HOME_SIZE);
    expect(await surface(app)).toBe("home");
    await plays(app, THE_CURE);
    expect(await sizeIs(app, { width: TALL.width, height: DOCK_DEFAULT_HEIGHT })).toBe(true);
    expect(await surface(app)).toBe("bar");
  }, 2 * HANG);

  test("a_track_with_lyrics_opens_at_the_tall_size", async () => {
    const app = start({ playing: THE_CURE });
    await opensAt(app, "with lyrics", TALL);
    expect(await surface(app)).toBe("column");
  }, 2 * HANG);

  test("a_slow_lookup_opens_looking_for_the_lyrics_and_shrinks_once_without_them", async () => {
    // Its lookup takes 1.5 s: the window waits for 0.6 s of it, then opens at the lyrics' size, with the cover, the
    // title and the state of every track change.
    const app = start({ playing: SLOW_NO_LYRICS });
    expect(await until(async () => (await app.look())?.visible === true)).toBe(true);
    const shownAfter = Date.now() - app.from;
    expect(await surface(app)).toBe("column");
    expect(((await app.ctl("eval", "document.getElementById('linea').dataset.lyricsState")).output as { value: string }).value).toBe("loading");
    expect(await sizeIs(app, COMPACT_SIZES.nolyrics)).toBe(true);
    expect(await surface(app)).toBe("nolyrics");
    const inside = ((await app.look())?.seenSizes ?? []).map(([at, width, height]) => ({ at, width, height }));
    console.log(`MEASURE opening ${process.platform} slow lookup: on screen after ${shownAfter} ms; sizes ${JSON.stringify(inside.map(({ at, width, height }) => [at - app.from, width, height]))}`);
    expect(steps(inside)).toEqual([TALL, COMPACT_SIZES.nolyrics]);
    await plays(app, THE_CURE);
    expect(await sizeIs(app, TALL)).toBe(true);
  }, 2 * HANG);

  test("a_locked_bar_opens_as_a_bar", async () => {
    const settings = { dockLocked: true, twoColumns: true, lastWideSize: [700, 640] };
    const bar = { width: TALL.width, height: DOCK_DEFAULT_HEIGHT };
    await opensAt(start({ settings, playing: THE_CURE }), "bar, with lyrics", bar);
    // The bar has one size, with or without lyrics: it waits for no lookup.
    await opensAt(start({ settings, playing: SLOW_NO_LYRICS }), "bar, slow lookup", bar);
  }, 2 * HANG);

  test("each_form_opens_at_its_last_size", async () => {
    const sizes = { lastColumnSize: [420, 640], lastWideSize: [900, 600] };
    const one = start({ playing: THE_CURE, settings: sizes });
    await opensAt(one, "one column", { width: 420, height: 640 });
    expect(await surface(one)).toBe("column");
    const two = start({ playing: THE_CURE, settings: { ...sizes, twoColumns: true, playerView: "video" } });
    await opensAt(two, "two columns", { width: 900, height: 600 });
    expect(await surface(two)).toBe("wide");
  }, 2 * HANG);

  test("two_columns_with_the_clip_open_on_the_song_the_queue_was_left_at", async () => {
    const { title, artist, durationMs } = THE_CURE;
    const item = { videoId: "lineaplay01", title, channel: artist, durationMs, from: "innertube", artists: [artist] };
    const app = start({ queue: { items: [item], current: 0, positionMs: 15_000 }, settings: TWO_WITH_THE_CLIP });
    expect(await app.answers()).toBe(true);
    expect((await app.ctl("player", "open")).code).toBe(0);
    // On its screen from the first moment, with nothing of the page yet.
    const size = { width: PLAYER_DEFAULT_SIZE.width, height: besideHeight(PLAYER_DEFAULT_SIZE.width) };
    let first = { text: "", laidOutFor: "" };
    await opensAt(app, "the clip, saved song", size, async () => {
      const looked = await app.ctl("eval", "JSON.stringify({ text: document.getElementById('linea').innerText, laidOutFor: document.querySelector('[data-player-size]')?.dataset.playerSize ?? '' })");
      first = JSON.parse((looked.output as { value: string }).value);
    });
    expect(first.laidOutFor).toBe(`${size.width}x${size.height}`);
    expect(first.text).toContain(title);
    // In the artist's place, the player says it loads, once the page is that far: a busy machine looks later.
    expect([artist, ...Object.values(STRINGS).map((words) => words.playerLoading)].filter((words) => first.text.includes(words))).toHaveLength(1);
    for (const words of Object.values(STRINGS)) expect(first.text).not.toContain(words.nothingPlaying);
    expect(await surface(app)).toBe("youtube");
  }, 2 * HANG);

  test("one_column_with_the_clip_opens_at_the_size_it_was_left_with", async () => {
    const { title, artist, durationMs } = THE_CURE;
    const item = { videoId: "lineaplay01", title, channel: artist, durationMs, from: "innertube", artists: [artist] };
    // The size is the screen's to hold, so an app of its own says how big that is.
    const looked = start();
    expect(await looked.answers()).toBe(true);
    const evaluate = async (expression: string) => ((await looked.ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
    const [first, left] = [await clipColumnSize(evaluate), await clipColumnSize(evaluate, { width: 520, height: 600 })];
    const [onIt, dragged] = [await immersiveSizeOn(evaluate), await immersiveSizeOn(evaluate, null, { width: 720, height: 405 })];
    const under = { lyricsOnVideo: false };
    for (const [name, saved, size, screen] of [
      ["never dragged", {}, onIt, "immersive"],
      ["as it was left", { lastImmersiveSize: [dragged.width, dragged.height], lastColumnSize: [420, 640] }, dragged, "immersive"],
      ["the lyrics under it", under, first, "clipColumn"],
      ["the lyrics under it, as it was left", { ...under, lastColumnClipSize: [left.width, left.height], lastColumnSize: [420, 640] }, left, "clipColumn"],
    ] as const) {
      const app = start({ queue: { items: [item], current: 0, positionMs: 15_000 }, settings: { playerView: "video", ...saved } });
      expect(await app.answers()).toBe(true);
      expect((await app.ctl("player", "open")).code).toBe(0);
      await opensAt(app, `one column with the clip, ${name}`, size);
      expect(await surface(app)).toBe(screen);
    }
  }, 5 * HANG);

  test("linea_s_player_opened_the_first_time_is_all_of_the_first_opening", async () => {
    const { title, artist, durationMs } = THE_CURE;
    const item = { videoId: "lineaplay01", title, channel: artist, durationMs, from: "innertube", artists: [artist] };
    const app = start({ queue: { items: [item], current: 0, positionMs: 15_000 }, settings: { ...TWO_WITH_THE_CLIP, onboarded: false } });
    expect(await app.answers()).toBe(true);
    expect((await app.ctl("player", "open")).code).toBe(0);
    await opensAt(app, "the player, the first time", { width: PLAYER_DEFAULT_SIZE.width, height: besideHeight(PLAYER_DEFAULT_SIZE.width) });
    expect([await surface(app), await onboarding(app)]).toEqual(["youtube", "over"]);
    expect(await until(async () => settingsOf(app).onboarded, 5_000)).toBe(true);
  }, 2 * HANG);

  test("a_window_asked_for_before_it_is_ready_opens_when_it_is", async () => {
    // Nothing playing, whose size is not the one the window is made at.
    const app = start();
    expect(await app.answers()).toBe(true);
    expect((await app.ctl("hold", "--before")).code).toBe(0);
    expect((await app.ctl("window", "--show")).code).toBe(0);
    expect(await until(async () => ((await app.ctl("hold")).output as { resizeHeld: boolean } | null)?.resizeHeld === true)).toBe(true);
    expect((await app.look())?.visible).toBe(false);
    expect((await app.ctl("hold", "--end")).code).toBe(0);
    await opensAt(app, "asked for early", HOME_SIZE);
  }, 2 * HANG);

  test("what_comes_while_the_first_size_lands_is_the_first_screen", async () => {
    /** Another first screen, once the window is on its way to nothing playing's size. */
    const changed = async (change: (app: ReturnType<typeof start>) => Promise<unknown>, settings?: object) => {
      const app = start({ settings });
      expect(await app.answers()).toBe(true);
      expect((await app.ctl("hold", "--before")).code).toBe(0);
      expect(await until(async () => ((await app.ctl("hold")).output as { resizeHeld: boolean } | null)?.resizeHeld === true)).toBe(true);
      await change(app);
      // The page has it, though it draws nothing yet: the app tells it before anyone who asks since.
      const told = `(() => { window.__told = false; const look = async () => { const all = await window.__TAURI_INTERNALS__.invoke("state_now"); if (all?.nowPlaying) window.__told = true; else setTimeout(look, 50); }; look(); return "on"; })()`;
      expect((await app.ctl("eval", told)).code).toBe(0);
      expect(await until(async () => ((await app.ctl("eval", "String(window.__told)")).output as { value: string }).value === "true")).toBe(true);
      expect((await app.ctl("hold", "--end")).code).toBe(0);
      return app;
    };
    const { title, artist, durationMs } = THE_CURE;
    const added = ["--id", "lineaplay01", "--title", title, "--channel", artist, "--duration", String(durationMs)];
    const clip = await changed((app) => app.ctl("player", "choose", ...added), TWO_WITH_THE_CLIP);
    await opensAt(clip, "the clip, late", { width: PLAYER_DEFAULT_SIZE.width, height: besideHeight(PLAYER_DEFAULT_SIZE.width) });
    expect(await surface(clip)).toBe("youtube");
    const lyrics = await changed((app) => plays(app, THE_CURE));
    await opensAt(lyrics, "with lyrics, late", TALL);
    expect(await surface(lyrics)).toBe("column");
  }, 2 * HANG);

  test("a_window_that_grows_out_of_sight_comes_back_whole_on_its_screen", async () => {
    const app = start();
    await opensAt(app, "nothing playing, then hidden", HOME_SIZE);
    const evaluate = async (expression: string) => ((await app.ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
    const sides = async () => {
      const { window, area } = await placedOnScreen(evaluate);
      return insets(window, area, process.platform);
    };
    // In the corner of the screen, as big as nothing playing. Placed until it reads there: before its first move, GTK
    // says a window is 0 × 0.
    expect(await until(async () => {
      const { window, area } = await placedOnScreen(evaluate);
      const { right, bottom } = insets(window, area, process.platform);
      if (window.width > 0 && Math.abs(right) <= 2 && Math.abs(bottom) <= 2) return true;
      const { x, y } = cornerAt(window, area, process.platform);
      await app.ctl("window", "--at", `${x},${y}`);
      return false;
    }, 10_000)).toBe(true);
    expect((await app.ctl("window", "--hide")).code).toBe(0);
    await plays(app, THE_CURE);
    await Bun.sleep(COMPACT_DEBOUNCE_MS + 4 * STATE_TICK_MS);
    expect((await app.ctl("window", "--show")).code).toBe(0);
    expect(await sizeIs(app, TALL)).toBe(true);
    await Bun.sleep(300);
    const at = await sides();
    console.log(`MEASURE opening ${process.platform} grown out of sight: ${JSON.stringify(at)}`);
    expect(Math.min(at.left, at.top, at.right, at.bottom)).toBeGreaterThanOrEqual(-1);
  }, 2 * HANG);

  test("a_window_hidden_before_it_is_ready_stays_hidden_until_asked_for", async () => {
    const app = start({ playing: SLOW_NO_LYRICS });
    expect(await app.answers()).toBe(true);
    expect((await app.ctl("window", "--hide")).code).toBe(0);
    expect(await until(async () => (await surface(app)) === "nolyrics")).toBe(true);
    await Bun.sleep(WATCHED_MS);
    expect((await app.look())?.visible).toBe(false);
    expect((await app.ctl("window", "--show")).code).toBe(0);
    await opensAt(app, "hidden, then asked for", COMPACT_SIZES.nolyrics);
  }, 2 * HANG);

  test("a_page_that_never_is_ready_still_gets_its_window", async () => {
    // The page waits for its resize, to nothing playing's size, before it can say it is ready.
    const app = start();
    expect(await app.answers()).toBe(true);
    expect((await app.ctl("hold", "--before")).code).toBe(0);
    expect(await until(async () => (await app.look())?.visible === true)).toBe(true);
    const shownAfter = Date.now() - app.from;
    console.log(`MEASURE opening ${process.platform} page never ready: on screen after ${shownAfter} ms`);
    expect(shownAfter).toBeGreaterThan(SHOW_WITHIN_MS - 1_000);
    // Hidden by the person, the page's late word does not bring it back.
    expect((await app.ctl("window", "--hide")).code).toBe(0);
    expect((await app.ctl("hold", "--end")).code).toBe(0);
    await Bun.sleep(WATCHED_MS);
    expect((await app.look())?.visible).toBe(false);
  }, 2 * HANG);

  // A run on Linux has no tray: hidden, the app would be there with no way back nor out.
  const LINUX = process.platform === "linux";
  test("closed_the_window_only_hides_where_a_tray_brings_it_back", async () => {
    const app = start();
    await opensAt(app, "then closed", HOME_SIZE);
    expect((await app.ctl("click", "[data-action=hideWindow]")).code).toBe(0);
    if (LINUX) return expect(await Promise.race([app.process.exited, Bun.sleep(10_000).then(() => "still running")])).toBe(0);
    expect(await until(async () => (await app.look())?.visible === false, 5_000)).toBe(true);
    await Bun.sleep(1_000);
    expect(app.process.exitCode).toBeNull();
  }, 2 * HANG);

  test("with_no_tray_the_menu_at_home_has_what_the_tray_would", async () => {
    const app = start();
    await opensAt(app, "its menu", HOME_SIZE);
    const read = async (expression: string) => JSON.parse(((await app.ctl("eval", `JSON.stringify(${expression})`)).output as { value: string }).value);
    const items = () => read("[...document.querySelectorAll('[data-menu-item]')].map((item) => [item.dataset.menuItem, item.ariaChecked])");
    const opens = async () => expect((await app.ctl("click", "[data-action=account]")).code).toBe(0);
    const press = async (item: string) => expect((await app.ctl("click", `[data-menu-item=${item}]`)).code).toBe(0);
    // The button comes once the Home says whose it is.
    expect(await until(async () => read("getComputedStyle(document.querySelector('[data-account]')).visibility === 'visible'"), 20_000)).toBe(true);
    await opens();
    if (!LINUX) {
      await Bun.sleep(1_000);
      return expect(await items()).toEqual([]);
    }
    const shows = (romanize: string) => until(async () => JSON.stringify(await items()) === JSON.stringify([["romanize", romanize], ["logs", null], ["quit", null]]), 5_000);
    expect(await shows("true")).toBe(true); // (No version is looked for here.)
    await press("romanize");
    expect(await until(async () => existsSync(join(app.config, "aux-lines.json")) && readFileSync(join(app.config, "aux-lines.json"), "utf8").includes("false"), 5_000)).toBe(true);
    await opens();
    expect(await shows("false")).toBe(true);
    await press("logs");
    const opened = async () => ((await app.ctl("state")).output as { control: { openedUrls: string[] } }).control.openedUrls;
    expect(await until(async () => (await opened()).length > 0, 5_000)).toBe(true);
    expect(await opened()).toEqual([join(app.cache, "logs")]);
    await opens();
    await press("quit");
    expect(await Promise.race([app.process.exited, Bun.sleep(10_000).then(() => "still running")])).toBe(0);
  }, 2 * HANG);

  test("the_log_a_person_can_send_never_says_what_plays", async () => {
    const app = start({ playing: THE_CURE });
    expect(await until(async () => (await app.look())?.visible === true)).toBe(true);
    await app.quit();
    const log = readFileSync(join(app.cache, "logs", "linea.log"), "utf8");
    expect(log).toMatch(/ INFO linea_lib::log: Linea \d+\.\d+\.\d+ starts os=\w+\n/);
    expect(log).toContain("first screen decided");
    for (const theirs of [THE_CURE.title, THE_CURE.artist, app.config, tmpdir()]) expect(log.toLowerCase()).not.toContain(theirs.toLowerCase());
  }, 2 * HANG);

  // A control build that cannot take its control port ends at once and says why: alive, no one could drive it, and its
  // runner would wait for it until its own limit.
  test("an_app_whose_control_port_is_taken_ends_at_once", async () => {
    const first = start();
    expect(await first.answers()).toBe(true);
    const second = start({ port: first.port });
    expect(await Promise.race([second.process.exited, Bun.sleep(5_000).then(() => "still running")])).toBe(1);
    expect(await second.said).toContain(`Linea cannot start: the control server cannot listen on 127.0.0.1:${first.port}`);
    expect((await first.ctl("state")).code).toBe(0);
  }, 2 * HANG);

  // SIGTERM (the session's end on Linux, a `kill`) ends the app through its normal exit, which saves where the song was;
  // the process exits with 143 by itself, not killed by the signal. Windows has none.
  test.if(process.platform !== "win32")("a_sigterm_saves_the_position_and_exits_143", async () => {
    const app = start();
    expect(await app.answers()).toBe(true);
    const playing = async () => (await app.ctl("state")).output as { positionMs: number | null; player: { status: { status: string } } | null } | null;
    expect((await app.ctl("player", "autoplay", "off")).code).toBe(0); // the queue is this song alone
    expect((await app.ctl("player", "add", "--id", "lineaplong1", "--title", "Linea player long", "--channel", "Linea E2E", "--duration", "120000")).code).toBe(0);
    expect((await app.ctl("player", "play", "0")).code).toBe(0);
    expect(await until(async () => ((now) => now?.player?.status.status === "playing" && (now.positionMs ?? 0) >= 2_000)(await playing()))).toBe(true);
    const before = (await playing())!.positionMs!;
    const readAt = Date.now();
    app.process.kill("SIGTERM");
    const code = await app.process.exited;
    const elapsed = Date.now() - readAt;
    console.log(`MEASURE sigterm ${process.platform}: exit ${code} (signal ${app.process.signalCode}) ${elapsed} ms after the signal`);
    expect([code, app.process.signalCode]).toEqual([143, null]);
    // `control::log::EXIT_LINE`: through the app's own exit, which an exit from the signal's thread never gets to.
    expect((await app.said).split("\n")).toContain("linea: RunEvent::Exit");
    const saved = JSON.parse(readFileSync(join(app.config, "queue.json"), "utf8")) as { current: number | null; positionMs: number; items: { videoId: string }[] };
    expect(saved).toMatchObject({ current: 0, items: [{ videoId: "lineaplong1" }] });
    expect(saved.positionMs).toBeGreaterThanOrEqual(before - 250);
    expect(saved.positionMs).toBeLessThanOrEqual(before + elapsed + 1_000);
  }, 2 * HANG);
});
