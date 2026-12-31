// The page Linea steers, in a DOM with its own clock: the fake YouTube Music (ytmusic-fake-page.js) with Linea's
// script (src-tauri/src/ytmusic/page.js) in it, and the Rust side's part, which is to read it every 250 ms and to
// ask again when it says so.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FakeEvent, FakeDom, type FakeElement } from "./fake-dom";
import { innertubeAnswer, innertubeBody, isSilentAtFirst, PAGE_DEFAULTS, pageConfig, pageData, type PageOptions, type Ratings, type Sound } from "./ytmusic-fake";

const sourceOf = (name: string) => readFileSync(join(import.meta.dir, "../../src-tauri/src/ytmusic", name), "utf8");
/** Linea's script as the app injects it (`SCRIPT` in src-tauri/src/ytmusic/mod.rs). */
export const PAGE_JS = `(() => {\n"use strict";\n${sourceOf("song.js")}${sourceOf("picture.js")}${sourceOf("page.js")}${sourceOf("audio.js")}})();\n`;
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
  picture: [number, number] | null;
  frame: boolean;
}

export interface Snapshot {
  atMs: number;
  ready: boolean;
  signedIn: boolean;
  online: boolean;
  only: boolean;
  volume: { told: number; now: number } | null;
  song: Song | null;
  again: string | null;
  gaveUp: string | null;
  keys: string[];
}

export interface Answer {
  state: "waiting" | "done" | "failed";
  signedIn?: boolean;
  answer?: any;
  /** Of `home` and `more`: whether there are shelves still to ask for. */
  more?: boolean;
}

/** A piece of the song's audio, and what it comes in (`Heard` in audio.rs). */
export interface Piece {
  stream: number;
  mime: string;
  at: number;
  offsetMs: number;
  mode: string;
  restart: boolean;
  nowId: string;
  nowAd: boolean;
  bytes: string;
}
export interface Heard {
  shut: string | null;
  last: { stream: number; over: boolean } | null;
  parts: Piece[];
}

/** The browser's, as far as the page and the copy go. */
export class FakeSourceBuffer {
  timestampOffset = 0;
  mode = "segments";
  /** What it was given, and by how many arguments. */
  given: unknown[][] = [];
  refuses: Error | null = null;
  appendBuffer(...args: unknown[]) {
    if (this.refuses) throw this.refuses;
    this.given.push(args);
    return "the browser's";
  }
  abort() {}
  changeType(_mime: string) {}
  get buffered(): never {
    throw new DOMException("out of its source", "InvalidStateError");
  }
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
  anew: () => void;
  renew: () => void;
  volume: (percent: number) => void;
  fade: (ms: number) => void;
  prepare: (id: string) => void;
  audio: (load: number, n: number, at: number | null, most: number, pieces: number) => Heard | null;
  only: (on: boolean, corners: [number, number, number, number], clip: boolean) => void;
  home: (again: boolean) => number;
  more: () => number;
  radio: (id: string) => number;
  open: (id: string) => number;
  pairs: (ids: string[]) => number;
  rating: (id: string) => number;
  rate: (id: string, rating: string) => number;
  answers: (n: number) => Answer;
}

export interface Shown {
  title: string;
  artist: string;
  album: string;
}

export interface PlayerCall {
  name: string;
  gesture: boolean;
  videoId?: string;
  startSeconds?: number;
  seconds?: number;
  range?: [string, string];
  percent?: number;
}

/** The page's own store, as far as it is used: what one page leaves in it the next one finds. */
export class FakeStorage {
  readonly #kept = new Map<string, string>();
  getItem = (key: string) => this.#kept.get(key) ?? null;
  setItem = (key: string, value: string) => void this.#kept.set(key, value);
  removeItem = (key: string) => void this.#kept.delete(key);
}

