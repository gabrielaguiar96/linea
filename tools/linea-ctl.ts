#!/usr/bin/env bun
// Control CLI for a development build of Linea (`--features control`). Prints JSON on stdout.
//
//   linea-ctl state
//   linea-ctl fake --title T --artist A --duration MS --position MS [--paused] [--audio FILE]
//     --audio: the sync's audio for this track (with LINEA_SYNC_OFFLINE=1); without it, none
//   linea-ctl fake --clear
//   linea-ctl action play|pause|next|previous|seek MS
//   linea-ctl dom
//   linea-ctl window [--size WxH]
//   linea-ctl click SELECTOR
//   linea-ctl eval EXPRESSION        (debugging: the value as a string)
//   linea-ctl wait --state found|not-found|retrying|loading|idle [--timeout MS]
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

export function buildRequest(argv: string[]): ControlRequest {
  const [command, ...rest] = argv;
  switch (command) {
    case "state":
      return { method: "GET", path: `${PREFIX}state` };
    case "dom":
      return { method: "GET", path: `${PREFIX}dom` };
    case "window": {
      const f = flags(rest);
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
    const want = required(f, "state");
    const timeout = Number(typeof f.timeout === "string" ? f.timeout : 10_000);
    const deadline = Date.now() + timeout;
    let last: unknown = null;
    while (Date.now() < deadline) {
      try {
        last = (await send(opts.port, { method: "GET", path: `${PREFIX}state` })).json;
        if ((last as { lyrics?: { status?: string } })?.lyrics?.status === want) return { code: 0, output: last };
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
