// Origem: lyric-overlay-plus 88cc64d6:browser-extension/background.test.js
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";
import { chromeEvent, clock, manifest } from "./page.js";

const source = (file) => readFileSync(join(import.meta.dir, "..", file), "utf8");
const OWN = "chrome-extension://linea/";
const TAB = { tab: { id: 7 }, url: "https://www.youtube.com/watch?v=lineaext001" };
const PAGE = { url: `${OWN}options.html` };

function worker({ answer = async () => Response.json({ ok: true, attached: true, hideCaptions: false }), tabs = [], zoom = async () => 1 } = {}) {
  const [requests, injected, onMessage, onInstalled] = [[], [], chromeEvent(), chromeEvent()];
  const chrome = {
    runtime: { onMessage, onInstalled, getURL: (path) => OWN + path, getManifest: () => manifest },
    // With no `reload`: a page is never loaded again for the extension.
    tabs: { query: async ({ url }) => tabs.filter((tab) => url.some((match) => tab.url.startsWith(match.slice(0, -1)))), getZoom: zoom },
    scripting: { executeScript: async (what) => (injected.push(what), what.target.tabId === 9 ? Promise.reject(new Error("asleep")) : []) },
  };
  const fetch = async (url, init) => (requests.push({ url, ...init, body: JSON.parse(init.body) }), answer(url));
  vm.runInNewContext(source("background.js"), { chrome, fetch, AbortSignal, JSON });
  /** What the sender gets; `undefined` when nobody took the message. */
  const send = (message, sender) =>
    new Promise((resolve) => {
      if (!onMessage.fire(message, sender, resolve).includes(true)) resolve(undefined);
    });
  const install = async (reason) => {
    onInstalled.fire({ reason });
    await Bun.sleep(1);
    return injected;
  };
  return { requests, send, install };
}

describe("the way to the app", () => {
  test("background_posts_json_with_the_tab_id", async () => {
    const { requests, send } = worker();
    expect(await send({ type: "LINEA_REPORT", report: { v: 1, videoId: "lineaext001", tabId: 99 } }, TAB)).toEqual({ ok: true, attached: true, hideCaptions: false });
    expect(requests).toMatchObject([{ url: "http://127.0.0.1:17931/v1/report", method: "POST", headers: { "Content-Type": "application/json" }, body: { v: 1, videoId: "lineaext001", tabId: 7 } }]);
  });

  test("the_geometry_goes_with_the_tabs_zoom", async () => {
    const asked = [];
    const { requests, send } = worker({ zoom: async (tab) => (asked.push(tab), 1.5) });
    await send({ type: "LINEA_REPORT", report: { v: 1, geometry: { innerWidth: 800 } } }, TAB);
    await send({ type: "LINEA_REPORT", report: { v: 1, geometry: null } }, TAB);
    expect(requests.map(({ body }) => body.geometry)).toEqual([{ innerWidth: 800, zoom: 1.5, pageAt: null }, null]);
    expect(asked).toEqual([7]);
  });

  test("of_the_pointer_only_where_the_page_starts_leaves_the_browser", async () => {
    const { requests, send } = worker({ zoom: async () => 1.25 });
    await send({ type: "LINEA_REPORT", report: { v: 1, geometry: { innerWidth: 805, pointer: { x: 681, y: 369, clientX: 239.2, clientY: 180.8 } } } }, TAB);
    expect(requests[0].body.geometry).toEqual({ innerWidth: 805, zoom: 1.25, pageAt: { x: 382, y: 143 } });
  });

  test("a_tab_gone_meanwhile_says_nothing", async () => {
    const { requests, send } = worker({ zoom: () => Promise.reject(new Error("No tab with id: 7.")) });
    expect(await send({ type: "LINEA_REPORT", report: { v: 1, geometry: { innerWidth: 800 } } }, TAB)).toBeNull();
    expect(requests).toEqual([]);
  });

  test("a_closed_app_or_a_refusal_is_no_answer", async () => {
    const refuse = (answer) => worker({ answer }).send({ type: "LINEA_REPORT", report: {} }, TAB);
    expect(await refuse(async () => Promise.reject(new TypeError("Failed to fetch")))).toBeNull();
    expect(await refuse(async () => new Response("", { status: 422 }))).toBeNull();
  });

  test("the_preference_is_only_the_extensions_page_to_ask", async () => {
    const { requests, send } = worker({ answer: async () => Response.json({ attachToVideo: false }) });
    const message = { type: "LINEA_PREFERENCES", preferences: { attachToVideo: false } };
    expect(await send(message, TAB)).toBeUndefined();
    expect(requests).toEqual([]);
    // In a tab of its own it is still the extension's.
    for (const sender of [PAGE, { ...PAGE, tab: { id: 3 } }]) expect(await send(message, sender)).toEqual({ attachToVideo: false });
    expect(requests[0]).toMatchObject({ url: "http://127.0.0.1:17931/v1/preferences", body: { attachToVideo: false } });
  });

  test("no_control_listener_exists", async () => {
    const { requests, send } = worker();
    for (const type of ["LYRIC_OVERLAY_MEDIA_CONTROL", "media-control", undefined]) {
      for (const sender of [TAB, PAGE]) expect(await send({ type }, sender)).toBeUndefined();
    }
    expect(await send(null, TAB)).toBeUndefined();
    expect(await send({ type: "LINEA_REPORT", report: {} }, PAGE)).toBeUndefined();
    expect(requests).toEqual([]);
  });
});

