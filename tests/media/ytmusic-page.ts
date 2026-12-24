// The page Linea steers, in a DOM with its own clock: the fake YouTube Music (ytmusic-fake-page.js) with Linea's
// script (src-tauri/src/ytmusic/page.js) in it, and the Rust side's part, which is to read it every 250 ms and to
// ask again when it says so.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FakeDom, type FakeElement } from "./fake-dom";
import { innertubeAnswer, PAGE_DEFAULTS, pageConfig, pageData, type PageOptions, type Sound } from "./ytmusic-fake";

const PAGE_JS = readFileSync(join(import.meta.dir, "../../src-tauri/src/ytmusic/page.js"), "utf8");
const FAKE_JS = readFileSync(join(import.meta.dir, "ytmusic-fake-page.js"), "utf8");
export const ORIGIN = "https://music.youtube.com";
export const POLL_MS = 250;

export interface Song {
  loadId: number;
  videoId: string;
  state: number;
  ad: boolean;
  timeS: number;
  durationS: number | null;
  rate: number;
  ends: number;
  failures: number;
  status: string | null;
  title: string | null;
  author: string | null;
  clip: boolean | null;
  frame: boolean;
}

export interface Snapshot {
  atMs: number;
  ready: boolean;
  signedIn: boolean;
  online: boolean;
  only: boolean;
  song: Song | null;
  again: string | null;
  gaveUp: string | null;
}

export interface Answer {
  state: "waiting" | "done" | "failed";
  signedIn?: boolean;
  answer?: any;
}

/** `window.__linea`. */
export interface Linea {
  snapshot: () => Snapshot;
  load: (id: string, play: boolean, startMs: number, loadId: number) => void;
  again: (loadId: number) => void;
  play: () => void;
  pause: () => void;
  seek: (ms: number) => void;
  stop: () => void;
  only: (on: boolean, radius: number) => void;
  home: (again: boolean) => number;
  radio: (id: string) => number;
  open: (id: string) => number;
  answers: (n: number) => Answer;
}

export interface PlayerCall {
  name: string;
  gesture: boolean;
  videoId?: string;
  startSeconds?: number;
  seconds?: number;
}

export interface Page {
  dom: FakeDom;
  window: Record<string, any>;
  linea: Linea;
  player: FakeElement & Record<string, any>;
  /** What the script asked of the player, and whether from the app's own `eval`. */
  calls: PlayerCall[];
  sounds: Sound[];
  /** Every reading of the last `run`s. */
  read: Snapshot[];
  /** The InnerTube calls: what for, and with the cookies or not. */
  requests: { path: string; body: any; credentials: string | undefined }[];
  network: { down: boolean; online: boolean };
  /** Runs `ask` as the app's `eval` does: with the person's gesture. */
  eval: <T>(ask: (linea: Linea) => T) => T;
  /** `ms` go by, with a reading every 250 ms and what it asks for done. */
  run: (ms: number, engine?: boolean) => Promise<void>;
  /** Runs until a reading passes, and gives it. */
  until: (what: string, passes: (snapshot: Snapshot) => boolean, limitMs?: number) => Promise<Snapshot>;
  last: () => Snapshot;
}

export async function openPage(options: Partial<PageOptions> = {}, script = true, origin = ORIGIN): Promise<Page> {
  const dom = new FakeDom();
  const given = { ...PAGE_DEFAULTS, ...options };
  const network = { down: false, online: true };
  const requests: Page["requests"] = [];
  const openedAt = dom.now;
  let gesture = false;
  const fake = { ...pageData(given, origin, false), gesture: () => gesture, calls: [] as PlayerCall[], sounds: [] as Sound[] };
  const navigator = { get onLine() { return network.online; } };
  const fetch = async (path: string, init: { body?: string; credentials?: string } = {}) => {
    if (network.down) throw new TypeError("Failed to fetch");
    if (path === "/fake/stream") return { ok: true };
    const body = JSON.parse(init.body ?? "{}");
    requests.push({ path: path.split("?")[0], body, credentials: init.credentials });
    if (window.ytmusicFakeAnswer) return window.ytmusicFakeAnswer;
    const signedIn = given.signedIn && init.credentials !== "omit";
    if (signedIn && path.includes("/browse") && dom.now - openedAt < given.silentMs) return new Promise(() => {});
    const answer = innertubeAnswer(path.split("?")[0], body, signedIn, origin);
    const response = { ok: answer !== null, json: async () => structuredClone(answer), clone: () => response };
    return response;
  };
  const config = pageConfig(given.signedIn);
  const globals = { ...dom.globals(), navigator };
  const window: Record<string, any> = {
    ...globals,
    location: { origin },
    __LINEA_ORIGIN: ORIGIN,
    fetch,
    ytcfg: { get: (key: string) => config[key] },
    ytmusicFake: fake,
  };
  window.window = window.top = window;
  // A page's globals are its window's: `fetch` is whatever the window has by then.
  const scope = { ...globals, window, location: window.location, fetch: (...args: unknown[]) => window.fetch(...args) };
  const inject = (source: string) => new Function(...Object.keys(scope), source)(...Object.values(scope));
  if (script) inject(PAGE_JS);
  inject(FAKE_JS);
  const read: Snapshot[] = [];
  const page: Page = {
    dom,
    window,
    linea: window.__linea,
    player: dom.root.querySelector("#movie_player") as Page["player"],
    calls: fake.calls,
    sounds: fake.sounds,
    read,
    requests,
    network,
    eval: (ask) => {
      gesture = true;
      try {
        return ask(window.__linea);
      } finally {
        gesture = false;
      }
    },
    run: async (ms, engine = true) => {
      for (let left = ms; left > 0; left -= POLL_MS) {
        await dom.advance(Math.min(left, POLL_MS));
        if (!engine) continue;
        // As it reaches the Rust side: JSON.
        const snapshot: Snapshot = JSON.parse(JSON.stringify(page.eval((linea) => linea.snapshot())));
        read.push(snapshot);
        if (snapshot.again) page.eval((linea) => linea.again(snapshot.song!.loadId));
      }
    },
    until: async (what, passes, limitMs = 60_000) => {
      for (let waited = 0; waited < limitMs; waited += POLL_MS) {
        await page.run(POLL_MS);
        if (passes(page.last())) return page.last();
      }
      throw new Error(`${what}: not in ${limitMs} ms; last ${JSON.stringify(page.last())}`);
    },
    last: () => read[read.length - 1],
  };
  return page;
}
