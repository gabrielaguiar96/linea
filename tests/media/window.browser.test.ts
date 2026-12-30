// What the window does with the keyboard, and how a dimmed line of joined letters is drawn: the real app with the gallery's
// fixtures, in a real browser with no window. Linux, as `forms.browser.test.ts`, or wherever `CHROME` names one.
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { build } from "vite";
import { type Browser, launchChrome } from "./cdp";

const HAS_CHROME = process.env.CHROME !== undefined || (process.platform === "linux" && Bun.which("google-chrome") !== null);
const ROOT = join(import.meta.dir, "../..");
const COMMAND = process.platform === "darwin" ? 4 : 2; // Cmd, or Ctrl
setDefaultTimeout(120_000);

describe.skipIf(!HAS_CHROME)("the window, in a real browser", () => {
  const dist = mkdtempSync(join(tmpdir(), "linea-window-"));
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

  const frame = () => browser.evaluate("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))");
  async function open(fixture: string, width: number, height: number) {
    await browser.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await browser.send("Emulation.setUserAgentOverride", { userAgent: "Linea's tests", acceptLanguage: "pt-BR", platform: process.platform === "darwin" ? "MacIntel" : "Linux x86_64" });
    await browser.send("Page.navigate", { url: `http://127.0.0.1:${server.port}/?fixture=${fixture}&tone=dark&n=${Math.random()}` });
    for (let tries = 0; tries < 200 && !(await browser.evaluate(`location.search.includes("fixture=${fixture}&") && document.readyState === "complete" && !!document.querySelector("#linea button, [data-surface=bar]")`)); tries += 1) await Bun.sleep(25);
    await browser.evaluate("document.fonts.ready.then(() => true)");
    await frame();
  }
  const KEYS: Record<string, object> = {
    Tab: { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 },
    Escape: { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 },
    Space: { key: " ", code: "Space", windowsVirtualKeyCode: 32, text: " " },
    Find: { key: "f", code: "KeyF", windowsVirtualKeyCode: 70, modifiers: COMMAND },
  };
  async function press(name: keyof typeof KEYS) {
    await browser.send("Input.dispatchKeyEvent", { type: "keyDown", ...KEYS[name] });
    const { text: _, ...up } = KEYS[name] as { text?: string };
    await browser.send("Input.dispatchKeyEvent", { type: "keyUp", ...up });
    await frame();
  }
  const focused = () => browser.evaluate<string>(`(() => { const a = document.activeElement; return a.dataset.playerTab ?? a.dataset.action ?? ("searchInput" in a.dataset ? "field" : "homeSearch" in a.dataset ? "home field" : a.tagName); })()`);
  const has = (selector: string) => browser.evaluate<boolean>(`!!document.querySelector(${JSON.stringify(selector)})`);
  const focus = (selector: string) => browser.evaluate(`(document.querySelector(${JSON.stringify(selector)}).focus(), true)`);

  for (const [fixture, width, height] of [["playing-column", 380, 600], ["playing-wide", 820, 560], ["youtube-beside", 960, 530], ["nolyrics", 320, 488], ["idle", 320, 300]] as const) {
    test(`${fixture}: the search opens with its field, and esc gives the focus back to who opened it`, async () => {
      await open(fixture, width, height);
      await focus("[data-action=minimize]");
      await press("Find");
      expect(await focused()).toBe("field");
      await press("Escape");
      expect([await has("[data-search-input]"), await focused()]).toEqual([false, "minimize"]);
      // By its own button: from there, that one.
      await focus("[data-player-tab=queue]");
      await press("Space");
      expect(await browser.evaluate("document.querySelector('[data-player-tab=queue]').getAttribute('aria-selected')")).toBe("true");
      await press("Find"); // over the queue
      expect(await focused()).toBe("field");
      await press("Escape");
      expect([await has("[data-search-input]"), await focused()]).toEqual([false, "queue"]);
      // With nobody at the keyboard, nobody again.
      await browser.evaluate("(document.activeElement.blur(), true)");
      await press("Find");
      await press("Escape");
      expect(await focused()).toBe("BODY");
    });
  }

  test("home_types_in_its_own_field_and_esc_leaves_it", async () => {
    await open("home-full", 712, 470);
    await focus("[data-action=minimize]");
    await press("Find");
    expect(await focused()).toBe("home field");
    await browser.send("Input.insertText", { text: "lia" });
    await press("Escape");
    expect([await browser.evaluate("document.querySelector('[data-home-search]').value"), await focused()]).toEqual(["", "minimize"]);
  });

  test("esc_closes_the_accounts_menu_alone", async () => {
    await open("home-queue", 712, 470);
    await browser.evaluate("(document.querySelector('[data-action=account]').click(), true)");
    await frame();
    expect(await has("[role=menu]")).toBe(true);
    await press("Escape");
    expect([await has("[role=menu]"), await has("[data-regular-panel]")]).toEqual([false, true]);
    await press("Escape");
    expect(await has("[data-regular-panel]")).toBe(false);
  });

  test("the_reason_a_song_does_not_play_is_whole_at_every_width", async () => {
    for (const [fixture, width, height] of [["youtube-beside-queue", 760, 423], ["youtube-beside-queue", 810, 423], ["youtube-beside-queue", 830, 440], ["youtube-beside-queue", 960, 530], ["playing-queue", 320, 600]] as const) {
      await open(fixture, width, height);
      const [reasons, over] = (await browser.evaluate<[number, string[]]>(`(() => {
        const all = [...document.querySelectorAll(".row__reason")];
        const crosses = (a, b) => a.right > b.left && b.right > a.left && a.bottom > b.top && b.bottom > a.top;
        return [all.length, all.filter((el) => el.scrollWidth > el.clientWidth || crosses(el.getBoundingClientRect(), el.closest(".row").querySelector(".row__remove").getBoundingClientRect())).map((el) => el.textContent)];
      })()`))!;
      expect(reasons).toBeGreaterThan(0);
      expect(over, `${fixture} ${width}`).toEqual([]);
    }
  });

  test("a_screen_reader_hears_how_the_lyrics_are", async () => {
    const said = () => browser.evaluate<[string, string]>("(() => { const e = document.querySelector('[data-lyrics-said]'); return [e.getAttribute('role'), e.textContent]; })()");
    for (const [fixture, words] of [["playing-resolving", "Procurando a letra…"], ["nolyrics", "Sem letra para esta música"], ["nolyrics-stalled", "A letra não carregou"], ["playing-column", ""]] as const) {
      await open(fixture, 380, 600);
      expect(await said()).toEqual(["status", words]);
    }
  });

  // Whatever Tab reaches, one ring: its colour, its line and its width.
  test("where_the_keyboard_is_has_one_drawing", async () => {
    const seen = new Map<string, string[]>();
    for (const [fixture, width, height] of [["playing-column", 380, 600], ["playing-queue", 380, 600], ["youtube-beside-queue", 960, 530], ["youtube-search-results", 960, 530], ["playing-wide", 820, 560], ["nolyrics-stalled", 320, 539], ["home-full-song", 712, 470], ["dock", 420, 70], ["idle", 320, 300]] as const) {
      await open(fixture, width, height);
      const first = new Set<string>();
      for (let n = 0; n < 60; n += 1) {
        await press("Tab");
        const at = await browser.evaluate<[string, string[]] | null>(`(() => {
          const a = document.activeElement;
          if (a === document.body) return null;
          a.dataset.stop ??= String(document.querySelectorAll("[data-stop]").length);
          const drawn = [a, a.closest("[data-field]"), a.querySelector(":scope > [data-ring]")].filter((el) => el && getComputedStyle(el).outlineStyle !== "none").map((el) => { const s = getComputedStyle(el); return [s.outlineStyle, s.outlineWidth, s.outlineColor].join(" "); });
          return [a.dataset.stop + " " + (a.dataset.action ?? a.className), drawn];
        })()`);
        if (at === null || first.has(at[0])) break;
        first.add(at[0]);
        expect(at[1], `${fixture}: ${at[0]}`).toHaveLength(1);
        seen.set(at[1][0]!, [...(seen.get(at[1][0]!) ?? []), `${fixture}: ${at[0]}`]);
      }
      expect(first.size, fixture).toBeGreaterThan(1);
    }
    expect([...seen.keys()]).toEqual(["solid 1px rgba(255, 255, 255, 0.72)"]); // 1.5, in whole pixels of this screen
  });

  // Letters that touch are drawn one over the other where they meet: in a see-through white, each join was a brighter blotch.
  for (const [fixture, width, height, bottom] of [["playing-arabic", 380, 600, 440], ["dock-arabic", 820, 70, 70]] as const) {
    test(`${fixture}: no join is brighter than the line it is of`, async () => {
      await open(fixture, width, height);
      // What comes in fading is read once it is there: the picture is taken a moment after the opacities are.
      await browser.evaluate("Promise.all(document.getAnimations().filter((one) => one.effect.getComputedTiming().endTime !== Infinity).map((one) => one.finished.catch(() => {}))).then(() => true)");
      const lines = await browser.evaluate<{ x: number; y: number; width: number; height: number; white: number }[]>(`(() => {
        document.head.insertAdjacentHTML("beforeend", "<style>* { text-shadow: none !important; background: none !important; mask-image: none !important; -webkit-mask-image: none !important } img, canvas, svg, .veil { visibility: hidden !important } html { background: #000 !important }</style>");
        return [...document.querySelectorAll("[data-line], .bar-line")].map((line) => {
          let white = 1;
          for (let el = line; el; el = el.parentElement) white *= Number(getComputedStyle(el).opacity);
          const text = line.querySelector("span") ?? line;
          white *= Number(getComputedStyle(text).color.match(/[\\d.]+/g)[3] ?? 1);
          const { x, y, width, height } = line.getBoundingClientRect();
          return { x, y, width, height, white };
        }).filter((line) => line.white < 0.95 && line.y >= 0 && line.y + line.height <= ${bottom});
      })()`);
      await frame();
      const picture = (await browser.send<{ data: string }>("Page.captureScreenshot", { format: "png" })).data;
      const brightest = await browser.evaluate<number[]>(`(async () => {
        const image = new Image();
        image.src = "data:image/png;base64,${picture}";
        await image.decode();
        const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
        const pen = canvas.getContext("2d");
        pen.drawImage(image, 0, 0);
        return ${JSON.stringify(lines)}.map(({ x, y, width, height }) => Math.max(...pen.getImageData(x, y, width, height).data.filter((_, i) => i % 4 === 0)));
      })()`);
      expect(lines!.length).toBeGreaterThan(0);
      for (const [index, line] of lines!.entries()) {
        expect(brightest![index]!, `line ${index}, of ${line.white}`).toBeLessThanOrEqual(Math.ceil(line.white * 255) + 2);
        expect(brightest![index]!, "the line is there").toBeGreaterThan(line.white * 255 * 0.7);
      }
    });
  }
});
