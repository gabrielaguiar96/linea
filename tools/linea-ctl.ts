#!/usr/bin/env bun
// Control CLI for a development build of Linea (`--features control`). Prints JSON on stdout.
//
//   linea-ctl state
//   linea-ctl fake --title T --artist A --duration MS --position MS [--paused] [--audio FILE]
//     --audio: the sync's audio for this track (with LINEA_SYNC_OFFLINE=1); without it, none
//   linea-ctl fake --clear
//   linea-ctl action play|pause|next|previous|seek MS
//   linea-ctl dom
//   linea-ctl window [--size WxH | --hide | --minimize]
//     (--hide: the close button's path; --minimize: as the person's minimize, which the app only sees
//     by watching the window)
//   linea-ctl click SELECTOR
//   linea-ctl eval EXPRESSION        (debugging: the value as a string)
//   linea-ctl wait --state found|not-found|retrying|loading|idle [--timeout MS]
//   linea-ctl wait --player playing|paused|ended|idle|failed [--timeout MS]
//   linea-ctl player search QUERY
//   linea-ctl player add --id ID --title T --channel C --duration MS [--thumbnail URL] [--song] [--next]
//     (a search result, as the page sends it: the app makes the queue item)
//   linea-ctl player choose --id ID --title T --channel C --duration MS [--thumbnail URL] [--song]
//     (a result chosen in the regular window's search: the system player paused if it plays, the
//     YouTube mode opened, the result played)
//   linea-ctl player play N | remove N | move FROM TO | clear
//   linea-ctl player open | leave
//   linea-ctl player audio VIDEO_ID FILE   (the sync's audio for that video, with LINEA_SYNC_OFFLINE=1)
//   linea-ctl premium state
//   linea-ctl premium fakes --start URL --home URL [--sites URL,URL]
//     (the tray's sign-in on other ends: the account page it opens and the home that ends it; its
//     sign-out also removes these sites' data)
//   linea-ctl premium echo URL   (a cookie echo framed in the player's frame page, beside YouTube's)
//   linea-ctl premium sign-in-test [--hold-built] [--skip-navigate]
//     (faults for the next sign-in windows: hold the construction right after build() returned; leave
//     the window on about:blank. A flag left out is off)
//   linea-ctl tray toggle|youtube|sign-in|sign-out|quit
//     (the tray's item, run as its menu runs it: on the main thread; answers once that returned)
//
// Port: $LINEA_CONTROL_PORT (default 47900).

import { resolve } from "node:path";

const PREFIX = "/__linea_control/";

export interface ControlRequest {
  method: "GET" | "POST";
  path: string;
  body?: unknown;
}

function flags(args: string[]): Record<string, string | true> {
  const out: Record<string, string | true> = {};
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (!arg.startsWith("--")) throw new Error(`unexpected argument ${arg}`);
    const next = args[i + 1];
    if (next === undefined || next.startsWith("--")) out[arg.slice(2)] = true;
    else {
      out[arg.slice(2)] = next;
      i += 1;
    }
  }
  return out;
}

function required(f: Record<string, string | true>, name: string): string {
  const value = f[name];
  if (typeof value !== "string") throw new Error(`--${name} is required`);
  return value;
}

/** A whole, non-negative number, or an error naming `what`. */
function count(value: string | undefined, what: string): number {
  if (value === undefined || !/^\d+$/.test(value)) throw new Error(`${what} must be a whole number`);
  return Number(value);
}

const PLAYER_STATUSES = ["playing", "paused", "ended", "idle", "failed"];

/** A search result, as the page sends it: the app makes the queue item. `--song` marks a song
 *  (YouTube Music's art track); a video otherwise. */
function searchResult(f: Record<string, string | true>) {
  return {
    videoId: required(f, "id"),
    title: required(f, "title"),
    channel: required(f, "channel"),
    durationMs: count(required(f, "duration"), "--duration"),
    thumbnailUrl: typeof f.thumbnail === "string" ? f.thumbnail : null,
    kind: f.song === true ? "song" : "video",
  };
}