export interface Page {
  dom: FakeDom;
  window: Record<string, any>;
  linea: Linea;
  player: FakeElement & Record<string, any>;
  /** What the script asked of the player, and whether from the app's own `eval`. */
  calls: PlayerCall[];
  sounds: Sound[];
  /** What the system was given to show as playing, in order. */
  shown: (Shown | null)[];
  /** Every reading of the last `run`s. */
  read: Snapshot[];
  /** What the account thinks of each video, as YouTube Music has it. */
  ratings: Ratings;
  /** The InnerTube calls: what for, and with the cookies or not. */
  requests: { path: string; body: any; token: string | null; credentials: string }[];
  /** What the page's own `fetch` was called with, as it was, and whether its body was still to be read. */
  sent: { args: unknown[]; whole: boolean }[];
  network: { down: boolean; online: boolean };
  /** Runs `ask` as the app's `eval` does: with the person's gesture. */
  eval: <T>(ask: (linea: Linea) => T) => T;
  /** `ms` go by, with a reading every 250 ms and what it asks for done. */
  run: (ms: number, engine?: boolean) => Promise<void>;
  /** Runs until a reading passes, and gives it. */
  until: (what: string, passes: (snapshot: Snapshot) => boolean, limitMs?: number) => Promise<Snapshot>;
  last: () => Snapshot;
}

/** A response as a browser has it: read once, and with no copy to take after that. */
export function jsonResponse(body: unknown) {
  let used = false;
  const use = () => {
    if (used) throw new TypeError("body already used");
  };
  return {
    ok: body !== null,
    json: async () => (use(), (used = true), structuredClone(body)),
    clone: () => (use(), jsonResponse(body)),
  };
}

