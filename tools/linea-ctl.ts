#!/usr/bin/env bun
// Control CLI for a development build of Linea (`--features control`). Prints JSON on stdout.
//
//   linea-ctl state
//   linea-ctl fake --title T --artist A --duration MS --position MS [--paused] [--audio FILE] [--volume N [--asks allow|deny]]
//     --audio: the sync's audio for this track (with LINEA_SYNC_OFFLINE=1); without it, none
//     --volume: how loud its player is, 0 to 100; without it, a player that takes no volume
//     --asks: nobody asked the person about that volume yet, and this is what they will answer the system's question
//   linea-ctl fake --clear
//   linea-ctl action play|pause|next|previous|seek MS
//   linea-ctl volume N               (how loud what plays is from now on, 0 to 100, as the window's control asks for it)
//   linea-ctl dom
//   linea-ctl window [--size WxH | --drag WxH | --at X,Y | --under X,Y | --hide | --show | --minimize]
//     (--drag: resized as by the person dragging the border, the border held until the window has the
//     size and then let go: the YouTube mode fits and remembers it; --size: a size the program gave)
//     (--at: the window's top left corner there, as the person moving it does; --under: whose that point of the window is, `linea`
//     or the YouTube Music `page`, and whose the keyboard is, as the system says)
//     (--hide: the close button's path; --show: the tray's; --minimize: as the person's minimize, which the app only sees
//     by watching the window)
//   linea-ctl hold [--before | --after | --refuse | --end]
//     (the app's next resize of the window waits, before it touches the window or before it answers the page, until
//     --end; alone: whether one is waiting)
//   linea-ctl click SELECTOR
//   linea-ctl eval EXPRESSION        (debugging: the value as a string)
//   linea-ctl wait --state found|not-found|retrying|loading|idle [--timeout MS]
//   linea-ctl wait --player playing|paused|ended|idle|failed [--timeout MS]
//   linea-ctl wait --attached true|false [--timeout MS]
//     (whether the lyrics' window is on the browser's video)
//   linea-ctl extension report FILE|-
//     (what the browser's extension says of a tab, as JSON, `-` for stdin)
//   linea-ctl update [check | restart | open]
//     (what the app says of new versions; a look now; the tray's "Restart now"; the page of the one it only tells of)
//   linea-ctl quit [--as-system]      (the tray's "Quit Linea"; on macOS, --as-system: Cmd-Q's way out)
//   linea-ctl wait --update idle|checking|upToDate|downloading|ready|available|failed [--timeout MS]
//   linea-ctl home                    (what the Home is made of, in YouTube Music's type names and counts: no title,
//     name nor id)
//   linea-ctl player search QUERY
//   linea-ctl player add --id ID --title T --channel C --duration MS [--thumbnail URL] [--song] [--pair ID --pair-duration MS [--pair-thumbnail URL]] [--next]
//     (a search result, as the page sends it: the app makes the queue item)
//   linea-ctl player choose --id ID --title T --channel C --duration MS [--thumbnail URL] [--song] [--pair ID --pair-duration MS [--pair-thumbnail URL]]
//     (a result chosen in the regular window's search: the system player paused if it plays, the
//     YouTube mode opened, the result played)
//   linea-ctl player play N | remove N | move FROM TO | clear
//   linea-ctl player open | leave
//   linea-ctl player page EXPRESSION     (the value of an expression in the YouTube Music page, where the
//     page is, and where it keeps its things)
//   linea-ctl player look                (what of the page's video is there to see and hear, read twice, 1 s apart: its
//     box, what of the page hides it, the frames drawn, the quality and the sound; no title and nothing of the account)
//   linea-ctl player sheet EXPRESSION    (the same in the sheet of Google's sign-in)
//   linea-ctl player crash                 (ends the YouTube Music page's process)
//   linea-ctl player autoplay on|off       (whether the queue goes on with similar songs)
//   linea-ctl player rate VIDEO_ID like|dislike   (as the person's press with that song in front of them, the same one
//     again taking it back; answers once YouTube Music did: the player's state, or an error)
//   linea-ctl player audio VIDEO_ID FILE   (the sync's audio for that video, with LINEA_SYNC_OFFLINE=1)
//   linea-ctl aux --romanize on|off        (what goes under the lyrics, as the tray's items)
//   linea-ctl captions VIDEO_ID LANG FILE   (the captions somebody wrote for that video, in YouTube's json3, likewise)
//
// Port: $LINEA_CONTROL_PORT (default 17900).

import { readFileSync } from "node:fs";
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

function allows(answer: string): boolean {
  if (answer !== "allow" && answer !== "deny") throw new Error("--asks must be allow or deny");
  return answer === "allow";
}