function playerRequest(args: string[]): ControlRequest {
  const [sub, ...rest] = args;
  const post = (path: string, body: unknown): ControlRequest => ({ method: "POST", path: `${PREFIX}player/${path}`, body });
  switch (sub) {
    case "search": {
      const query = rest.join(" ").trim();
      if (!query) throw new Error("player search needs a query");
      return post("search", { query });
    }
    case "add": {
      const f = flags(rest);
      return post("add", { result: searchResult(f), next: f.next === true, play: false });
    }
    case "choose":
      return post("choose", { result: searchResult(flags(rest)) });
    case "play":
      return post("queue", { op: "play", index: count(rest[0], "player play N") });
    case "remove":
      return post("queue", { op: "remove", index: count(rest[0], "player remove N") });
    case "move":
      return post("queue", { op: "move", from: count(rest[0], "player move FROM"), to: count(rest[1], "player move TO") });
    case "clear":
      return post("queue", { op: "clear" });
    case "open":
    case "leave":
      return post("mode", { open: sub === "open" });
    case "audio": {
      const [videoId, file] = rest;
      if (!videoId || !file) throw new Error("player audio needs a video id and a file");
      // The app's working directory is not this one.
      return post("audio", { videoId, file: resolve(file) });
    }
    default:
      throw new Error(`unknown player command ${sub ?? "(none)"}`);
  }
}

/** The Premium routes (docs/plans/2026-12-17-youtube-premium-login.md): the test's local fakes for the
 *  tray's sign-in and sign-out, and the cookie echo in the player's frame. */
function premiumRequest(args: string[]): ControlRequest {
  const [sub, ...rest] = args;
  const post = (path: string, body: unknown): ControlRequest => ({ method: "POST", path: `${PREFIX}premium/${path}`, body });
  switch (sub) {
    case "state":
      return { method: "GET", path: `${PREFIX}premium/state` };
    case "fakes": {
      const f = flags(rest);
      const sites = typeof f.sites === "string" ? f.sites.split(",").map((site) => site.trim()).filter(Boolean) : [];
      return post("fakes", { start: required(f, "start"), home: required(f, "home"), sites });
    }
    case "echo": {
      const [url] = rest;
      if (!url) throw new Error("premium echo needs a URL");
      return post("echo", { url });
    }
    case "sign-in-test": {
      // Each call sets both: a flag left out is off.
      const f = flags(rest);
      for (const name of Object.keys(f)) if (name !== "hold-built" && name !== "skip-navigate") throw new Error(`unknown flag --${name}`);
      return post("sign-in-test", { holdBuilt: f["hold-built"] === true, skipNavigate: f["skip-navigate"] === true });
    }
    default:
      throw new Error(`unknown premium command ${sub ?? "(none)"}`);
  }
}