export async function openPage(options: Partial<PageOptions> = {}, script = true, origin = ORIGIN, framed = false, browser: Record<string, unknown> = {}): Promise<Page> {
  const dom = new FakeDom();
  const given = { ...PAGE_DEFAULTS, ...options };
  const network = { down: false, online: true };
  const requests: Page["requests"] = [];
  const sent: Page["sent"] = [];
  const openedAt = dom.now;
  const homeMs = [...given.homeMs];
  const ratings: Ratings = new Map();
  /** A request that is called off is over at once. */
  const orCalledOff = <T,>(signal: AbortSignal | null | undefined, work: T | Promise<T>) =>
    new Promise<T>((resolve, reject) => {
      const off = () => reject(new DOMException("The operation was aborted.", "AbortError"));
      if (signal?.aborted) off();
      signal?.addEventListener("abort", off);
      Promise.resolve(work).then(resolve, reject);
    });
  let gesture = false;
  const fake = { ...pageData(given, origin, false), gesture: () => gesture, calls: [] as PlayerCall[], sounds: [] as Sound[] };
  /** The browser's: what is set on it is what the system shows. */
  class MediaSession {
    #shown: PageMetadata | null = null;
    get metadata() {
      return this.#shown;
    }
    set metadata(metadata) {
      this.#shown = metadata;
      shown.push(metadata && { ...metadata });
    }
  }
  class PageMetadata {
    title: string;
    artist: string;
    album: string;
    constructor({ title = "", artist = "", album = "" }: Partial<Shown> = {}) {
      [this.title, this.artist, this.album] = [title, artist, album];
    }
  }
  const shown: Page["shown"] = [];
  const navigator = { get onLine() { return network.online; }, mediaSession: new MediaSession() };
  /** The page's own `Request`: an address is of the page. */
  class PageRequest extends Request {
    readonly #credentials: RequestCredentials;
    constructor(input: string | Request, init?: RequestInit) {
      super(typeof input === "string" ? new URL(input, origin) : input, init);
      this.#credentials = init?.credentials ?? "same-origin";
    }
    /** Bun's own always says "include". */
    get credentials() {
      return this.#credentials;
    }
    clone() {
      return new PageRequest(super.clone() as Request, { credentials: this.#credentials });
    }
    blob() {
      return dom.waitFor(super.blob());
    }
  }
  /** Reading a body takes no time of the page's clock. */
  class PageResponse extends Response {
    json() {
      return dom.waitFor(super.json());
    }
    arrayBuffer() {
      return dom.waitFor(super.arrayBuffer());
    }
  }
  const fetch = async (...args: [string | Request, RequestInit?]) => {
    const [input, init] = args;
    const whole = !(input as Request).bodyUsed && !(init?.body instanceof ReadableStream && init.body.locked);
    sent.push({ args, whole });
    return orCalledOff(init?.signal ?? (input as Request).signal, (await dom.waitFor(answerTo(input, init)))());
  };
  const answerTo = async (input: string | Request, init?: RequestInit) => {
    if (network.down) throw new TypeError("Failed to fetch");
    if (input === "/fake/stream") return () => ({ ok: true });
    const request = new PageRequest(input, init);
    const { pathname, searchParams } = new URL(request.url);
    const token = searchParams.get("continuation");
    const { context, ...asked } = await innertubeBody(request);
    // The context only of what Linea asks for itself: the page's own is the page's.
    requests.push({ path: pathname, body: request.credentials === "omit" ? { context, ...asked } : asked, token, credentials: request.credentials });
    if (window.ytmusicFakeAnswer) return () => window.ytmusicFakeAnswer;
    const signedIn = given.signedIn && request.credentials !== "omit";
    if (signedIn && isSilentAtFirst(pathname, asked) && dom.now - openedAt < given.silentMs) return () => new Promise(() => {});
    const answer = innertubeAnswer(pathname, asked, signedIn, origin, token, ratings);
    const ms = pathname.endsWith("/browse") && token === null ? (homeMs.shift() ?? 0) : 0;
    return async () => {
      if (ms > 0) await new Promise<void>((resolve) => dom.globals(true).setTimeout(resolve, ms));
      return jsonResponse(answer);
    };
  };
  const config = pageConfig(given.signedIn);
  // Of its own page: what the script puts on their classes is not the next one's.
  class SourceBuffer extends FakeSourceBuffer {}
  for (const name of ["appendBuffer", "abort", "changeType"] as const) Object.defineProperty(SourceBuffer.prototype, name, { value: FakeSourceBuffer.prototype[name], writable: true, configurable: true });
  class MediaSource {
    addSourceBuffer(_mime: string) {
      return new SourceBuffer();
    }
  }
  class ManagedMediaSource extends MediaSource {} // as in WebKit
  class MediaSourceHandle {}
  const globals = { ...dom.globals(), MediaSource, ManagedMediaSource, SourceBuffer, MediaSourceHandle, navigator, MouseEvent: FakeEvent, MediaMetadata: PageMetadata, Request: PageRequest, Response: PageResponse, innerWidth: 480, innerHeight: 270, devicePixelRatio: 1, localStorage: new FakeStorage(), ...browser };
  const window: Record<string, any> = {
    ...globals,
    location: { origin },
    __LINEA_ORIGIN: ORIGIN,
    fetch,
    ytcfg: { get: (key: string) => config[key] },
    ytmusicFake: fake,
  };
  const events = new EventTarget();
  for (const name of ["addEventListener", "dispatchEvent"] as const) window[name] = events[name].bind(events);
  window.window = window;
  window.top = framed ? {} : window;
  window.scrollTo = () => {};
  // A page's globals are its window's: `fetch` is whatever the window has by then.
  const scope = { ...globals, window, location: window.location, fetch: (...args: unknown[]) => window.fetch(...args) };
  const inject = (source: string, globals: object) => new Function(...Object.keys(globals), source)(...Object.values(globals));
  if (script) inject(PAGE_JS, scope);
  const { setTimeout, setInterval } = dom.globals(true);
  inject(FAKE_JS, { ...scope, setTimeout, setInterval });
  const read: Snapshot[] = [];
  const page: Page = {
    dom,
    window,
    linea: window.__linea,
    player: dom.root.querySelector("#movie_player") as Page["player"],
    calls: fake.calls,
    sounds: fake.sounds,
    shown,
    read,
    ratings,
    requests,
    sent,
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
