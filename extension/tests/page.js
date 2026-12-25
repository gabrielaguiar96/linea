// A page as the extension's scripts meet it, with a clock the test moves: no browser, no network.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";

const HERE = join(import.meta.dir, "..");
export const manifest = JSON.parse(readFileSync(join(HERE, "manifest.json"), "utf8"));
const listed = vm.createContext({});
vm.runInContext(readFileSync(join(HERE, "content-scripts.js"), "utf8"), listed);
/** Of this world's own kind, for `toEqual`. */
export const contentScripts = JSON.parse(JSON.stringify(listed.__linea.contentScripts));
export const [PAGE_WORLD, CONTENT] = ["MAIN", "ISOLATED"].map((world) => contentScripts.find((entry) => entry.world === world).js);
export const AGREED = { consent: 1 };

/** Something with listeners. */
export function target() {
  const listeners = [];
  return {
    listeners,
    addEventListener: (type, run) => listeners.push([type, run]),
    removeEventListener: (type, run) => {
      const at = listeners.findIndex(([t, r]) => t === type && r === run);
      if (at >= 0) listeners.splice(at, 1);
    },
    fire: (type, event = {}) => listeners.filter(([t]) => t === type).forEach(([, run]) => run(event)),
  };
}

/** One of Chrome's events. */
export function chromeEvent() {
  const listeners = new Set();
  return { listeners, addListener: (run) => listeners.add(run), removeListener: (run) => listeners.delete(run), fire: (...args) => [...listeners].map((run) => run(...args)) };
}

/** Chrome's storage, as what has `kept` in the browser's own area and `synced` in the one it takes elsewhere. */
export function storageOf(kept = {}, synced = {}) {
  const onChanged = chromeEvent();
  const area = (name, all) => ({
    all,
    get: async (defaults) => ({ ...defaults, ...all }),
    set: async (values) => {
      Object.assign(all, values);
      onChanged.fire(Object.fromEntries(Object.entries(values).map(([key, newValue]) => [key, { newValue }])), name);
    },
    remove: async (key) => {
      delete all[key];
      onChanged.fire({ [key]: {} }, name);
    },
  });
  return { local: area("local", { ...kept }), sync: area("sync", { ...synced }), onChanged };
}

export function clock(startMs = 1_800_000_000_000) {
  let [now, id] = [startMs, 0];
  const due = new Map();
  const add = (run, ms, every) => (due.set((id += 1), { at: now + ms, run, every }), id);
  /** What the promises that are done have to do. */
  const settle = async () => {
    for (let i = 0; i < 20; i += 1) await Promise.resolve();
  };
  return {
    due,
    now: () => now,
    setTimeout: (run, ms = 0) => add(run, ms, null),
    setInterval: (run, ms) => add(run, ms, ms),
    clear: (timer) => due.delete(timer),
    settle,
    async pass(ms) {
      const end = now + ms;
      for (;;) {
        await settle();
        const [next] = [...due].filter(([, timer]) => timer.at <= end).sort((a, b) => a[1].at - b[1].at);
        if (!next) break;
        const [timer, { at, run, every }] = next;
        now = at;
        if (every === null) due.delete(timer);
        else due.get(timer).at = at + every;
        run();
      }
      now = end;
      await settle();
    },
  };
}

export function video({ x = 24, y = 56, width = 1280, height = 720, ...over } = {}) {
  return { currentTime: 42.25, duration: 215.5, paused: false, ended: false, playbackRate: 1, getBoundingClientRect: () => ({ x, y, width, height }), ...over };
}

export const YOUTUBE = "https://www.youtube.com/watch?v=lineaext001";

/** A tab at `url`. `select` is what the page has by CSS selector; `reply` answers the extension's messages. */
export function page({ url = YOUTUBE, videos = [video()], select = {}, session = { title: "the cure", artist: "OliviaRodrigoVEVO" }, details, reply = () => null, kept = {}, consent = AGREED } = {}) {
  const time = clock();
  const matching = (selector) => Object.entries(select).flatMap(([name, element]) => (selector.split(",").includes(name) ? [element].flat() : []));
  const added = new Map();
  const [window, document] = [target(), target()];
  const sent = [];
  const storage = storageOf(consent, kept);
  const posted = [];
  Object.assign(window, { screenX: 100, screenY: 50, outerWidth: 1440, outerHeight: 900, innerWidth: 1424, innerHeight: 760, devicePixelRatio: 2, postMessage: (data, origin) => posted.push({ data, origin }) });
  Object.assign(document, {
    visibilityState: "visible",
    fullscreenElement: null,
    hasFocus: () => true,
    querySelector: (selector) => matching(selector)[0] ?? null,
    querySelectorAll: (selector) => (selector === "video" ? videos : matching(selector)),
    getElementById: (id) => added.get(id) ?? select[`#${id}`] ?? null,
    createElement: () => ({ remove() { added.delete(this.id); } }),
    documentElement: { append: (element) => added.set(element.id, element) },
  });
  class PageDate extends Date {
    static now() {
      return time.now();
    }
  }
  const sandbox = {
    window, document, URL, screen: { availLeft: 0, availTop: 25, availWidth: 1512, availHeight: 900 }, location: new URL(url), navigator: { mediaSession: { metadata: session } }, Date: PageDate, console,
    setTimeout: time.setTimeout, setInterval: time.setInterval, clearTimeout: time.clear, clearInterval: time.clear,
    requestAnimationFrame: (run) => time.setTimeout(run, 16),
    chrome: { runtime: { id: "linea", sendMessage: async (message) => (sent.push(structuredClone(message)), reply(message)) }, storage },
  };
  const context = vm.createContext(sandbox);
  const load = (files) => files.forEach((file) => vm.runInContext(readFileSync(join(HERE, file), "utf8"), context, { filename: file }));
  /** The page's own script says what its player has. */
  const from = (said) => ({ source: window, data: { type: "LINEA_VIDEO_DETAILS", details: said } });
  const tell = (said) => window.fire("message", from(said));
  return {
    window, document, sandbox, time, sent, posted, added, storage, videos, tell,
    load: (files = CONTENT) => {
      load(files);
      // Before the scripts listen, which they do once they know of the consent.
      if (details) sandbox.__linea?.player.handlePageMessage(from(details));
      return sandbox.__linea;
    },
    reports: () => sent.map((message) => message.report),
    goTo: (to) => (sandbox.location = new URL(to)),
  };
}

export const DETAILS = { videoId: "lineaext001", title: "the cure", author: "Olivia Rodrigo", lengthSeconds: 215 };
