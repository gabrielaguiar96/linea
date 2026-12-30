// Origem: lyric-overlay-plus 88cc64d6:browser-extension/background.test.js
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";
import { AGREED, chromeEvent, clock, contentScripts, storageOf } from "./page.js";

const source = (file) => readFileSync(join(import.meta.dir, "..", file), "utf8");
const OWN = "chrome-extension://linea/";
const TAB = { tab: { id: 7 }, url: "https://www.youtube.com/watch?v=lineaext001" };
const PAGE = { url: `${OWN}options.html` };

function worker({ answer = async () => Response.json({ ok: true, attached: true, hideCaptions: false }), tabs = [], zoom = async () => 1, kept = AGREED, registered = [] } = {}) {
  const [requests, injected, opened, onMessage, onInstalled, storage] = [[], [], [], chromeEvent(), chromeEvent(), storageOf(kept)];
  const chrome = {
    runtime: { onMessage, onInstalled, getURL: (path) => OWN + path },
    storage,
    // With no `reload`: a page is never loaded again for the extension.
    tabs: { query: async ({ url }) => tabs.filter((tab) => url.some((match) => tab.url.startsWith(match.slice(0, -1)))), getZoom: zoom, create: ({ url }) => opened.push(url) },
    scripting: {
      executeScript: async (what) => (injected.push(what), what.target.tabId === 9 ? Promise.reject(new Error("asleep")) : []),
      getRegisteredContentScripts: async () => [...registered],
      registerContentScripts: async (scripts) => {
        if (scripts.some(({ id }) => registered.some((script) => script.id === id))) throw new Error("Duplicate script ID");
        registered.push(...JSON.parse(JSON.stringify(scripts)));
      },
      unregisterContentScripts: async ({ ids }) => void registered.splice(0, registered.length, ...registered.filter(({ id }) => !ids.includes(id))),
    },
  };
  const fetch = async (url, init) => (requests.push({ url, ...init, body: JSON.parse(init.body) }), answer(url));
  const context = vm.createContext({ chrome, fetch, AbortSignal, JSON });
  context.importScripts = (...files) => files.forEach((file) => vm.runInContext(source(file), context));
  vm.runInContext(source("background.js"), context);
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
  return { requests, send, install, storage, registered, injected, opened };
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

  test("another_program_in_the_apps_place_is_no_closed_app", async () => {
    const ask = (answer) => worker({ answer }).send({ type: "LINEA_PREFERENCES", preferences: {} }, PAGE);
    for (const other of [() => new Response("not found", { status: 404 }), () => new Response("<html>"), () => Response.json({ hello: 1 }), () => Response.json(null)]) {
      expect(await ask(async () => other())).toEqual({ taken: true });
    }
    // Nobody there, or something that is no web server: the two look the same from here.
    expect(await ask(async () => Promise.reject(new TypeError("Failed to fetch")))).toBeNull();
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

describe("the person's consent", () => {
  const PAGE_URL = `${OWN}options.html`;
  const tabs = [{ id: 7, url: "https://www.youtube.com/watch?v=lineaext001" }];

  test("without_it_the_app_is_never_asked", async () => {
    for (const kept of [{}, { consent: 0 }, { consent: 99 }]) {
      const { requests, send } = worker({ kept });
      expect(await send({ type: "LINEA_REPORT", report: { v: 1 } }, TAB)).toBeNull();
      expect(await send({ type: "LINEA_PREFERENCES", preferences: {} }, PAGE)).toBeNull();
      expect(requests).toEqual([]);
    }
  });

  test("installed_it_asks_and_puts_nothing_in_any_page", async () => {
    const it = worker({ kept: {}, tabs });
    await it.install("install");
    expect([it.opened, it.registered, it.injected]).toEqual([[PAGE_URL], [], []]);
  });

  test("the_yes_puts_the_scripts_in_the_pages_and_the_no_takes_them_out", async () => {
    const it = worker({ kept: {}, tabs });
    await it.install("install");
    await it.storage.local.set(AGREED);
    await Bun.sleep(1);
    expect(it.registered).toEqual(contentScripts);
    expect(it.injected).toHaveLength(contentScripts.length);
    await it.storage.local.remove("consent");
    await Bun.sleep(1);
    expect([it.registered, it.injected.length]).toEqual([[], contentScripts.length]);
    expect(await it.send({ type: "LINEA_REPORT", report: { v: 1 } }, TAB)).toBeNull();
    expect(it.requests).toEqual([]);
  });

  test("taken_back_the_app_hears_that_the_page_goes_and_nothing_more", async () => {
    const answers = [];
    const it = worker({ tabs, answer: () => new Promise((resolve) => answers.push(() => resolve(Response.json({ ok: true })))) });
    const now = Date.now();
    const report = { v: 1, videoId: "lineaext001", positionMs: 9_000, positionAtMs: now, pageVisible: true, windowFocused: true, geometry: { innerWidth: 800 } };
    void it.send({ type: "LINEA_REPORT", report }, TAB);
    // One the app has let go of by itself.
    void it.send({ type: "LINEA_REPORT", report: { ...report, positionAtMs: now - 2_000 } }, { ...TAB, tab: { id: 8 } });
    await Bun.sleep(1);
    expect(it.requests).toHaveLength(2);
    await it.storage.local.remove("consent");
    void it.send({ type: "LINEA_REPORT", report: { ...report, positionMs: 9_500 } }, TAB);
    await Bun.sleep(1);
    // The last one is on its way still.
    expect(it.requests).toHaveLength(2);
    answers.forEach((run) => run());
    await Bun.sleep(1);
    expect(it.requests.slice(2).map(({ url, body }) => [url, body])).toEqual([["http://127.0.0.1:17931/v1/report", { ...report, tabId: 7, pageVisible: false, windowFocused: false, geometry: null }]]);
  });

  test("the_last_word_counts_however_fast", async () => {
    const it = worker({ kept: {} });
    for (const agreed of [true, false, true, false, true]) void (agreed ? it.storage.local.set(AGREED) : it.storage.local.remove("consent"));
    await Bun.sleep(5);
    expect(it.registered).toEqual(contentScripts);
    void it.storage.local.remove("consent");
    await Bun.sleep(5);
    expect(it.registered).toEqual([]);
  });

  test("updated_it_asks_again_only_who_agreed_to_less", async () => {
    // Chrome forgets an extension's scripts as it updates it.
    for (const [kept, opened, scripts] of [[AGREED, [], contentScripts], [{}, [], []], [{ consent: -1 }, [PAGE_URL], []]]) {
      const it = worker({ kept });
      await it.install("update");
      expect([it.opened, it.registered]).toEqual([opened, scripts]);
    }
  });

  test("another_thing_the_browser_keeps_changes_nothing", async () => {
    const it = worker({ tabs });
    await it.storage.local.set({ other: 1 });
    await it.storage.sync.set({ consent: 1 });
    await Bun.sleep(1);
    expect([it.registered, it.injected]).toEqual([[], []]);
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
        contentScripts.flatMap(({ js, world }) => [7, 9, 8].map((id) => [id, world, js])),
      );
    }
  });

  test("chrome_update_injects_nothing", async () => {
    for (const reason of ["chrome_update", "shared_module_update"]) expect(await worker({ tabs }).install(reason)).toEqual([]);
  });
});

describe("the extension's page", () => {
  const messages = JSON.parse(source("_locales/en/messages.json"));

  async function options(reply, kept = {}, consent = AGREED) {
    const time = clock();
    const focused = [];
    const control = () => {
      const changed = [];
      const heading = { focus: () => focused.push(heading) };
      return { heading, checked: false, disabled: true, hidden: true, textContent: "", querySelector: () => heading, addEventListener: (_, run) => changed.push(run), press(checked) { this.checked = checked; changed.forEach((run) => run()); } };
    };
    const elements = Object.fromEntries(["attach", "hide-captions", "status", "ask", "off", "on", "agree", "decline", "review", "withdraw"].map((id) => [id, control()]));
    const asked = [];
    const storage = storageOf(consent, kept);
    const chrome = {
      i18n: { getMessage: (name) => messages[name].message, getUILanguage: () => "en" },
      runtime: { sendMessage: async (message) => (asked.push(message.preferences), reply(message.preferences)) },
      storage,
    };
    const document = { documentElement: {}, hasFocus: () => true, getElementById: (id) => elements[id], querySelectorAll: () => [] };
    const context = vm.createContext({ chrome, document, setInterval: time.setInterval });
    for (const file of ["consent.js", "options.js"]) vm.runInContext(source(file), context);
    await time.settle();
    return { ...elements, asked, storage, time, focused, view: () => ["ask", "off", "on"].filter((id) => !elements[id].hidden) };
  }

  test("it_asks_first_and_says_nothing_to_the_app_until_the_yes", async () => {
    const page = await options(() => ({ attachToVideo: true }), {}, {});
    await page.time.pass(5_000);
    expect([page.view(), page.asked, page.storage.local.all]).toEqual([["ask"], [], {}]);
    page.agree.press();
    await page.time.settle();
    expect([page.view(), page.asked, page.storage.local.all]).toEqual([["on"], [{}], AGREED]);
    // Where the press was is gone: the keyboard goes on from the new view.
    expect(page.focused.at(-1)).toBe(page.on.heading);
  });

  test("a_no_keeps_nothing_and_leaves_the_way_back", async () => {
    const page = await options(() => null, {}, {});
    page.decline.press();
    await page.time.pass(5_000);
    expect([page.view(), page.asked, page.storage.local.all]).toEqual([["off"], [], {}]);
    page.review.press();
    expect(page.view()).toEqual(["ask"]);
  });

  test("the_yes_is_taken_back_there_and_the_app_is_asked_no_more", async () => {
    const page = await options(() => ({ attachToVideo: true }));
    expect(page.view()).toEqual(["on"]);
    page.withdraw.press();
    await page.time.settle();
    const asked = page.asked.length;
    await page.time.pass(5_000);
    expect([page.view(), page.asked.length, page.storage.local.all]).toEqual([["off"], asked, {}]);
  });

  test("the_attach_switch_is_the_apps", async () => {
    let app = { attachToVideo: true };
    const page = await options((asked) => app && (app = { ...app, ...asked }));
    expect([page.attach.checked, page.attach.disabled, page.status.textContent]).toEqual([true, false, "Connected to Linea"]);
    page.attach.press(false);
    await page.time.settle();
    expect([app, page.asked.at(-1), page.storage.sync.all]).toEqual([{ attachToVideo: false }, { attachToVideo: false }, {}]);
    // Changed in the tray meanwhile.
    app = { attachToVideo: true };
    await page.time.pass(2_000);
    expect(page.attach.checked).toBe(true);
    app = null;
    await page.time.pass(2_000);
    expect([page.attach.disabled, page.status.textContent]).toEqual([true, messages.notFound.message]);
    app = { taken: true };
    await page.time.pass(2_000);
    expect([page.attach.disabled, page.status.textContent]).toEqual([true, messages.portTaken.message]);
    app = { attachToVideo: true };
    await page.time.pass(2_000);
    expect([page.attach.disabled, page.status.textContent]).toEqual([false, "Connected to Linea"]);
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
    expect(page.storage.sync.all).toEqual({ hideCaptions: true });
  });
});