describe("tabs already open", () => {
  const tabs = [
    { id: 7, url: "https://www.youtube.com/watch?v=lineaext001" },
    { id: 9, url: "https://www.youtube.com/" },
    { id: 8, url: "https://music.youtube.com/" },
    { id: 5, url: "https://example.org/" },
  ];

  test("install_injects_into_open_youtube_tabs", async () => {
    for (const reason of ["install", "update"]) {
      const injected = await worker({ tabs }).install(reason);
      expect(injected.map(({ target, world, files }) => [target.tabId, world, files])).toEqual(
        manifest.content_scripts.flatMap(({ js, world }) => [7, 9, 8].map((id) => [id, world ?? "ISOLATED", js])),
      );
    }
  });

  test("chrome_update_injects_nothing", async () => {
    for (const reason of ["chrome_update", "shared_module_update"]) expect(await worker({ tabs }).install(reason)).toEqual([]);
  });
});

describe("the extension's page", () => {
  const messages = JSON.parse(source("_locales/en/messages.json"));

  async function options(reply, kept = {}) {
    const time = clock();
    const control = () => {
      const changed = [];
      return { checked: false, disabled: true, textContent: "", addEventListener: (_, run) => changed.push(run), press(checked) { this.checked = checked; changed.forEach((run) => run()); } };
    };
    const elements = { attach: control(), "hide-captions": control(), status: control() };
    const [asked, stored] = [[], []];
    const chrome = {
      i18n: { getMessage: (name) => messages[name].message, getUILanguage: () => "en" },
      runtime: { sendMessage: async (message) => (asked.push(message.preferences), reply(message.preferences)) },
      storage: { sync: { get: async (defaults) => ({ ...defaults, ...kept }), set: async (value) => stored.push(value) } },
    };
    const document = { documentElement: {}, getElementById: (id) => elements[id], querySelectorAll: () => [] };
    vm.runInNewContext(source("options.js"), { chrome, document, setInterval: time.setInterval });
    await time.settle();
    return { ...elements, asked, stored, time };
  }

  test("the_attach_switch_is_the_apps", async () => {
    let app = { attachToVideo: true };
    const page = await options((asked) => app && (app = { ...app, ...asked }));
    expect([page.attach.checked, page.attach.disabled, page.status.textContent]).toEqual([true, false, "Connected to Linea"]);
    page.attach.press(false);
    await page.time.settle();
    expect([app, page.asked.at(-1), page.stored]).toEqual([{ attachToVideo: false }, { attachToVideo: false }, []]);
    // Changed in the tray meanwhile.
    app = { attachToVideo: true };
    await page.time.pass(2_000);
    expect(page.attach.checked).toBe(true);
    app = null;
    await page.time.pass(2_000);
    expect([page.attach.disabled, page.status.textContent]).toEqual([true, messages.notFound.message]);
  });

  test("an_answer_older_than_the_press_is_not_shown", async () => {
    const answers = [];
    const page = await options(() => new Promise((resolve) => answers.push(resolve)));
    page.attach.press(false);
    answers[1]({ attachToVideo: false });
    answers[0]({ attachToVideo: true });
    await page.time.settle();
    expect([page.attach.checked, page.attach.disabled]).toEqual([false, false]);
  });

  test("the_captions_switch_is_the_browsers", async () => {
    const page = await options(() => null, { hideCaptions: false });
    expect(page["hide-captions"].checked).toBe(false);
    page["hide-captions"].press(true);
    expect(page.stored).toEqual([{ hideCaptions: true }]);
  });
});