const PLAYER_STATUSES = ["playing", "paused", "ended", "idle", "failed"];
const UPDATE_STATUSES = ["idle", "checking", "upToDate", "downloading", "ready", "available", "failed"];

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
    // The song's other recording.
    ...(f.pair !== undefined && { pair: { videoId: required(f, "pair"), kind: f.song === true ? "video" : "song", durationMs: count(required(f, "pair-duration"), "--pair-duration"), thumbnailUrl: typeof f["pair-thumbnail"] === "string" ? f["pair-thumbnail"] : null } }),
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
    case "page":
    case "sheet": {
      const expression = rest.join(" ");
      if (!expression) throw new Error(`player ${sub} needs a JavaScript expression`);
      return post(sub, { expression });
    }
    case "crash":
      return post("crash", null);
    case "autoplay": {
      if (rest[0] !== "on" && rest[0] !== "off") throw new Error("player autoplay takes on or off");
      return post("autoplay", { on: rest[0] === "on" });
    }
    case "rate": {
      const [videoId, button] = rest;
      if (!videoId || (button !== "like" && button !== "dislike")) throw new Error("player rate needs a video id, and like or dislike");
      return post("rate", { videoId, button });
    }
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

function windowSize(f: Record<string, string | true>, name: "size" | "drag"): { width: number; height: number } {
  const match = /^(\d+)x(\d+)$/.exec(required(f, name));
  if (!match) throw new Error(`--${name} takes WxH, like 420x640`);
  return { width: Number(match[1]), height: Number(match[2]) };
}

export function buildRequest(argv: string[]): ControlRequest {
  const [command, ...rest] = argv;
  switch (command) {
    case "state":
      return { method: "GET", path: `${PREFIX}state` };
    case "dom":
      return { method: "GET", path: `${PREFIX}dom` };
    case "home":
      return { method: "GET", path: `${PREFIX}home` };
    case "extension": {
      const [sub, file] = rest;
      if (sub !== "report" || !file) throw new Error("extension takes report FILE, or report - for stdin");
      return { method: "POST", path: `${PREFIX}extension/report`, body: JSON.parse(readFileSync(file === "-" ? 0 : file, "utf8")) };
    }
    case "captions": {
      const [videoId, lang, file] = rest;
      if (!videoId || !lang || !file) throw new Error("captions needs a video id, a language and a json3 file");
      // The app's working directory is not this one.
      return { method: "POST", path: `${PREFIX}captions`, body: { videoId, lang, file: resolve(file) } };
    }
    case "aux": {
      const romanize = required(flags(rest), "romanize");
      if (romanize !== "on" && romanize !== "off") throw new Error("aux --romanize takes on or off");
      return { method: "POST", path: `${PREFIX}aux`, body: { romanize: romanize === "on" } };
    }
    case "update": {
      const [asked] = rest;
      if (asked === undefined) return { method: "GET", path: `${PREFIX}update` };
      if (rest.length !== 1 || !["check", "restart", "open"].includes(asked)) throw new Error("update takes one of check, restart and open");
      return { method: "POST", path: `${PREFIX}update/${asked}` };
    }
    case "quit":
      if (rest.length === 0) return { method: "POST", path: `${PREFIX}quit` };
      if (rest.length !== 1 || rest[0] !== "--as-system") throw new Error("quit takes only --as-system");
      return { method: "POST", path: `${PREFIX}quit?as=system` };
    case "player":
      return playerRequest(rest);
    case "window": {
      const f = flags(rest);
      if (f.hide === true || f.show === true) return { method: "POST", path: `${PREFIX}window`, body: { hide: f.hide === true } };
      if (f.minimize === true) return { method: "POST", path: `${PREFIX}window`, body: { minimize: true } };
      if (f.drag !== undefined) return { method: "POST", path: `${PREFIX}window`, body: { drag: windowSize(f, "drag") } };
      for (const point of ["at", "under"] as const) {
        if (f[point] === undefined) continue;
        const at = /^(-?\d+),(-?\d+)$/.exec(required(f, point));
        if (!at) throw new Error(`--${point} takes X,Y, like 700,300`);
        return { method: "POST", path: `${PREFIX}window`, body: { [point]: { x: Number(at[1]), y: Number(at[2]) } } };
      }
      if (f.size === undefined) return { method: "GET", path: `${PREFIX}window` };
      return { method: "POST", path: `${PREFIX}window`, body: windowSize(f, "size") };
    }
    case "hold": {
      if (rest.length === 0) return { method: "GET", path: `${PREFIX}hold` };
      const [at] = rest;
      if (rest.length !== 1 || !["--before", "--after", "--refuse", "--end"].includes(at)) throw new Error("hold takes one of --before, --after, --refuse and --end");
      return { method: "POST", path: `${PREFIX}hold`, body: at === "--end" ? null : at.slice(2) };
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
          ...(f.volume === undefined ? {} : { volume: count(required(f, "volume"), "--volume") }),
          ...(f.asks === undefined ? {} : { asks: allows(required(f, "asks")) }),
          ...(f.audio === undefined ? {} : { audio: resolve(required(f, "audio")) }),
        },
      };
    }
    case "volume":
      return { method: "POST", path: `${PREFIX}volume`, body: { percent: count(rest[0], "volume N") } };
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