export function buildRequest(argv: string[]): ControlRequest {
  const [command, ...rest] = argv;
  switch (command) {
    case "state":
      return { method: "GET", path: `${PREFIX}state` };
    case "dom":
      return { method: "GET", path: `${PREFIX}dom` };
    case "player":
      return playerRequest(rest);
    case "premium":
      return premiumRequest(rest);
    case "tray": {
      const [item] = rest;
      if (!item) throw new Error("tray needs an item: toggle, youtube, sign-in, sign-out or quit");
      return { method: "POST", path: `${PREFIX}tray`, body: { item } };
    }
    case "window": {
      const f = flags(rest);
      if (f.hide === true) return { method: "POST", path: `${PREFIX}window`, body: { hide: true } };
      if (f.minimize === true) return { method: "POST", path: `${PREFIX}window`, body: { minimize: true } };
      if (f.size === undefined) return { method: "GET", path: `${PREFIX}window` };
      const match = /^(\d+)x(\d+)$/.exec(required(f, "size"));
      if (!match) throw new Error("--size takes WxH, like 420x640");
      return { method: "POST", path: `${PREFIX}window`, body: { width: Number(match[1]), height: Number(match[2]) } };
    }
    case "eval": {
      const expression = rest.join(" ");
      if (!expression) throw new Error("eval needs a JavaScript expression");
      return { method: "POST", path: `${PREFIX}eval`, body: { expression } };
    }
    case "click": {
      const [selector] = rest;
      if (!selector) throw new Error("click needs a CSS selector");
      return { method: "POST", path: `${PREFIX}click`, body: { selector } };
    }
    case "fake": {
      const f = flags(rest);
      if (f.clear) return { method: "POST", path: `${PREFIX}fake-source`, body: null };
      return {
        method: "POST",
        path: `${PREFIX}fake-source`,
        body: {
          title: required(f, "title"),
          artist: required(f, "artist"),
          durationMs: Number(required(f, "duration")),
          positionMs: Number(required(f, "position")),
          playing: !f.paused,
          // The app's working directory is not this one.
          ...(f.audio === undefined ? {} : { audio: resolve(required(f, "audio")) }),
        },
      };
    }
    case "action": {
      const [action, position] = rest;
      if (action === "seek") {
        if (position === undefined) throw new Error("seek needs a position in ms");
        return { method: "POST", path: `${PREFIX}action`, body: { action, positionMs: Number(position) } };
      }
      if (!action || !["play", "pause", "next", "previous"].includes(action)) throw new Error(`unknown action ${action}`);
      return { method: "POST", path: `${PREFIX}action`, body: { action } };
    }
    default:
      throw new Error(`unknown command ${command ?? "(none)"}`);
  }
}

async function send(port: number, request: ControlRequest): Promise<{ status: number; json: unknown }> {
  const response = await fetch(`http://127.0.0.1:${port}${request.path}`, {
    method: request.method,
    body: request.method === "POST" ? JSON.stringify(request.body) : undefined,
  });
  const text = await response.text();
  return { status: response.status, json: text ? JSON.parse(text) : null };
}

export async function run(argv: string[], opts: { port: number }): Promise<{ code: number; output: unknown }> {
  if (argv[0] === "wait") {
    const f = flags(argv.slice(1));
    // `--player STATUS` waits for the player's status; `--state STATUS` for the lyrics'.
    const player = typeof f.player === "string" ? f.player : null;
    if (player !== null && !PLAYER_STATUSES.includes(player)) throw new Error(`--player takes ${PLAYER_STATUSES.join("|")}`);
    const want = player ?? required(f, "state");
    const reached = (state: unknown) =>
      player !== null
        ? (state as { player?: { status?: { status?: string } } | null })?.player?.status?.status === want
        : (state as { lyrics?: { status?: string } })?.lyrics?.status === want;
    const timeout = Number(typeof f.timeout === "string" ? f.timeout : 10_000);
    const deadline = Date.now() + timeout;
    let last: unknown = null;
    while (Date.now() < deadline) {
      try {
        last = (await send(opts.port, { method: "GET", path: `${PREFIX}state` })).json;
        if (reached(last)) return { code: 0, output: last };
      } catch {
        // app not up yet
      }
      await Bun.sleep(100);
    }
    return { code: 1, output: { error: `timeout waiting for ${want}`, last } };
  }
  const { status, json } = await send(opts.port, buildRequest(argv));
  return { code: status < 400 ? 0 : 1, output: json };
}

if (import.meta.main) {
  const port = Number(process.env.LINEA_CONTROL_PORT ?? 47900);
  try {
    const { code, output } = await run(process.argv.slice(2), { port });
    if (output !== null) console.log(JSON.stringify(output, null, 2));
    process.exit(code);
  } catch (error) {
    console.error(String(error));
    process.exit(2);
  }
}