/** The page's `<video>` as it is: `box` in the page's own window, and `hiddenBy`, the first above it that is not drawn. */
const LOOK = `(() => {
  const player = document.getElementById("movie_player");
  const video = player?.querySelector("video");
  if (!video) return null;
  const { width, height } = video.getBoundingClientRect();
  const above = [];
  for (let one = video; one; one = one.parentElement) above.push(one);
  const hides = above.findLast((one) => getComputedStyle(one).display === "none");
  const host = player.closest("ytmusic-player");
  return {
    videoId: player.getVideoData?.().video_id ?? null,
    mode: host?.getAttribute("playback-mode") ?? null,
    box: [Math.round(width), Math.round(height)],
    window: [innerWidth, innerHeight],
    hiddenBy: hides ? hides.tagName.toLowerCase() + (hides.id ? "#" + hides.id : "") : null,
    opacity: Number(getComputedStyle(player).opacity),
    frames: video.getVideoPlaybackQuality?.().totalVideoFrames ?? null,
    timeS: video.currentTime,
    paused: video.paused,
    readyState: video.readyState,
    muted: video.muted,
    volume: video.volume,
    playerMuted: player.isMuted?.() ?? null,
    playerVolume: player.getVolume?.() ?? null,
    // What plays, what the page would play best in this box ("now / best"), and what the person chose once ("auto").
    picture: [video.videoWidth, video.videoHeight],
    quality: player.getPlaybackQuality?.() ?? null,
    resolution: player.getStatsForNerds?.()?.resolution ?? null,
    chosen: player.getPreferredQuality?.() ?? null,
    audioTracks: video.audioTracks?.length ?? null,
    videoTracks: video.videoTracks?.length ?? null,
    audioBytes: video.webkitAudioDecodedByteCount ?? null,
  };
})()`;
/** Between the two readings of `player look`. */
const LOOK_AGAIN_MS = 1_000;

export async function run(argv: string[], opts: { port: number }): Promise<{ code: number; output: unknown }> {
  if (argv[0] === "wait") {
    const f = flags(argv.slice(1));
    // `--player STATUS` waits for the player's status, `--update STATUS` for the new version's, `--attached` for the window's
    // place, `--state STATUS` for the lyrics'.
    const update = typeof f.update === "string" ? f.update : null;
    if (update !== null && !UPDATE_STATUSES.includes(update)) throw new Error(`--update takes ${UPDATE_STATUSES.join("|")}`);
    const player = typeof f.player === "string" ? f.player : null;
    if (player !== null && !PLAYER_STATUSES.includes(player)) throw new Error(`--player takes ${PLAYER_STATUSES.join("|")}`);
    const attached = f.attached;
    if (attached !== undefined && attached !== "true" && attached !== "false") throw new Error("--attached takes true or false");
    const want = player ?? update ?? attached ?? required(f, "state");
    type Seen = { player?: { status?: { status?: string } }; browser?: { attached?: boolean }; lyrics?: { status?: string }; status?: string } | null;
    const reached = (state: unknown) => {
      const seen = state as Seen;
      if (player !== null) return seen?.player?.status?.status === want;
      if (update !== null) return seen?.status === want;
      return attached !== undefined ? String(seen?.browser?.attached) === want : seen?.lyrics?.status === want;
    };
    const timeout = Number(typeof f.timeout === "string" ? f.timeout : 10_000);
    const deadline = Date.now() + timeout;
    let last: unknown = null;
    while (Date.now() < deadline) {
      try {
        last = (await send(opts.port, { method: "GET", path: `${PREFIX}${update === null ? "state" : "update"}` })).json;
        if (reached(last)) return { code: 0, output: last };
      } catch {
        // app not up yet
      }
      await Bun.sleep(100);
    }
    return { code: 1, output: { error: `timeout waiting for ${attached === undefined ? want : `attached ${want}`}`, last } };
  }
  if (argv[0] === "player" && argv[1] === "look") {
    const read = async () => {
      const { status, json } = await send(opts.port, buildRequest(["player", "page", LOOK]));
      const { value, at, audible } = (json ?? {}) as { value?: object | null; at?: unknown; audible?: boolean | null };
      return status < 400 && value ? { ...value, at, audible } : null;
    };
    const first = await read();
    await Bun.sleep(LOOK_AGAIN_MS);
    const then = await read();
    return { code: first && then ? 0 : 1, output: first && then ? [first, then] : { error: "the page has no video, or did not answer" } };
  }
  const { status, json } = await send(opts.port, buildRequest(argv));
  return { code: status < 400 ? 0 : 1, output: json };
}

if (import.meta.main) {
  const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
  try {
    const { code, output } = await run(process.argv.slice(2), { port });
    if (output !== null) console.log(JSON.stringify(output, null, 2));
    process.exit(code);
  } catch (error) {
    console.error(String(error));
    process.exit(2);
  }
}
